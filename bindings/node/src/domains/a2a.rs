//! Agent-to-agent negotiation and dispute protocol.
//!
//! Stateless entry points over `stateset-a2a`: the caller keeps the
//! negotiation as JSON and hands it back for each move, and the engine owns
//! the rules: which moves are legal, the round limit, expiry, the offer
//! history, the auto-accept and auto-reject thresholds, the dispute state
//! machine, rule-based rulings and evidence hashes. Each agent keeps its own
//! pricing strategy; the engine only says what the protocol allows.

#![allow(clippy::wildcard_imports)]
// The `#[napi]` free functions here are reached only through napi's
// registration, which rustc cannot see from inside a private module.
#![allow(dead_code)]

use super::*;
use stateset_a2a::A2AError;
use stateset_a2a::dispute_rules::{
    ConditionType, DisputeAction, DisputeContext, DisputeRule, default_rules, evaluate_rules,
};
use stateset_a2a::disputes::evidence::verify_evidence_hash;
use stateset_a2a::disputes::{DisputeStatus, DisputeTransition, hash_evidence};
use stateset_a2a::negotiation::{AutoDecision, Negotiation, NegotiationEngine, NegotiationStatus};

fn protocol_error(error: A2AError) -> Error {
    let code = match &error {
        A2AError::InvalidTransition { .. } | A2AError::NegotiationLimitExceeded { .. } => {
            ErrCode::PreconditionFailed
        }
        _ => ErrCode::Validation,
    };
    from_cause(code, error)
}

fn invalid(message: impl std::fmt::Display) -> Error {
    from_cause(ErrCode::Validation, message.to_string())
}

fn decimal(value: &str, field: &str) -> Result<Decimal> {
    value.trim().parse::<Decimal>().map_err(|_| invalid(format!("{field} is not a decimal amount")))
}

fn parse_negotiation(json: &str) -> Result<Negotiation> {
    serde_json::from_str(json).map_err(|e| invalid(format!("negotiation is not valid JSON: {e}")))
}

const fn decision_of(status: NegotiationStatus) -> &'static str {
    match status {
        NegotiationStatus::Accepted => "accept",
        NegotiationStatus::Rejected => "reject",
        _ => "continue",
    }
}

fn negotiation_result(negotiation: &Negotiation) -> Result<String> {
    serde_json::to_string(&serde_json::json!({
        "negotiation": negotiation,
        "decision": decision_of(negotiation.status),
    }))
    .map_err(invalid)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenInput {
    buyer_agent_id: String,
    seller_agent_id: String,
    amount: String,
    #[serde(default = "usd")]
    currency: String,
    max_rounds: u32,
    expires_at: String,
    #[serde(default)]
    auto_accept_at: Option<String>,
    #[serde(default)]
    auto_reject_at: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

fn usd() -> String {
    "USD".into()
}

/// Open a negotiation with the buyer's first offer. The seller's auto-accept
/// threshold applies to the opening offer as to every later buyer offer.
/// Returns `{ negotiation, decision }` as JSON.
#[napi(js_name = "a2aNegotiationOpen")]
pub fn a2a_negotiation_open(input: String) -> Result<String> {
    guard(|| {
        let input: OpenInput =
            serde_json::from_str(&input).map_err(|e| invalid(format!("negotiation input: {e}")))?;
        if input.max_rounds == 0 {
            return Err(invalid("maxRounds must be at least 1"));
        }
        let expires_at = chrono::DateTime::parse_from_rfc3339(&input.expires_at)
            .map_err(|_| invalid("expiresAt is not an RFC 3339 time"))?
            .with_timezone(&chrono::Utc);
        let amount = decimal(&input.amount, "amount")?;
        let auto_accept =
            input.auto_accept_at.as_deref().map(|v| decimal(v, "autoAcceptAt")).transpose()?;
        let auto_reject =
            input.auto_reject_at.as_deref().map(|v| decimal(v, "autoRejectAt")).transpose()?;
        let mut negotiation = NegotiationEngine::create(
            input.buyer_agent_id.clone(),
            input.seller_agent_id,
            amount,
            input.currency,
            input.max_rounds,
            expires_at,
            auto_accept,
            auto_reject,
        );
        if let Some(offer) = negotiation.offers.first_mut() {
            offer.message = input.message;
        }
        if NegotiationEngine::evaluate_auto_rules(&negotiation, &input.buyer_agent_id, amount)
            == AutoDecision::Accept
        {
            negotiation.status = NegotiationStatus::Accepted;
        }
        negotiation_result(&negotiation)
    })
}

/// Make a counter-offer. The engine refuses a move on a closed or expired
/// negotiation and past the round limit, and applies the auto rules.
/// Returns `{ negotiation, decision }` as JSON.
#[napi(js_name = "a2aNegotiationCounter")]
pub fn a2a_negotiation_counter(
    negotiation: String,
    from_agent_id: String,
    amount: String,
    message: Option<String>,
) -> Result<String> {
    guard(|| {
        let negotiation = parse_negotiation(&negotiation)?;
        let amount = decimal(&amount, "amount")?;
        let negotiation =
            NegotiationEngine::counter_offer(negotiation, from_agent_id, amount, message)
                .map_err(protocol_error)?;
        negotiation_result(&negotiation)
    })
}

/// Accept the offer on the table. Returns `{ negotiation, decision }` as JSON.
#[napi(js_name = "a2aNegotiationAccept")]
pub fn a2a_negotiation_accept(negotiation: String) -> Result<String> {
    guard(|| {
        let negotiation =
            NegotiationEngine::accept(parse_negotiation(&negotiation)?).map_err(protocol_error)?;
        negotiation_result(&negotiation)
    })
}

/// Reject the negotiation. Returns `{ negotiation, decision }` as JSON.
#[napi(js_name = "a2aNegotiationReject")]
pub fn a2a_negotiation_reject(negotiation: String, reason: Option<String>) -> Result<String> {
    guard(|| {
        let negotiation = NegotiationEngine::reject(parse_negotiation(&negotiation)?, reason)
            .map_err(protocol_error)?;
        negotiation_result(&negotiation)
    })
}

/// Whether the negotiation's deadline has passed.
#[napi(js_name = "a2aNegotiationIsExpired")]
pub fn a2a_negotiation_is_expired(negotiation: String) -> Result<bool> {
    guard(|| Ok(NegotiationEngine::is_expired(&parse_negotiation(&negotiation)?)))
}

fn dispute_status(value: &str) -> Result<DisputeStatus> {
    serde_json::from_value(serde_json::Value::String(value.to_owned()))
        .map_err(|_| invalid(format!("unknown dispute status `{value}`")))
}

/// Move a dispute from one status to the next, as the dispute state machine
/// allows: filed → evidence_period → under_review → resolved | escalated.
/// Returns the new status.
#[napi(js_name = "a2aDisputeTransition")]
pub fn a2a_dispute_transition(from: String, to: String) -> Result<String> {
    guard(|| {
        let transition = DisputeTransition::new(dispute_status(&from)?, dispute_status(&to)?)
            .map_err(protocol_error)?;
        Ok(transition.to.to_string())
    })
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContextInput {
    dispute_amount: String,
    #[serde(default = "neutral_score")]
    seller_score: f64,
    #[serde(default)]
    days_since_filed: u32,
    #[serde(default)]
    buyer_evidence_submitted: bool,
    #[serde(default)]
    seller_evidence_submitted: bool,
}

const fn neutral_score() -> f64 {
    3.0
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuleInput {
    name: String,
    condition_type: ConditionType,
    #[serde(default)]
    condition_value: String,
    action: DisputeAction,
    #[serde(default)]
    priority: i32,
}

/// Rule a dispute. `rules` is a JSON array of `{ name, conditionType,
/// conditionValue, action, priority }`; without it the engine's default rules
/// apply. Returns `{ action, buyerPercent, rule }` as JSON, where `rule` names
/// the highest-priority rule that matched, or `{ action: null }` when none did.
#[napi(js_name = "a2aDisputeEvaluate")]
pub fn a2a_dispute_evaluate(context: String, rules: Option<String>) -> Result<String> {
    guard(|| {
        let input: ContextInput =
            serde_json::from_str(&context).map_err(|e| invalid(format!("dispute context: {e}")))?;
        let context = DisputeContext {
            dispute_amount: decimal(&input.dispute_amount, "disputeAmount")?,
            seller_score: input.seller_score,
            days_since_filed: input.days_since_filed,
            buyer_evidence_submitted: input.buyer_evidence_submitted,
            seller_evidence_submitted: input.seller_evidence_submitted,
        };
        let rules = match rules {
            None => default_rules(),
            Some(json) => serde_json::from_str::<Vec<RuleInput>>(&json)
                .map_err(|e| invalid(format!("dispute rules: {e}")))?
                .into_iter()
                .map(|rule| DisputeRule {
                    id: uuid::Uuid::new_v4(),
                    name: rule.name,
                    condition_type: rule.condition_type,
                    condition_value: rule.condition_value,
                    action: rule.action,
                    priority: rule.priority,
                    is_active: true,
                })
                .collect(),
        };
        let ruling = evaluate_rules(&rules, &context);
        // The rule that decided: the engine's own evaluation, asked one rule
        // at a time in the order it uses.
        let mut ordered: Vec<&DisputeRule> = rules.iter().filter(|rule| rule.is_active).collect();
        ordered.sort_by(|a, b| b.priority.cmp(&a.priority));
        let rule = ordered
            .into_iter()
            .find(|rule| evaluate_rules(std::slice::from_ref(*rule), &context).is_some())
            .map(|rule| rule.name.clone());
        let (action, buyer_percent) = match ruling {
            None => (None, None),
            Some(DisputeAction::RefundBuyer) => (Some("refund_buyer"), Some(100)),
            Some(DisputeAction::ReleaseSeller) => (Some("release_seller"), Some(0)),
            Some(DisputeAction::Split { buyer_percent }) => (Some("split"), Some(buyer_percent)),
            Some(DisputeAction::Escalate) => (Some("escalate"), None),
        };
        serde_json::to_string(&serde_json::json!({
            "action": action,
            "buyerPercent": buyer_percent,
            "rule": rule,
        }))
        .map_err(invalid)
    })
}

/// SHA-256 of a piece of dispute evidence, as lowercase hex.
#[napi(js_name = "a2aHashEvidence")]
pub fn a2a_hash_evidence(content: Buffer) -> String {
    hash_evidence(content.as_ref())
}

/// Whether evidence still matches the hash recorded for it.
#[napi(js_name = "a2aVerifyEvidence")]
pub fn a2a_verify_evidence(content: Buffer, expected_hash: String) -> bool {
    verify_evidence_hash(content.as_ref(), &expected_hash)
}
