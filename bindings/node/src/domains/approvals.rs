//! Operator API for the persistent multi-agent approval queue (`commerce.approvals`).
//!
//! Excluded from auto-generated agent tool catalogs (`OPERATOR_ONLY_MODULES`) so
//! an untrusted model can never invoke operator approval decisions directly.
#![allow(clippy::wildcard_imports)]
use super::*;

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateApprovalRequestInput {
    pub command_type: String,
    pub idempotency_key: String,
    pub requested_by: String,
    pub tenant_id: Option<String>,
    pub store_id: Option<String>,
    pub scope: Option<String>,
    pub reason: Option<String>,
    /// Exact base-10 monetary amount string (e.g. "149.99").
    pub amount_exact: Option<String>,
    /// ISO-4217 currency code (defaults to "USD" when `amountExact` is set).
    pub currency: Option<String>,
    /// Optional JSON object summarizing the gated command payload.
    pub payload_summary_json: Option<String>,
    /// Optional RFC 3339 expiry timestamp.
    pub expires_at: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ApprovalFilterInput {
    pub status: Option<String>,
    pub requested_by: Option<String>,
    pub tenant_id: Option<String>,
    pub store_id: Option<String>,
    pub command_type: Option<String>,
    pub limit: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ApprovalRequestOutput {
    pub id: String,
    pub command_type: String,
    pub idempotency_key: String,
    pub requested_by: String,
    pub tenant_id: Option<String>,
    pub store_id: Option<String>,
    pub scope: String,
    pub reason: Option<String>,
    pub amount_exact: Option<String>,
    pub currency: Option<String>,
    pub payload_summary_json: String,
    pub status: String,
    pub decided_by: Option<String>,
    pub decision_note: Option<String>,
    pub decided_at: Option<String>,
    pub expires_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::ApprovalRequest> for ApprovalRequestOutput {
    fn from(req: stateset_core::ApprovalRequest) -> Self {
        let (amount_exact, currency) = match req.amount {
            Some(money) => (Some(money.amount), Some(money.currency.to_string())),
            None => (None, None),
        };
        Self {
            id: req.id.to_string(),
            command_type: req.command_type,
            idempotency_key: req.idempotency_key,
            requested_by: req.requested_by,
            tenant_id: req.tenant_id,
            store_id: req.store_id,
            scope: req.scope,
            reason: req.reason,
            amount_exact,
            currency,
            payload_summary_json: req.payload_summary.to_string(),
            status: req.status.as_str().to_string(),
            decided_by: req.decided_by,
            decision_note: req.decision_note,
            decided_at: req.decided_at.map(|ts| ts.to_rfc3339()),
            expires_at: req.expires_at.map(|ts| ts.to_rfc3339()),
            created_at: req.created_at.to_rfc3339(),
            updated_at: req.updated_at.to_rfc3339(),
        }
    }
}

#[napi]
pub struct Approvals {
    pub(crate) commerce: Handle,
}

#[napi]
impl Approvals {
    /// Enqueue a new persistent approval request.
    #[napi]
    pub async fn create(&self, input: CreateApprovalRequestInput) -> Result<ApprovalRequestOutput> {
        guard_async(async move {
            let amount = match input.amount_exact {
                Some(raw_amount) => {
                    let parsed_dec = parse_decimal_str(&raw_amount, "approval amount")?;
                    let currency = match parse_optional_currency(input.currency)? {
                        Some(code) => code,
                        None => CurrencyCode::USD,
                    };
                    Some(stateset_core::MoneyWire { amount: parsed_dec.to_string(), currency })
                }
                None => None,
            };
            let payload_summary = parse_optional_json::<serde_json::Value>(
                input.payload_summary_json,
                "approval payload_summary",
            )?
            .unwrap_or_else(|| serde_json::json!({}));
            let expires_at = parse_optional_datetime(input.expires_at, "approval expires_at")?;
            let scope = input
                .scope
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| input.command_type.clone());

            let req = stateset_core::CreateApprovalRequest {
                command_type: input.command_type,
                idempotency_key: input.idempotency_key,
                requested_by: input.requested_by,
                tenant_id: input.tenant_id,
                store_id: input.store_id,
                scope,
                reason: input.reason,
                amount,
                payload_summary,
                expires_at,
            };
            let commerce = self.commerce.get()?;
            let created = commerce
                .approvals()
                .create(&req)
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            Ok(created.into())
        })
        .await
    }

    /// Fetch one approval request by UUID.
    #[napi]
    pub async fn get(&self, id: String) -> Result<Option<ApprovalRequestOutput>> {
        guard_async(async move {
            let uuid = parse_uuid(&id, "approval id")?;
            let commerce = self.commerce.get()?;
            let found =
                commerce.approvals().get(uuid).map_err(|e| from_cause(ErrCode::Internal, e))?;
            Ok(found.map(Into::into))
        })
        .await
    }

    /// Fetch one approval request by its command idempotency key.
    #[napi]
    pub async fn get_by_idempotency_key(
        &self,
        idempotency_key: String,
    ) -> Result<Option<ApprovalRequestOutput>> {
        guard_async(async move {
            let commerce = self.commerce.get()?;
            let found = commerce
                .approvals()
                .get_by_idempotency_key(&idempotency_key)
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            Ok(found.map(Into::into))
        })
        .await
    }

    /// List persisted approval requests matching optional filters.
    #[napi]
    pub async fn list(
        &self,
        filter: Option<ApprovalFilterInput>,
    ) -> Result<Vec<ApprovalRequestOutput>> {
        guard_async(async move {
            let f = filter.unwrap_or_default();
            let status = f
                .status
                .as_deref()
                .map(|raw| {
                    raw.parse::<stateset_core::ApprovalRequestStatus>().map_err(|_| {
                        unknown_variant(
                            "approval status",
                            raw,
                            &["pending", "approved", "denied", "expired", "cancelled"],
                        )
                    })
                })
                .transpose()?;
            let core_filter = stateset_core::ApprovalFilter {
                status,
                requested_by: f.requested_by,
                tenant_id: f.tenant_id,
                store_id: f.store_id,
                command_type: f.command_type,
                limit: f.limit,
            };
            let commerce = self.commerce.get()?;
            let rows = commerce
                .approvals()
                .list(&core_filter)
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            Ok(rows.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// Approve a pending, unexpired request (rejects self-approval fail-closed).
    #[napi]
    pub async fn approve(
        &self,
        id: String,
        decided_by: String,
        note: Option<String>,
    ) -> Result<ApprovalRequestOutput> {
        guard_async(async move {
            let uuid = parse_uuid(&id, "approval id")?;
            let decision = stateset_core::ApprovalDecisionInput { decided_by, note };
            let commerce = self.commerce.get()?;
            let updated = commerce
                .approvals()
                .approve(uuid, &decision)
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            Ok(updated.into())
        })
        .await
    }

    /// Deny a pending, unexpired request (rejects self-denial fail-closed).
    #[napi]
    pub async fn deny(
        &self,
        id: String,
        decided_by: String,
        note: Option<String>,
    ) -> Result<ApprovalRequestOutput> {
        guard_async(async move {
            let uuid = parse_uuid(&id, "approval id")?;
            let decision = stateset_core::ApprovalDecisionInput { decided_by, note };
            let commerce = self.commerce.get()?;
            let updated = commerce
                .approvals()
                .deny(uuid, &decision)
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            Ok(updated.into())
        })
        .await
    }

    /// Expire all pending approval requests whose `expires_at <= now`.
    #[napi]
    pub async fn expire_stale(&self, now_rfc3339: Option<String>) -> Result<i64> {
        guard_async(async move {
            let now = parse_optional_datetime(now_rfc3339, "now")?.unwrap_or_else(chrono::Utc::now);
            let commerce = self.commerce.get()?;
            let count = commerce
                .approvals()
                .expire_stale(now)
                .map_err(|e| from_cause(ErrCode::Internal, e))?;
            Ok(i64::try_from(count).unwrap_or(i64::MAX))
        })
        .await
    }

    /// Mint `ApprovalEvidence` JSON for an approved, unexpired request.
    #[napi]
    pub async fn evidence_for(&self, id: String) -> Result<String> {
        guard_async(async move {
            let uuid = parse_uuid(&id, "approval id")?;
            let commerce = self.commerce.get()?;
            let evidence = commerce
                .approvals()
                .evidence_for(uuid)
                .map_err(|e| from_cause(ErrCode::Validation, e))?;
            serde_json::to_string(&evidence)
                .map_err(|e| wrap(ErrCode::Internal, "ApprovalEvidence serialization failed", e))
        })
        .await
    }
}
