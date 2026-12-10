//! Durable at-most-once dispatch across an external transaction boundary.
//! The materialized kernel receipt is the state machine. Every transition
//! appends a new link to the immutable audit chain in the same transaction.
//! A lost claim is never reissued, even after a worker or replica restarts.

use super::{CommandRun, EnvelopeGuard, GuardRejection};
use crate::{KernelOutboxEvent, KernelReceiptRecord};
use chrono::Utc;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use stateset_core::{
    CommandEnvelope, CommerceError, ExecutionMode, ExecutionReceipt, ExecutionStatus,
    HostEffectBegin, HostEffectEvidence, HostEffectFinish, HostEffectIntent, HostEffectOutcome,
    HostEffectRecord, KernelPolicy, PrincipalKind, ReconcileHostEffect, Result, RetryDisposition,
    is_kernel_host_command,
};
use uuid::Uuid;

pub const AGGREGATE: &str = "host_effect";
pub const RECONCILE: &str = "kernel.host_effect.reconcile";

pub type HostReceipt = ExecutionReceipt<HostEffectRecord>;
pub type IntentCommand = CommandEnvelope<HostEffectIntent>;
pub type ReconcileCommand = CommandEnvelope<ReconcileHostEffect>;

/// Trusted adapter API. The execution claim and the reconciliation method
/// belong to the host and must never be included in model-facing tool inputs.
pub trait KernelHostEffects: Send + Sync {
    fn begin(&self, command: &IntentCommand) -> Result<HostEffectBegin>;
    fn finish(
        &self,
        command: &IntentCommand,
        confirmation: &HostEffectFinish,
    ) -> Result<HostReceipt>;
    fn reconcile(&self, command: &ReconcileCommand) -> Result<ExecutionReceipt<Uuid>>;
}

fn is_digest(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn valid_public_fields(fields: &Map<String, Value>) -> bool {
    serde_json::to_vec(fields).is_ok_and(|v| v.len() <= 32_768)
}

pub(crate) fn prepare<'a>(
    command: &'a IntentCommand,
    policy: &KernelPolicy,
) -> Result<CommandRun<'a, HostEffectIntent>> {
    if !is_kernel_host_command(&command.command_type) {
        return Err(CommerceError::ValidationError("Unknown kernel host command".into()));
    }
    Ok(CommandRun::prepare(
        command,
        &command.payload,
        policy,
        EnvelopeGuard::unversioned(
            &command.command_type,
            "Host effects do not accept an expected aggregate version",
        ),
        AGGREGATE,
    )?
    .require_tenant_scope()
    .then_guard(|_| {
        let intent = &command.payload;
        if !command.principal.capabilities.contains(&command.command_type) {
            Some(GuardRejection::never(
                "kernel.host_capability_required",
                "Host effect requires an explicit delegation for this tool",
            ))
        } else if !is_digest(&intent.args_digest)
            || !is_digest(&intent.context_digest)
            || intent.effect.get("tool").and_then(Value::as_str)
                != command.command_type.strip_prefix("host.")
            || !valid_public_fields(&intent.effect)
        {
            Some(GuardRejection::never(
                "kernel.invalid_host_intent",
                "Host effect requires bounded public terms and exact argument and context digests",
            ))
        } else if command.commitment.is_some() {
            Some(GuardRejection::never(
                "kernel.host_commitment_unsupported",
                "This adapter cannot debit an independent resource commitment",
            ))
        } else {
            None
        }
    }))
}

pub(crate) fn prepare_reconciliation<'a>(
    command: &'a ReconcileCommand,
    policy: &KernelPolicy,
) -> Result<CommandRun<'a, ReconcileHostEffect>> {
    let run = CommandRun::prepare(
        command,
        &command.payload,
        policy,
        EnvelopeGuard::unversioned(RECONCILE, "Reconciliation uses the expected receipt id"),
        AGGREGATE,
    )?
    .require_tenant_scope();
    Ok(run.then_guard(|_| {
        let request = &command.payload;
        if !matches!(command.principal.kind, PrincipalKind::Human | PrincipalKind::System)
            || !command.principal.capabilities.iter().any(|cap| cap == RECONCILE)
        {
            return Some(GuardRejection::never(
                "kernel.host_reconciliation_authority_required",
                "An operator must verify independent outcome evidence",
            ));
        }
        if request.original_idempotency_key.is_empty()
            || request.original_idempotency_key == command.idempotency_key
            || request.evidence.outcome == HostEffectOutcome::Unknown
            || request.evidence.summary.is_empty()
            || !valid_evidence(&request.evidence)
        {
            return Some(GuardRejection::never(
                "kernel.invalid_host_reconciliation",
                "Use a new key and provide a definite outcome with independent evidence",
            ));
        }
        None
    }))
}

fn valid_evidence(evidence: &HostEffectEvidence) -> bool {
    is_digest(&evidence.result_digest) && valid_public_fields(&evidence.summary)
}

fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// A missing or stale materialized receipt must never issue another dispatch
/// claim. This check also catches a materialized rollback to an older preview.
pub(crate) fn check_head(
    key: &str,
    record: Option<&KernelReceiptRecord>,
    latest: Option<&str>,
) -> Result<()> {
    let claimed = record.and_then(|r| r.receipt.get("audit_hash")).and_then(Value::as_str);
    if claimed != latest || (record.is_some() && claimed.is_none()) {
        return Err(CommerceError::KernelReceiptTampered {
            idempotency_key: key.into(),
            audit_hash: claimed.map(str::to_owned),
        });
    }
    Ok(())
}

pub(crate) fn start(
    run: &CommandRun<'_, HostEffectIntent>,
) -> (HostEffectBegin, Option<KernelOutboxEvent>) {
    if run.is_preview() {
        return (HostEffectBegin { receipt: run.previewed(), claim_token: None }, None);
    }
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let id = run.command.command_id.to_string();
    let event = run.event(
        "host_effect.claimed.v1",
        AGGREGATE,
        &id,
        json!({
            "args_digest": run.command.payload.args_digest,
            "context_digest": run.command.payload.context_digest,
        }),
    );
    let mut receipt = run.succeeded(
        HostEffectRecord {
            intent: run.command.payload.clone(),
            claim_hash: token_hash(&token),
            evidence: None,
        },
        Some(id),
        None,
        None,
        vec![event.id],
    );
    receipt.status = ExecutionStatus::Pending;
    receipt.retry = RetryDisposition::SameKey;
    (HostEffectBegin { receipt, claim_token: Some(token) }, Some(event))
}

/// Authenticate the sole dispatcher. A second finish may return the already
/// sealed receipt only if it carries the same outcome evidence.
pub(crate) fn authorize_finish(
    command: &IntentCommand,
    prior: &HostReceipt,
    confirmation: &HostEffectFinish,
) -> Result<bool> {
    let prior_record = prior
        .result
        .as_ref()
        .ok_or_else(|| CommerceError::Conflict("Host dispatch has no durable claim".into()))?;
    if command.mode != ExecutionMode::Apply
        || prior.command_id != command.command_id
        || prior.command_type != command.command_type
        || prior.idempotency_key != command.idempotency_key
        || confirmation.claim_token.len() != 64
        || token_hash(&confirmation.claim_token) != prior_record.claim_hash
    {
        return Err(CommerceError::NotPermitted("Host dispatch claim does not match".into()));
    }
    if !valid_evidence(&confirmation.evidence) {
        return Err(CommerceError::ValidationError("Invalid host outcome evidence".into()));
    }
    if prior.status == ExecutionStatus::Pending {
        return Ok(true);
    }
    if prior_record.evidence.as_ref() == Some(&confirmation.evidence) {
        return Ok(false);
    }
    Err(CommerceError::Conflict("Host effect already has a different outcome".into()))
}

pub(crate) fn reconciliation_error(
    run: &CommandRun<'_, ReconcileHostEffect>,
    prior: &HostReceipt,
) -> Option<GuardRejection> {
    let p = &run.command.payload;
    let (tenant, store) = run.tenant_scope();
    let in_scope = prior.economic_context.as_ref().is_some_and(|ctx| {
        ctx.principal.tenant_id.as_deref() == Some(tenant) && ctx.store_id.as_deref() == Some(store)
    });
    if !in_scope
        || !is_kernel_host_command(&prior.command_type)
        || prior.idempotency_key != p.original_idempotency_key
    {
        return Some(GuardRejection::never(
            "kernel.host_effect_not_found",
            "No host effect matches the operator scope",
        ));
    }
    if prior.receipt_id != p.expected_receipt_id {
        return Some(GuardRejection::after_conflict(
            "kernel.host_receipt_changed",
            "The effect receipt changed during reconciliation",
        ));
    }
    if prior.status != ExecutionStatus::Pending
        && !(prior.status == ExecutionStatus::Failed
            && prior
                .result
                .as_ref()
                .and_then(|r| r.evidence.as_ref())
                .is_some_and(|e| e.outcome == HostEffectOutcome::Unknown))
    {
        return Some(GuardRejection::never(
            "kernel.host_effect_final",
            "Only outstanding and uncertain effects require reconciliation",
        ));
    }
    None
}

pub(crate) fn complete(
    mut receipt: HostReceipt,
    evidence: &HostEffectEvidence,
    event_id: Uuid,
) -> Result<HostReceipt> {
    let record = receipt
        .result
        .as_mut()
        .ok_or_else(|| CommerceError::DatabaseError("Missing sealed host dispatch".into()))?;
    record.evidence = Some(evidence.clone());
    receipt.receipt_id = Uuid::new_v4();
    receipt.audit_hash = None;
    receipt.completed_at = Utc::now();
    receipt.event_ids.push(event_id);
    receipt.retry = RetryDisposition::SameKey;
    match evidence.outcome {
        HostEffectOutcome::Confirmed => {
            receipt.status = ExecutionStatus::Succeeded;
            receipt.error_code = None;
            receipt.error_message = None;
        }
        HostEffectOutcome::Failed | HostEffectOutcome::Unknown => {
            receipt.status = ExecutionStatus::Failed;
            let (code, description) = if evidence.outcome == HostEffectOutcome::Failed {
                ("kernel.host_effect_failed", "The host confirmed the operation failed")
            } else {
                ("kernel.host_effect_uncertain", "The external outcome requires reconciliation")
            };
            receipt.error_code = Some(code.into());
            receipt.error_message = Some(description.into());
        }
    }
    Ok(receipt)
}
