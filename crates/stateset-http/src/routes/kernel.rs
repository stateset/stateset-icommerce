//! Kernel receipt audit-chain and durable economic budget endpoints.
//!
//! Every governed kernel command seals its receipt into an append-only hash
//! chain. The audit endpoints recompute that chain, mint portable checkpoints,
//! and export self-contained bundles for offline verification. The budget
//! endpoints let operators inspect and provision immutable durable monetary
//! authority (`EconomicBudget`) for governed agents.
//!
//! # Authorization
//!
//! These are operator-only `/api/v1` routes behind bearer authentication and
//! the fail-closed authorization middleware (`route_policy.rs`):
//! - Read/list endpoints (`GET /api/v1/kernel/...`) map to `kernel` with
//!   `ActionClass::Read` / `ActionClass::List` and `Access::Operator`.
//! - Provisioning a durable monetary budget (`POST /api/v1/kernel/budgets`)
//!   maps to `ActionClass::ManageFinance` (Admin permission level) and
//!   `Access::Operator`, so a standard write key or customer principal cannot
//!   grant itself monetary authority.

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use stateset_core::{
    ApprovalDecisionInput, ApprovalFilter, ApprovalRequest, ApprovalRequestStatus,
    CreateApprovalRequest, CurrencyCode, EconomicBudget, EconomicBudgetFilter, MoneyWire,
};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::error::{ErrorBody, HttpError};
use crate::state::{AppState, tenant_id_from_headers};

/// Result of recomputing the kernel receipt audit chain.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct KernelAuditVerificationResponse {
    /// Whether every link and every materialized receipt verified.
    pub valid: bool,
    /// Number of sealed receipts in the chain.
    pub entries: u64,
    /// Hash of the newest sealed receipt, if any.
    pub head_hash: Option<String>,
    /// First chain position that failed verification, if any.
    pub first_invalid_sequence: Option<i64>,
}

/// Portable, self-hashed checkpoint of the audit chain head.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct KernelAuditCheckpointResponse {
    pub contract_version: String,
    pub algorithm: String,
    pub entries: u64,
    pub head_hash: Option<String>,
    pub generated_at: String,
    pub checkpoint_hash: String,
}

/// Single entry inside a portable audit bundle.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct KernelAuditBundleEntryResponse {
    pub sequence: i64,
    pub request_hash: String,
    pub previous_audit_hash: Option<String>,
    pub audit_hash: String,
    #[schema(value_type = Object)]
    pub receipt: serde_json::Value,
}

/// Portable, database-free export of the full receipt audit chain plus checkpoint.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct KernelAuditBundleResponse {
    pub contract_version: String,
    pub algorithm: String,
    pub entries: Vec<KernelAuditBundleEntryResponse>,
    pub checkpoint: KernelAuditCheckpointResponse,
}

/// Exact-decimal monetary amount and ISO 4217 currency code.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MoneyWireDto {
    /// Exact base-10 decimal string (never floating point), e.g. `"250.00"`.
    pub amount: String,
    /// ISO 4217 currency code, e.g. `"USD"`.
    pub currency: String,
}

impl From<MoneyWire> for MoneyWireDto {
    fn from(value: MoneyWire) -> Self {
        Self { amount: value.amount, currency: value.currency.to_string() }
    }
}

/// Immutable operator-provisioned economic budget definition.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EconomicBudgetDto {
    pub budget_id: String,
    pub principal_id: String,
    pub tenant_id: Option<String>,
    pub store_id: Option<String>,
    pub limit: MoneyWireDto,
    pub valid_from: String,
    pub expires_at: String,
}

impl From<EconomicBudget> for EconomicBudgetDto {
    fn from(budget: EconomicBudget) -> Self {
        Self {
            budget_id: budget.budget_id,
            principal_id: budget.principal_id,
            tenant_id: budget.tenant_id,
            store_id: budget.store_id,
            limit: budget.limit.into(),
            valid_from: budget.valid_from.to_rfc3339(),
            expires_at: budget.expires_at.to_rfc3339(),
        }
    }
}

/// Current exact committed and available balance of a durable economic budget.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EconomicBudgetStatusResponse {
    pub budget: EconomicBudgetDto,
    pub committed: MoneyWireDto,
    pub available: MoneyWireDto,
}

impl From<stateset_core::EconomicBudgetStatus> for EconomicBudgetStatusResponse {
    fn from(status: stateset_core::EconomicBudgetStatus) -> Self {
        Self {
            budget: status.budget.into(),
            committed: status.committed.into(),
            available: status.available.into(),
        }
    }
}

/// List response for operator-provisioned economic budgets.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EconomicBudgetListResponse {
    pub budgets: Vec<EconomicBudgetStatusResponse>,
    pub total: usize,
}

/// Immutable ledger debit recorded against an economic budget.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EconomicBudgetCommitmentResponse {
    pub command_id: String,
    pub idempotency_key: String,
    pub budget_id: String,
    pub amount: MoneyWireDto,
    pub created_at: String,
}

impl From<stateset_core::EconomicBudgetCommitment> for EconomicBudgetCommitmentResponse {
    fn from(commitment: stateset_core::EconomicBudgetCommitment) -> Self {
        Self {
            command_id: commitment.command_id.to_string(),
            idempotency_key: commitment.idempotency_key,
            budget_id: commitment.budget_id,
            amount: commitment.amount.into(),
            created_at: commitment.created_at.to_rfc3339(),
        }
    }
}

/// List response for immutable commitments against a single budget.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EconomicBudgetCommitmentListResponse {
    pub budget_id: String,
    pub commitments: Vec<EconomicBudgetCommitmentResponse>,
    pub total: usize,
}

/// Request body for `POST /api/v1/kernel/budgets`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProvisionEconomicBudgetRequest {
    pub budget_id: String,
    pub principal_id: String,
    #[serde(default)]
    pub tenant_id: Option<String>,
    #[serde(default)]
    pub store_id: Option<String>,
    pub limit: MoneyWireDto,
    /// RFC3339 start timestamp of the budget validity window.
    pub valid_from: String,
    /// RFC3339 end timestamp of the budget validity window.
    pub expires_at: String,
}

/// Query filters for `GET /api/v1/kernel/budgets`.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListBudgetsQuery {
    pub principal_id: Option<String>,
    pub tenant_id: Option<String>,
    pub store_id: Option<String>,
    pub currency: Option<String>,
    pub limit: Option<u32>,
}

/// Query parameters for `GET /api/v1/kernel/budgets/{budget_id}/commitments`.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListBudgetCommitmentsQuery {
    pub limit: Option<u32>,
}

/// Live delivery health snapshot of the durable `kernel_outbox`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct KernelOutboxHealthResponse {
    pub ready: u64,
    pub leased: u64,
    pub delayed: u64,
    pub dead_lettered: u64,
    pub published: u64,
    /// Total unpublished, non-dead-lettered backlog (`ready + leased + delayed`).
    pub pending_total: u64,
}

impl From<stateset_embedded::KernelOutboxHealth> for KernelOutboxHealthResponse {
    fn from(h: stateset_embedded::KernelOutboxHealth) -> Self {
        Self {
            ready: h.ready,
            leased: h.leased,
            delayed: h.delayed,
            dead_lettered: h.dead_lettered,
            published: h.published,
            pending_total: h.ready.saturating_add(h.leased).saturating_add(h.delayed),
        }
    }
}

/// Serialized durable outbox event returned by operator inspection endpoints.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct KernelOutboxEventResponse {
    pub id: String,
    pub event_type: String,
    pub aggregate_type: String,
    pub aggregate_id: String,
    #[schema(value_type = Object)]
    pub payload: serde_json::Value,
    pub command_id: Option<String>,
    pub idempotency_key: Option<String>,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub created_at: String,
    pub next_attempt_at: Option<String>,
    pub dead_lettered_at: Option<String>,
    pub tier: String,
}

impl From<stateset_embedded::KernelOutboxEvent> for KernelOutboxEventResponse {
    fn from(event: stateset_embedded::KernelOutboxEvent) -> Self {
        Self {
            id: event.id.to_string(),
            event_type: event.event_type,
            aggregate_type: event.aggregate_type,
            aggregate_id: event.aggregate_id,
            payload: event.payload,
            command_id: event.command_id.map(|id| id.to_string()),
            idempotency_key: event.idempotency_key,
            attempts: event.attempts,
            last_error: event.last_error,
            created_at: event.created_at.to_rfc3339(),
            next_attempt_at: event.next_attempt_at.map(|ts| ts.to_rfc3339()),
            dead_lettered_at: event.dead_lettered_at.map(|ts| ts.to_rfc3339()),
            tier: event.tier,
        }
    }
}

/// Query parameters for `GET /api/v1/kernel/outbox/dead-letters`.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListOutboxDeadLettersQuery {
    pub limit: Option<u32>,
}

/// List response for `GET /api/v1/kernel/outbox/dead-letters`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OutboxDeadLetterListResponse {
    pub dead_letters: Vec<KernelOutboxEventResponse>,
    pub total: usize,
}

/// Request body for `POST /api/v1/kernel/outbox/dead-letters/{id}/redrive`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct RedriveDeadLetterRequest {
    /// Reset attempt count back to 0 when returning the event to ready (default `true`).
    #[serde(default)]
    pub reset_attempts: Option<bool>,
}

/// Response body for `POST /api/v1/kernel/outbox/dead-letters/{id}/redrive`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct RedriveDeadLetterResponse {
    pub id: String,
    pub redriven: bool,
    pub reset_attempts: bool,
}

/// Ready-to-attach approval evidence minted from an approved queue request.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApprovalEvidenceResponse {
    pub approval_id: String,
    pub approved_by: String,
    pub scope: String,
    pub tenant_id: Option<String>,
    pub store_id: Option<String>,
    pub idempotency_key: Option<String>,
    pub approved_at: String,
    pub expires_at: Option<String>,
}

impl From<stateset_core::ApprovalEvidence> for ApprovalEvidenceResponse {
    fn from(ev: stateset_core::ApprovalEvidence) -> Self {
        Self {
            approval_id: ev.approval_id,
            approved_by: ev.approved_by,
            scope: ev.scope,
            tenant_id: ev.tenant_id,
            store_id: ev.store_id,
            idempotency_key: ev.idempotency_key,
            approved_at: ev.approved_at.to_rfc3339(),
            expires_at: ev.expires_at.map(|ts| ts.to_rfc3339()),
        }
    }
}

/// Persisted multi-agent approval queue entry.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApprovalRequestResponse {
    pub id: String,
    pub command_type: String,
    pub idempotency_key: String,
    pub requested_by: String,
    pub tenant_id: Option<String>,
    pub store_id: Option<String>,
    pub scope: String,
    pub reason: Option<String>,
    pub amount: Option<MoneyWireDto>,
    #[schema(value_type = Object)]
    pub payload_summary: serde_json::Value,
    pub status: String,
    pub decided_by: Option<String>,
    pub decision_note: Option<String>,
    pub decided_at: Option<String>,
    pub expires_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<ApprovalRequest> for ApprovalRequestResponse {
    fn from(req: ApprovalRequest) -> Self {
        Self {
            id: req.id.to_string(),
            command_type: req.command_type,
            idempotency_key: req.idempotency_key,
            requested_by: req.requested_by,
            tenant_id: req.tenant_id,
            store_id: req.store_id,
            scope: req.scope,
            reason: req.reason,
            amount: req.amount.map(Into::into),
            payload_summary: req.payload_summary,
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

/// List response for `GET /api/v1/kernel/approvals`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApprovalRequestListResponse {
    pub approvals: Vec<ApprovalRequestResponse>,
    pub total: usize,
}

/// Request body for `POST /api/v1/kernel/approvals`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateApprovalRequestDto {
    pub command_type: String,
    pub idempotency_key: String,
    pub requested_by: String,
    #[serde(default)]
    pub tenant_id: Option<String>,
    #[serde(default)]
    pub store_id: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub amount: Option<MoneyWireDto>,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub payload_summary: serde_json::Value,
    /// Optional RFC3339 expiry timestamp after which the request can no longer be approved.
    #[serde(default)]
    pub expires_at: Option<String>,
}

/// Request body for `POST /api/v1/kernel/approvals/{id}/approve` and `/deny`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApprovalDecisionRequestDto {
    pub decided_by: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// Response returned after approving or denying a queued approval request.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ApprovalDecisionResponse {
    pub approval: ApprovalRequestResponse,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_evidence: Option<ApprovalEvidenceResponse>,
}

/// Query filters for `GET /api/v1/kernel/approvals`.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListApprovalsQuery {
    pub status: Option<String>,
    pub requested_by: Option<String>,
    pub tenant_id: Option<String>,
    pub store_id: Option<String>,
    pub command_type: Option<String>,
    pub limit: Option<u32>,
}

/// Build the kernel sub-router.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/kernel/audit", get(verify_audit_chain))
        .route("/kernel/audit/checkpoint", get(audit_checkpoint))
        .route("/kernel/audit/bundle", get(export_audit_bundle))
        .route("/kernel/state-proof", get(export_state_proof))
        .route("/kernel/state-proof/verify-quorum", post(verify_quorum_state_proof))
        .route("/kernel/pq-finality/verify", post(verify_pq_finality))
        .route(
            "/kernel/pq-finality/checkpoints",
            get(list_pq_finality_checkpoints).post(anchor_pq_finality_checkpoint),
        )
        .route("/kernel/budgets", get(list_economic_budgets).post(provision_economic_budget))
        .route("/kernel/budgets/{budget_id}", get(get_economic_budget))
        .route("/kernel/budgets/{budget_id}/commitments", get(list_economic_budget_commitments))
        .route("/kernel/outbox/health", get(outbox_health))
        .route("/kernel/outbox/dead-letters", get(list_outbox_dead_letters))
        .route("/kernel/outbox/dead-letters/{id}/redrive", post(redrive_outbox_dead_letter))
        .route("/kernel/approvals", get(list_approval_requests).post(create_approval_request))
        .route("/kernel/approvals/{id}", get(get_approval_request))
        .route("/kernel/approvals/{id}/approve", post(approve_approval_request))
        .route("/kernel/approvals/{id}/deny", post(deny_approval_request))
}

/// Query parameters for `GET /api/v1/kernel/state-proof`.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportStateProofQuery {
    /// Optional signing mode:
    /// - `"mldsa87-sha384"`: full 48-byte `SHA-384` CNSA 2.0 Level 5 FIPS 204 `ML-DSA-87` (`STATESET_STATE_PROOF_MLDSA87_SEED_HEX`)
    /// - `"ed25519+mldsa87-sha384"` / `"hybrid-sha384"`: full 48-byte `SHA-384` hybrid Ed25519 + ML-DSA-87
    /// - `"mldsa87"`: legacy 32-byte-truncated ML-DSA-87 (rejected when `STATESET_SECURITY_PROFILE=cnsa-2.0`)
    /// - `"true"` / `"1"` / `"ed25519"`: classical Ed25519 (rejected when `STATESET_SECURITY_PROFILE=cnsa-2.0`)
    #[serde(default)]
    pub sign: Option<String>,
}

fn parse_cnsa2_strict_from_values(
    profile: Option<&str>,
    kernel_flag: Option<&str>,
    global_flag: Option<&str>,
) -> bool {
    let profile_strict = profile.is_some_and(|v| {
        let norm = v.trim().to_ascii_lowercase();
        norm == "cnsa-2.0" || norm == "cnsa2" || norm == "cnsa2_strict"
    });
    let flag_truthy = |v: Option<&str>| {
        v.is_some_and(|raw| {
            matches!(raw.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")
        })
    };
    profile_strict || flag_truthy(kernel_flag) || flag_truthy(global_flag)
}

pub(crate) fn is_http_cnsa2_strict_enabled() -> bool {
    let profile = std::env::var("STATESET_SECURITY_PROFILE").ok();
    let kernel_flag = std::env::var("STATESET_KERNEL_CNSA2_STRICT").ok();
    let global_flag = std::env::var("STATESET_CNSA2_STRICT").ok();
    parse_cnsa2_strict_from_values(
        profile.as_deref(),
        kernel_flag.as_deref(),
        global_flag.as_deref(),
    )
}

fn resolve_quorum_security_policy(
    requested: Option<&str>,
    strict_cnsa2: bool,
) -> Result<stateset_embedded::StateProofSecurityPolicy, HttpError> {
    let parsed = match requested {
        Some(raw) if !raw.trim().is_empty() => Some(
            raw.parse::<stateset_embedded::StateProofSecurityPolicy>()
                .map_err(|err| HttpError::BadRequest(err.to_string()))?,
        ),
        _ => None,
    };
    if strict_cnsa2 {
        if let Some(policy) = parsed
            && policy != stateset_embedded::StateProofSecurityPolicy::Cnsa2Strict
        {
            return Err(HttpError::BadRequest(
                "CNSA 2.0 strict mode forbids downgrading quorum verification security_policy below cnsa2_strict"
                    .to_string(),
            ));
        }
        return Ok(stateset_embedded::StateProofSecurityPolicy::Cnsa2Strict);
    }
    Ok(parsed.unwrap_or(stateset_embedded::StateProofSecurityPolicy::LegacyCompatible))
}

/// `GET /api/v1/kernel/state-proof` — export an offline-verifiable CNSA 2.0
/// (`SHA-384`) Merkle state proof bundle over the store's audit chain, orders,
/// inventory, and General Ledger trial balance.
///
/// Pass `?sign=mldsa87-sha384` or `?sign=ed25519+mldsa87-sha384` for strict CNSA 2.0
/// Level 5 attestation over the full 48-byte `SHA-384` digest (or legacy `?sign=mldsa87`
/// / `?sign=ed25519` when strict CNSA 2.0 mode is not enabled).
#[utoipa::path(get, operation_id = "kernel_export_state_proof", path = "/api/v1/kernel/state-proof", tag = "kernel",
    params(ExportStateProofQuery),
    responses((status = 200, description = "Verifiable CNSA 2.0 (SHA-384) store state proof or signed envelope (ML-DSA-87 / Hybrid / Ed25519)"),
        (status = 400, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn export_state_proof(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ExportStateProofQuery>,
) -> Result<Json<serde_json::Value>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let ed_seed_hex = std::env::var("STATESET_STATE_PROOF_SIGNING_KEY_HEX").ok();
    let pqc_seed_hex = std::env::var("STATESET_STATE_PROOF_MLDSA87_SEED_HEX").ok();
    let signer_id = std::env::var("STATESET_STATE_PROOF_SIGNER_ID").ok();
    let strict_cnsa2 = is_http_cnsa2_strict_enabled();
    let value = export_state_proof_with_signing_opts(
        &state,
        tenant_id,
        query.sign.as_deref(),
        ed_seed_hex,
        pqc_seed_hex,
        signer_id,
        strict_cnsa2,
    )
    .await?;
    Ok(Json(value))
}

/// Request body for `POST /api/v1/kernel/state-proof/verify-quorum`.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct VerifyQuorumStateProofRequest {
    /// Quorum-signed CNSA 2.0 (`SHA-384`) state proof bundle (`QuorumSignedStateProof`).
    #[schema(value_type = Object)]
    pub quorum_state_proof: serde_json::Value,
    /// Legacy map of trusted `signer_id` to 64-character hex Ed25519 public key.
    #[serde(default)]
    pub trusted_keys: std::collections::BTreeMap<String, String>,
    /// Optional algorithm-agile trusted key registry (`{ [signer_id]: { algorithm: "mldsa87" | "ed25519+mldsa87" | "ed25519", ... } }`).
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub trusted_pqc_keys: Option<serde_json::Value>,
    /// Optional minimum security policy: `"legacy_compatible"`, `"post_quantum_required"`, or `"cnsa2_strict"`.
    #[serde(default)]
    pub security_policy: Option<String>,
    /// Minimum number of distinct valid trusted signer attestations required (defaults to `2`).
    pub required_threshold: Option<usize>,
}

/// `POST /api/v1/kernel/state-proof/verify-quorum` — verify an algorithm-agile M-of-N
/// (Ed25519, pure CNSA 2.0 Level 5 ML-DSA-87, or Hybrid) quorum-signed state proof
/// completely offline with optional CNSA 2.0 strict policy enforcement.
#[utoipa::path(post, operation_id = "kernel_verify_quorum_state_proof", path = "/api/v1/kernel/state-proof/verify-quorum", tag = "kernel",
    request_body = VerifyQuorumStateProofRequest,
    responses((status = 200, description = "Quorum state proof verified valid"),
        (status = 400, body = ErrorBody),
        (status = 422, description = "Quorum state proof failed verification"),
        (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(req))]
pub(crate) async fn verify_quorum_state_proof(
    Json(req): Json<VerifyQuorumStateProofRequest>,
) -> Result<(StatusCode, Json<serde_json::Value>), HttpError> {
    let quorum = serde_json::from_value(req.quorum_state_proof)
        .map_err(|err| HttpError::BadRequest(format!("invalid quorum_state_proof JSON: {err}")))?;
    let required_threshold = req.required_threshold.unwrap_or(2);
    let policy = resolve_quorum_security_policy(
        req.security_policy.as_deref(),
        is_http_cnsa2_strict_enabled(),
    )?;

    let mut trusted: std::collections::BTreeMap<String, stateset_embedded::QuorumTrustedKey> = req
        .trusted_keys
        .into_iter()
        .map(|(k, v)| (k, stateset_embedded::QuorumTrustedKey::Ed25519 { public_key_hex: v }))
        .collect();
    if let Some(pqc_val) = req.trusted_pqc_keys {
        let parsed: std::collections::BTreeMap<String, stateset_embedded::QuorumTrustedKey> =
            serde_json::from_value(pqc_val).map_err(|err| {
                HttpError::BadRequest(format!("invalid trusted_pqc_keys JSON: {err}"))
            })?;
        trusted.extend(parsed);
    }

    let report = stateset_embedded::KernelAudit::verify_quorum_state_proof_with_policy(
        &quorum,
        &trusted,
        required_threshold,
        policy,
    )
    .map_err(|err| HttpError::BadRequest(err.to_string()))?;
    let status = if report.valid { StatusCode::OK } else { StatusCode::UNPROCESSABLE_ENTITY };
    let body = serde_json::to_value(report).map_err(|err| {
        HttpError::InternalError(format!("quorum verification serialization failed: {err}"))
    })?;
    Ok((status, Json(body)))
}

/// Request body for `POST /api/v1/kernel/pq-finality/verify`.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct VerifyPqFinalityRequest {
    /// Chain-linked `VES_PQ_FINALITY_SHA384_V1` checkpoint JSON (`PqFinalityCheckpoint`).
    #[schema(value_type = Object)]
    pub checkpoint: serde_json::Value,
    /// Trusted dual-family PQ witness policy JSON (`PqFinalityPolicy`).
    #[schema(value_type = Object)]
    pub policy: serde_json::Value,
    /// Optional expected 96-character hex SHA-384 checkpoint digest to cross-check.
    #[serde(default)]
    pub expected_checkpoint_sha384: Option<String>,
}

/// Verification verdict returned by `POST /api/v1/kernel/pq-finality/verify`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct VerifyPqFinalityResponse {
    /// Whether the checkpoint achieved PQ hard finality under the policy.
    pub finalized: bool,
    /// 96-character hex SHA-384 checkpoint digest for epoch chaining.
    pub checkpoint_sha384: String,
    /// Monotonic checkpoint epoch number.
    pub epoch: u64,
    /// Inclusive starting event sequence number.
    pub start_sequence: u64,
    /// Inclusive ending event sequence number.
    pub end_sequence: u64,
    /// Minimum distinct valid witnesses required by policy.
    pub quorum_threshold: usize,
    /// Whether policy required both module-lattice and hash-based witnesses.
    pub require_dual_family: bool,
    /// Distinct valid witness IDs that attested this checkpoint.
    pub verified_witnesses: Vec<String>,
    /// Distinct mathematical hardness families verified (`"module-lattice"`, `"hash-based"`).
    pub verified_families: Vec<String>,
    /// Failure reasons when `finalized == false`.
    pub errors: Vec<String>,
}

/// Query parameters for `GET /api/v1/kernel/pq-finality/checkpoints`.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListPqFinalityCheckpointsQuery {
    /// Maximum checkpoints to return (default 200, max 1000).
    pub limit: Option<u32>,
}

/// Durably anchored dual-family PQ hard-finality checkpoint record returned by HTTP endpoints.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AnchoredPqFinalityCheckpointResponse {
    pub epoch: u64,
    pub tenant_id: String,
    pub store_id: String,
    pub start_sequence: u64,
    pub end_sequence: u64,
    pub merkle_root_sha384: String,
    pub previous_checkpoint_sha384: Option<String>,
    pub checkpoint_sha384: String,
    pub quorum_threshold: u32,
    pub require_dual_family: bool,
    pub verified_witnesses: Vec<String>,
    pub verified_families: Vec<String>,
    pub anchored_at: String,
}

impl From<stateset_embedded::AnchoredPqFinalityCheckpoint>
    for AnchoredPqFinalityCheckpointResponse
{
    fn from(r: stateset_embedded::AnchoredPqFinalityCheckpoint) -> Self {
        Self {
            epoch: r.epoch,
            tenant_id: r.tenant_id,
            store_id: r.store_id,
            start_sequence: r.start_sequence,
            end_sequence: r.end_sequence,
            merkle_root_sha384: r.merkle_root_sha384,
            previous_checkpoint_sha384: r.previous_checkpoint_sha384,
            checkpoint_sha384: r.checkpoint_sha384,
            quorum_threshold: r.quorum_threshold,
            require_dual_family: r.require_dual_family,
            verified_witnesses: r.verified_witnesses,
            verified_families: r.verified_families,
            anchored_at: r.anchored_at.to_rfc3339(),
        }
    }
}

/// Response body for `GET /api/v1/kernel/pq-finality/checkpoints`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ListPqFinalityCheckpointsResponse {
    pub finalized_epoch: Option<u64>,
    pub finalized_sequence: u64,
    pub latest_checkpoint_sha384: Option<String>,
    pub total: usize,
    pub checkpoints: Vec<AnchoredPqFinalityCheckpointResponse>,
}

/// Response body for `POST /api/v1/kernel/pq-finality/checkpoints`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AnchorPqFinalityResponse {
    pub anchored: bool,
    pub idempotent_replay: bool,
    pub verification: VerifyPqFinalityResponse,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<AnchoredPqFinalityCheckpointResponse>,
}

/// `GET /api/v1/kernel/pq-finality/checkpoints` — list durably anchored dual-family
/// post-quantum hard-finality checkpoints ordered by ascending epoch.
#[utoipa::path(get, operation_id = "kernel_list_pq_finality_checkpoints", path = "/api/v1/kernel/pq-finality/checkpoints", tag = "kernel",
    params(ListPqFinalityCheckpointsQuery),
    responses((status = 200, description = "Anchored dual-family PQ hard-finality checkpoints", body = ListPqFinalityCheckpointsResponse),
        (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn list_pq_finality_checkpoints(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListPqFinalityCheckpointsQuery>,
) -> Result<Json<ListPqFinalityCheckpointsResponse>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let limit = query.limit;
    let records = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.kernel_audit()?.list_pq_finality_checkpoints(limit)?)
        })
        .await?;
    let latest = records.last();
    let finalized_epoch = latest.map(|r| r.epoch);
    let finalized_sequence = latest.map_or(0, |r| r.end_sequence);
    let latest_checkpoint_sha384 = latest.map(|r| r.checkpoint_sha384.clone());
    let checkpoints: Vec<AnchoredPqFinalityCheckpointResponse> =
        records.into_iter().map(Into::into).collect();
    let total = checkpoints.len();
    Ok(Json(ListPqFinalityCheckpointsResponse {
        finalized_epoch,
        finalized_sequence,
        latest_checkpoint_sha384,
        total,
        checkpoints,
    }))
}

/// Operator-configured trusted PQ finality witness policy JSON.
/// When set, `POST /api/v1/kernel/pq-finality/checkpoints` enforces this
/// server-owned policy instead of trusting a caller-supplied witness list.
pub(crate) const PQ_FINALITY_POLICY_ENV: &str = "STATESET_PQ_FINALITY_POLICY_JSON";

pub(crate) fn validate_operator_pq_finality_policy_json(
    raw: &str,
    strict_cnsa2: bool,
) -> Result<serde_json::Value, String> {
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|err| format!("invalid {PQ_FINALITY_POLICY_ENV} JSON: {err}"))?;
    let parsed: stateset_crypto::pq_finality::PqFinalityPolicy =
        serde_json::from_value(value.clone())
            .map_err(|err| format!("invalid {PQ_FINALITY_POLICY_ENV} schema: {err}"))?;
    if parsed.quorum_threshold == 0 {
        return Err(format!("{PQ_FINALITY_POLICY_ENV} quorum_threshold must be >= 1"));
    }
    if parsed.witnesses.is_empty() {
        return Err(format!(
            "{PQ_FINALITY_POLICY_ENV} must configure at least one trusted witness"
        ));
    }
    if strict_cnsa2 {
        if !parsed.require_dual_family {
            return Err(format!(
                "{PQ_FINALITY_POLICY_ENV} must set require_dual_family = true under CNSA 2.0 strict mode"
            ));
        }
        if parsed.quorum_threshold < 2 {
            return Err(format!(
                "{PQ_FINALITY_POLICY_ENV} must set quorum_threshold >= 2 under CNSA 2.0 strict mode"
            ));
        }
        let has_lattice = parsed
            .witnesses
            .values()
            .any(|w| w.family() == stateset_crypto::pq_finality::PqWitnessFamily::ModuleLattice);
        let has_hash = parsed
            .witnesses
            .values()
            .any(|w| w.family() == stateset_crypto::pq_finality::PqWitnessFamily::HashBased);
        if !has_lattice || !has_hash {
            return Err(format!(
                "{PQ_FINALITY_POLICY_ENV} must include both module-lattice and hash-based witnesses under CNSA 2.0 strict mode"
            ));
        }
    }
    Ok(value)
}

fn resolve_anchor_pq_finality_policy_with_mode(
    req_policy: serde_json::Value,
    operator_policy_env: Option<&str>,
    strict_cnsa2: bool,
) -> Result<serde_json::Value, HttpError> {
    match operator_policy_env.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => validate_operator_pq_finality_policy_json(raw, strict_cnsa2).map_err(|err| {
            HttpError::InternalError(format!("invalid operator configuration: {err}"))
        }),
        None if strict_cnsa2 => Err(HttpError::InternalError(format!(
            "CNSA 2.0 strict mode requires operator-configured {PQ_FINALITY_POLICY_ENV} to anchor PQ finality checkpoints"
        ))),
        None => Ok(req_policy),
    }
}

#[cfg(test)]
fn resolve_anchor_pq_finality_policy(
    req_policy: serde_json::Value,
    operator_policy_env: Option<&str>,
) -> Result<serde_json::Value, HttpError> {
    resolve_anchor_pq_finality_policy_with_mode(req_policy, operator_policy_env, false)
}

/// `POST /api/v1/kernel/pq-finality/checkpoints` — verify a dual-family post-quantum
/// hard-finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`) and durably anchor it into the
/// store database, enforcing epoch monotonicity, SHA-384 chain continuity, idempotent
/// replay, and equivocation rejection.
#[utoipa::path(post, operation_id = "kernel_anchor_pq_finality_checkpoint", path = "/api/v1/kernel/pq-finality/checkpoints", tag = "kernel",
    request_body = VerifyPqFinalityRequest,
    responses((status = 201, description = "Dual-family PQ hard-finality checkpoint verified and anchored", body = AnchorPqFinalityResponse),
        (status = 200, description = "Identical checkpoint already anchored (idempotent replay)", body = AnchorPqFinalityResponse),
        (status = 400, body = ErrorBody),
        (status = 403, description = "Checkpoint tenant_id does not match authenticated tenant", body = ErrorBody),
        (status = 409, description = "Equivocation, scope mismatch, epoch regression, or chain mismatch", body = ErrorBody),
        (status = 422, description = "Checkpoint did not achieve PQ hard finality", body = AnchorPqFinalityResponse),
        (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers, req))]
pub(crate) async fn anchor_pq_finality_checkpoint(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(mut req): Json<VerifyPqFinalityRequest>,
) -> Result<(StatusCode, Json<AnchorPqFinalityResponse>), HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let strict_cnsa2 = is_http_cnsa2_strict_enabled();
    let operator_policy_env = std::env::var(PQ_FINALITY_POLICY_ENV).ok();
    req.policy = resolve_anchor_pq_finality_policy_with_mode(
        req.policy,
        operator_policy_env.as_deref(),
        strict_cnsa2,
    )?;
    let checkpoint_raw = req.checkpoint.clone();
    let (verify_status, Json(verification)) = verify_pq_finality_with_opts(req, strict_cnsa2)?;
    if !verification.finalized {
        return Ok((
            verify_status,
            Json(AnchorPqFinalityResponse {
                anchored: false,
                idempotent_replay: false,
                verification,
                record: None,
            }),
        ));
    }

    let checkpoint: stateset_crypto::pq_finality::PqFinalityCheckpoint =
        serde_json::from_value(checkpoint_raw.clone())
            .map_err(|err| HttpError::BadRequest(format!("invalid checkpoint JSON: {err}")))?;
    if state.tenant_db_dir().is_some()
        && let Some(tid) = tenant_id.as_deref()
        && checkpoint.tenant_id != tid
    {
        return Err(HttpError::Forbidden(
            "checkpoint tenant_id does not match authenticated tenant".to_string(),
        ));
    }
    let merkle_root_sha384 = hex::encode(&checkpoint.merkle_root_sha384);
    let previous_checkpoint_sha384 =
        checkpoint.previous_checkpoint_sha384.as_deref().map(hex::encode);
    let quorum_threshold = u32::try_from(verification.quorum_threshold)
        .map_err(|_| HttpError::BadRequest("quorum_threshold exceeds u32 range".into()))?;

    let candidate = stateset_embedded::AnchoredPqFinalityCheckpoint {
        epoch: checkpoint.epoch,
        tenant_id: checkpoint.tenant_id,
        store_id: checkpoint.store_id,
        start_sequence: checkpoint.start_sequence,
        end_sequence: checkpoint.end_sequence,
        merkle_root_sha384,
        previous_checkpoint_sha384,
        checkpoint_sha384: verification.checkpoint_sha384.clone(),
        quorum_threshold,
        require_dual_family: verification.require_dual_family,
        verified_witnesses: verification.verified_witnesses.clone(),
        verified_families: verification.verified_families.clone(),
        checkpoint_json: checkpoint_raw,
        anchored_at: chrono::Utc::now(),
    };

    let outcome = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.kernel_audit()?.anchor_pq_finality_checkpoint_record(&candidate)?)
        })
        .await?;

    let status = if outcome.idempotent_replay { StatusCode::OK } else { StatusCode::CREATED };
    Ok((
        status,
        Json(AnchorPqFinalityResponse {
            anchored: true,
            idempotent_replay: outcome.idempotent_replay,
            verification,
            record: Some(outcome.record.into()),
        }),
    ))
}

/// `POST /api/v1/kernel/pq-finality/verify` — verify a dual-family post-quantum
/// hard-finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`: `ML-DSA-87` lattice +
/// `LMS-SHA256` / `SLH-DSA-SHA2-128s` hash-based quorum) offline.
#[utoipa::path(post, operation_id = "kernel_verify_pq_finality", path = "/api/v1/kernel/pq-finality/verify", tag = "kernel",
    request_body = VerifyPqFinalityRequest,
    responses((status = 200, description = "Dual-family PQ hard-finality checkpoint verified finalized", body = VerifyPqFinalityResponse),
        (status = 400, body = ErrorBody),
        (status = 422, description = "Checkpoint did not achieve PQ hard finality", body = VerifyPqFinalityResponse),
        (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(req))]
pub(crate) async fn verify_pq_finality(
    Json(req): Json<VerifyPqFinalityRequest>,
) -> Result<(StatusCode, Json<VerifyPqFinalityResponse>), HttpError> {
    verify_pq_finality_with_opts(req, is_http_cnsa2_strict_enabled())
}

fn verify_pq_finality_with_opts(
    req: VerifyPqFinalityRequest,
    strict_cnsa2: bool,
) -> Result<(StatusCode, Json<VerifyPqFinalityResponse>), HttpError> {
    let checkpoint: stateset_crypto::pq_finality::PqFinalityCheckpoint =
        serde_json::from_value(req.checkpoint)
            .map_err(|err| HttpError::BadRequest(format!("invalid checkpoint JSON: {err}")))?;
    let policy: stateset_crypto::pq_finality::PqFinalityPolicy = serde_json::from_value(req.policy)
        .map_err(|err| HttpError::BadRequest(format!("invalid policy JSON: {err}")))?;

    let verdict = stateset_crypto::pq_finality::verify_pq_finality_checkpoint(&checkpoint, &policy)
        .map_err(|err| HttpError::BadRequest(err.to_string()))?;

    let checkpoint_sha384 = hex::encode(verdict.checkpoint_sha384);
    let verified_witnesses: Vec<String> = verdict.verified_witnesses.into_iter().collect();
    let mut verified_families: Vec<String> = verdict
        .verified_families
        .iter()
        .map(|f| match f {
            stateset_crypto::pq_finality::PqWitnessFamily::ModuleLattice => {
                "module-lattice".to_string()
            }
            stateset_crypto::pq_finality::PqWitnessFamily::HashBased => "hash-based".to_string(),
        })
        .collect();
    verified_families.sort();

    let mut errors = Vec::new();
    let mut finalized = verdict.finalized;

    if strict_cnsa2 && !policy.require_dual_family {
        finalized = false;
        errors.push("CNSA 2.0 strict mode requires policy.require_dual_family = true".to_string());
    }
    if policy.quorum_threshold == 0 {
        errors.push("policy quorum_threshold must be >= 1".to_string());
    }
    if checkpoint.start_sequence > checkpoint.end_sequence {
        errors.push(format!(
            "checkpoint start_sequence ({}) exceeds end_sequence ({})",
            checkpoint.start_sequence, checkpoint.end_sequence
        ));
    }
    if verified_witnesses.len() < policy.quorum_threshold {
        errors.push(format!(
            "insufficient valid PQ finality witnesses: got {}, required {}",
            verified_witnesses.len(),
            policy.quorum_threshold
        ));
    }
    if policy.require_dual_family
        && (!verdict
            .verified_families
            .contains(&stateset_crypto::pq_finality::PqWitnessFamily::ModuleLattice)
            || !verdict
                .verified_families
                .contains(&stateset_crypto::pq_finality::PqWitnessFamily::HashBased))
    {
        errors.push(format!(
            "dual-family PQ finality requirement not met: observed [{}], required both module-lattice and hash-based",
            verified_families.join(", ")
        ));
    }
    if let Some(expected) = req.expected_checkpoint_sha384
        && !expected.eq_ignore_ascii_case(&checkpoint_sha384)
    {
        finalized = false;
        errors.push(format!(
            "expected_checkpoint_sha384 mismatch: expected {expected}, got {checkpoint_sha384}"
        ));
    }

    let status = if finalized { StatusCode::OK } else { StatusCode::UNPROCESSABLE_ENTITY };
    Ok((
        status,
        Json(VerifyPqFinalityResponse {
            finalized,
            checkpoint_sha384,
            epoch: checkpoint.epoch,
            start_sequence: checkpoint.start_sequence,
            end_sequence: checkpoint.end_sequence,
            quorum_threshold: policy.quorum_threshold,
            require_dual_family: policy.require_dual_family,
            verified_witnesses,
            verified_families,
            errors,
        }),
    ))
}

#[cfg(test)]
async fn export_state_proof_with_signing(
    state: &AppState,
    tenant_id: Option<String>,
    sign: Option<&str>,
    seed_hex: Option<String>,
    signer_id: Option<String>,
) -> Result<serde_json::Value, HttpError> {
    let is_pqc = sign.is_some_and(|s| s.trim().to_ascii_lowercase().contains("mldsa87"));
    let (ed_seed, pqc_seed) = if is_pqc { (None, seed_hex) } else { (seed_hex, None) };
    export_state_proof_with_signing_opts(
        state, tenant_id, sign, ed_seed, pqc_seed, signer_id, false,
    )
    .await
}

async fn export_state_proof_with_signing_opts(
    state: &AppState,
    tenant_id: Option<String>,
    sign: Option<&str>,
    ed_seed_hex: Option<String>,
    pqc_seed_hex: Option<String>,
    signer_id: Option<String>,
    strict_cnsa2: bool,
) -> Result<serde_json::Value, HttpError> {
    let store_id = tenant_id.clone();
    let sign_norm = sign.map(|s| s.trim().to_ascii_lowercase());
    match sign_norm.as_deref() {
        None | Some("" | "false" | "0") => {}
        Some("true" | "1" | "ed25519") => {
            if strict_cnsa2 {
                return Err(HttpError::BadRequest(
                    "CNSA 2.0 strict mode rejects classical-only Ed25519 state proof signing; use sign=mldsa87-sha384 or sign=ed25519+mldsa87-sha384"
                        .into(),
                ));
            }
            let seed_hex = ed_seed_hex.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                HttpError::BadRequest(
                    "Ed25519 state proof signing requires a 64-char hex seed in STATESET_STATE_PROOF_SIGNING_KEY_HEX"
                        .into(),
                )
            })?;
            let signer = signer_id
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("node:{}", store_id.as_deref().unwrap_or("default")));
            return state
                .run_blocking(tenant_id.as_deref(), move |commerce| {
                    let (public_key_hex, signed_state_proof) = commerce
                        .export_signed_state_proof_ed25519_hex(
                            store_id.as_deref(),
                            signer,
                            &seed_hex,
                        )
                        .map_err(|err| match err {
                            stateset_core::CommerceError::ValidationError(msg) => {
                                HttpError::BadRequest(msg)
                            }
                            other => HttpError::from(other),
                        })?;
                    Ok(serde_json::json!({
                        "public_key_hex": public_key_hex,
                        "signed_state_proof": signed_state_proof,
                    }))
                })
                .await;
        }
        Some("mldsa87") => {
            if strict_cnsa2 {
                return Err(HttpError::BadRequest(
                    "CNSA 2.0 strict mode rejects legacy truncated 'mldsa87'; use sign=mldsa87-sha384 or sign=ed25519+mldsa87-sha384"
                        .into(),
                ));
            }
            let seed_hex = pqc_seed_hex.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                HttpError::BadRequest(
                    "ML-DSA-87 state proof signing requires a 64-char hex seed in STATESET_STATE_PROOF_MLDSA87_SEED_HEX"
                        .into(),
                )
            })?;
            let signer = signer_id
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("node:{}", store_id.as_deref().unwrap_or("default")));
            return state
                .run_blocking(tenant_id.as_deref(), move |commerce| {
                    let (public_key_hex, signed_state_proof) = commerce
                        .export_signed_state_proof_mldsa87_hex(
                            store_id.as_deref(),
                            signer,
                            &seed_hex,
                        )
                        .map_err(|err| match err {
                            stateset_core::CommerceError::ValidationError(msg) => {
                                HttpError::BadRequest(msg)
                            }
                            other => HttpError::from(other),
                        })?;
                    Ok(serde_json::json!({
                        "public_key_hex": public_key_hex,
                        "signed_state_proof": signed_state_proof,
                    }))
                })
                .await;
        }
        Some("mldsa87-sha384" | "cnsa2") => {
            let seed_hex = pqc_seed_hex.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                HttpError::BadRequest(
                    "ML-DSA-87 SHA-384 state proof signing requires a 64-char hex seed in STATESET_STATE_PROOF_MLDSA87_SEED_HEX"
                        .into(),
                )
            })?;
            let signer = signer_id
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("node:{}", store_id.as_deref().unwrap_or("default")));
            return state
                .run_blocking(tenant_id.as_deref(), move |commerce| {
                    let (public_key_hex, signed_state_proof) = commerce
                        .export_signed_state_proof_mldsa87_sha384_hex(
                            store_id.as_deref(),
                            signer,
                            &seed_hex,
                        )
                        .map_err(|err| match err {
                            stateset_core::CommerceError::ValidationError(msg) => {
                                HttpError::BadRequest(msg)
                            }
                            other => HttpError::from(other),
                        })?;
                    Ok(serde_json::json!({
                        "public_key_hex": public_key_hex,
                        "signed_state_proof": signed_state_proof,
                    }))
                })
                .await;
        }
        Some("ed25519+mldsa87-sha384" | "hybrid-sha384") => {
            let ed_seed = ed_seed_hex.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                HttpError::BadRequest(
                    "Hybrid state proof signing requires a 64-char hex seed in STATESET_STATE_PROOF_SIGNING_KEY_HEX"
                        .into(),
                )
            })?;
            let pq_seed = pqc_seed_hex.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                HttpError::BadRequest(
                    "Hybrid state proof signing requires a 64-char hex seed in STATESET_STATE_PROOF_MLDSA87_SEED_HEX"
                        .into(),
                )
            })?;
            let signer = signer_id
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("node:{}", store_id.as_deref().unwrap_or("default")));
            return state
                .run_blocking(tenant_id.as_deref(), move |commerce| {
                    let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof) =
                        commerce
                            .export_signed_state_proof_hybrid_sha384_hex(
                                store_id.as_deref(),
                                signer,
                                &ed_seed,
                                &pq_seed,
                            )
                            .map_err(|err| match err {
                                stateset_core::CommerceError::ValidationError(msg) => {
                                    HttpError::BadRequest(msg)
                                }
                                other => HttpError::from(other),
                            })?;
                    Ok(serde_json::json!({
                        "ed25519_public_key_hex": ed25519_public_key_hex,
                        "mldsa87_public_key_hex": mldsa87_public_key_hex,
                        "signed_state_proof": signed_state_proof,
                    }))
                })
                .await;
        }
        Some(other) => {
            return Err(HttpError::BadRequest(format!(
                "unsupported state proof sign mode '{other}' (expected mldsa87-sha384, ed25519+mldsa87-sha384, mldsa87, ed25519, or true)"
            )));
        }
    }

    state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            let p = commerce.export_verifiable_state_proof(store_id.as_deref())?;
            serde_json::to_value(p).map_err(|err| {
                HttpError::InternalError(format!("state proof serialization failed: {err}"))
            })
        })
        .await
}

/// `GET /api/v1/kernel/audit` — recompute the receipt audit chain.
#[utoipa::path(get, operation_id = "kernel_verify_audit_chain", path = "/api/v1/kernel/audit", tag = "kernel",
    responses((status = 200, description = "Audit chain verification", body = KernelAuditVerificationResponse),
        (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn verify_audit_chain(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<KernelAuditVerificationResponse>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    // Verification is synchronous on both backends (the Postgres path bridges
    // to async through the shared runtime, which must not be entered from a
    // Tokio worker), so it runs on a blocking thread.
    let verification = state
        .run_blocking(tenant_id.as_deref(), |commerce| {
            Ok(commerce.kernel_audit()?.verify_chain()?)
        })
        .await?;
    Ok(Json(KernelAuditVerificationResponse {
        valid: verification.valid,
        entries: verification.entries,
        head_hash: verification.head_hash,
        first_invalid_sequence: verification.first_invalid_sequence,
    }))
}

/// Query parameters for `GET /api/v1/kernel/audit/checkpoint`.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportAuditCheckpointQuery {
    /// Optional signing mode:
    /// - `"mldsa87-sha384"` / `"cnsa2"`: full 48-byte `SHA-384` CNSA 2.0 Level 5 `ML-DSA-87`
    /// - `"ed25519+mldsa87-sha384"` / `"hybrid-sha384"`: full 48-byte `SHA-384` hybrid `Ed25519 + ML-DSA-87`
    /// - `"true"` / `"1"` / `"ed25519"`: classical Ed25519 (rejected when `STATESET_SECURITY_PROFILE=cnsa-2.0`)
    #[serde(default)]
    pub sign: Option<String>,
}

/// `GET /api/v1/kernel/audit/checkpoint` — mint a portable chain checkpoint.
///
/// Fails with `400` when the local chain does not verify: a checkpoint of a
/// broken chain would launder the break. Pass `?sign=mldsa87-sha384` or
/// `?sign=ed25519+mldsa87-sha384` for CNSA 2.0 Level 5 signed checkpoints.
#[utoipa::path(get, operation_id = "kernel_audit_checkpoint", path = "/api/v1/kernel/audit/checkpoint", tag = "kernel",
    params(ExportAuditCheckpointQuery),
    responses((status = 200, description = "Portable audit checkpoint or signed CNSA 2.0 checkpoint envelope", body = KernelAuditCheckpointResponse),
        (status = 400, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn audit_checkpoint(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ExportAuditCheckpointQuery>,
) -> Result<Json<serde_json::Value>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let ed_seed_hex = std::env::var("STATESET_CHECKPOINT_SIGNING_KEY_HEX")
        .ok()
        .or_else(|| std::env::var("STATESET_STATE_PROOF_SIGNING_KEY_HEX").ok());
    let pqc_seed_hex = std::env::var("STATESET_CHECKPOINT_MLDSA87_SEED_HEX")
        .ok()
        .or_else(|| std::env::var("STATESET_STATE_PROOF_MLDSA87_SEED_HEX").ok());
    let signer_id = std::env::var("STATESET_CHECKPOINT_SIGNER_ID")
        .ok()
        .or_else(|| std::env::var("STATESET_STATE_PROOF_SIGNER_ID").ok());
    let key_id = std::env::var("STATESET_CHECKPOINT_KEY_ID").ok();
    let strict_cnsa2 = is_http_cnsa2_strict_enabled();
    let value = export_audit_checkpoint_with_signing_opts(
        &state,
        tenant_id,
        query.sign.as_deref(),
        ed_seed_hex,
        pqc_seed_hex,
        signer_id,
        key_id,
        strict_cnsa2,
    )
    .await?;
    Ok(Json(value))
}

#[allow(clippy::too_many_arguments)]
async fn export_audit_checkpoint_with_signing_opts(
    state: &AppState,
    tenant_id: Option<String>,
    sign: Option<&str>,
    ed_seed_hex: Option<String>,
    pqc_seed_hex: Option<String>,
    signer_id: Option<String>,
    key_id: Option<String>,
    strict_cnsa2: bool,
) -> Result<serde_json::Value, HttpError> {
    let sign_norm = sign.map(|s| s.trim().to_ascii_lowercase());
    let default_signer = signer_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("node:{}", tenant_id.as_deref().unwrap_or("default")));
    let default_key_id =
        key_id.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "checkpoint-key-1".to_string());

    match sign_norm.as_deref() {
        None | Some("" | "false" | "0") => {
            let checkpoint = state
                .run_blocking(tenant_id.as_deref(), |commerce| {
                    Ok(commerce.kernel_audit()?.checkpoint()?)
                })
                .await?;
            serde_json::to_value(KernelAuditCheckpointResponse {
                contract_version: checkpoint.contract_version,
                algorithm: checkpoint.algorithm,
                entries: checkpoint.entries,
                head_hash: checkpoint.head_hash,
                generated_at: checkpoint.generated_at.to_rfc3339(),
                checkpoint_hash: checkpoint.checkpoint_hash,
            })
            .map_err(|err| {
                HttpError::InternalError(format!("checkpoint serialization failed: {err}"))
            })
        }
        Some("true" | "1" | "ed25519") => {
            if strict_cnsa2 {
                return Err(HttpError::BadRequest(
                    "CNSA 2.0 strict mode rejects classical-only Ed25519 checkpoint signing; use sign=mldsa87-sha384 or sign=ed25519+mldsa87-sha384"
                        .into(),
                ));
            }
            let seed_hex = ed_seed_hex.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                HttpError::BadRequest(
                    "Ed25519 checkpoint signing requires a 64-char hex seed in STATESET_CHECKPOINT_SIGNING_KEY_HEX"
                        .into(),
                )
            })?;
            state
                .run_blocking(tenant_id.as_deref(), move |commerce| {
                    let (public_key_hex, signed_checkpoint) = commerce
                        .kernel_audit()?
                        .signed_checkpoint_ed25519_hex(default_signer, default_key_id, &seed_hex)
                        .map_err(|err| match err {
                            stateset_core::CommerceError::ValidationError(msg) => {
                                HttpError::BadRequest(msg)
                            }
                            other => HttpError::from(other),
                        })?;
                    Ok(serde_json::json!({
                        "public_key_hex": public_key_hex,
                        "signed_checkpoint": signed_checkpoint,
                    }))
                })
                .await
        }
        Some("mldsa87-sha384" | "cnsa2") => {
            let seed_hex = pqc_seed_hex.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                HttpError::BadRequest(
                    "ML-DSA-87 SHA-384 checkpoint signing requires a 64-char hex seed in STATESET_CHECKPOINT_MLDSA87_SEED_HEX"
                        .into(),
                )
            })?;
            state
                .run_blocking(tenant_id.as_deref(), move |commerce| {
                    let (public_key_hex, signed_checkpoint) = commerce
                        .kernel_audit()?
                        .signed_checkpoint_mldsa87_sha384_hex(
                            default_signer,
                            default_key_id,
                            &seed_hex,
                        )
                        .map_err(|err| match err {
                            stateset_core::CommerceError::ValidationError(msg) => {
                                HttpError::BadRequest(msg)
                            }
                            other => HttpError::from(other),
                        })?;
                    Ok(serde_json::json!({
                        "public_key_hex": public_key_hex,
                        "signed_checkpoint": signed_checkpoint,
                    }))
                })
                .await
        }
        Some("ed25519+mldsa87-sha384" | "hybrid-sha384") => {
            let ed_hex = ed_seed_hex.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                HttpError::BadRequest(
                    "Hybrid SHA-384 checkpoint signing requires STATESET_CHECKPOINT_SIGNING_KEY_HEX"
                        .into(),
                )
            })?;
            let pq_hex = pqc_seed_hex.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                HttpError::BadRequest(
                    "Hybrid SHA-384 checkpoint signing requires STATESET_CHECKPOINT_MLDSA87_SEED_HEX"
                        .into(),
                )
            })?;
            state
                .run_blocking(tenant_id.as_deref(), move |commerce| {
                    let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_checkpoint) =
                        commerce
                            .kernel_audit()?
                            .signed_checkpoint_hybrid_sha384_hex(
                                default_signer,
                                default_key_id,
                                &ed_hex,
                                &pq_hex,
                            )
                            .map_err(|err| match err {
                                stateset_core::CommerceError::ValidationError(msg) => {
                                    HttpError::BadRequest(msg)
                                }
                                other => HttpError::from(other),
                            })?;
                    Ok(serde_json::json!({
                        "ed25519_public_key_hex": ed25519_public_key_hex,
                        "mldsa87_public_key_hex": mldsa87_public_key_hex,
                        "signed_checkpoint": signed_checkpoint,
                    }))
                })
                .await
        }
        Some(other) => Err(HttpError::BadRequest(format!(
            "unsupported checkpoint sign mode '{other}' (expected mldsa87-sha384, ed25519+mldsa87-sha384, ed25519, or true)"
        ))),
    }
}

/// `GET /api/v1/kernel/audit/bundle` — export the full audit chain for offline verification.
///
/// Fails with `400` when the local chain does not verify.
#[utoipa::path(get, operation_id = "kernel_export_audit_bundle", path = "/api/v1/kernel/audit/bundle", tag = "kernel",
    responses((status = 200, description = "Portable audit bundle", body = KernelAuditBundleResponse),
        (status = 400, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn export_audit_bundle(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<KernelAuditBundleResponse>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let bundle = state
        .run_blocking(tenant_id.as_deref(), |commerce| {
            Ok(commerce.kernel_audit()?.export_bundle()?)
        })
        .await?;
    Ok(Json(KernelAuditBundleResponse {
        contract_version: bundle.contract_version,
        algorithm: bundle.algorithm,
        entries: bundle
            .entries
            .into_iter()
            .map(|entry| KernelAuditBundleEntryResponse {
                sequence: entry.sequence,
                request_hash: entry.request_hash,
                previous_audit_hash: entry.previous_audit_hash,
                audit_hash: entry.audit_hash,
                receipt: entry.receipt,
            })
            .collect(),
        checkpoint: KernelAuditCheckpointResponse {
            contract_version: bundle.checkpoint.contract_version,
            algorithm: bundle.checkpoint.algorithm,
            entries: bundle.checkpoint.entries,
            head_hash: bundle.checkpoint.head_hash,
            generated_at: bundle.checkpoint.generated_at.to_rfc3339(),
            checkpoint_hash: bundle.checkpoint.checkpoint_hash,
        },
    }))
}

/// `GET /api/v1/kernel/budgets` — list operator-provisioned durable economic budgets.
#[utoipa::path(get, operation_id = "kernel_list_economic_budgets", path = "/api/v1/kernel/budgets", tag = "kernel",
    params(ListBudgetsQuery),
    responses((status = 200, description = "List of economic budgets", body = EconomicBudgetListResponse),
        (status = 400, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn list_economic_budgets(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListBudgetsQuery>,
) -> Result<Json<EconomicBudgetListResponse>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let filter = EconomicBudgetFilter {
        principal_id: query.principal_id,
        tenant_id: query.tenant_id,
        store_id: query.store_id,
        currency: query.currency,
        limit: query.limit,
    };
    let budgets = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.list_economic_budgets(&filter)?)
        })
        .await?;
    let total = budgets.len();
    Ok(Json(EconomicBudgetListResponse {
        budgets: budgets.into_iter().map(Into::into).collect(),
        total,
    }))
}

/// `GET /api/v1/kernel/budgets/{budget_id}` — read exact committed and available balance of one budget.
#[utoipa::path(get, operation_id = "kernel_get_economic_budget", path = "/api/v1/kernel/budgets/{budget_id}", tag = "kernel",
    params(("budget_id" = String, Path, description = "Economic budget identifier")),
    responses((status = 200, description = "Economic budget status", body = EconomicBudgetStatusResponse),
        (status = 404, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn get_economic_budget(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(budget_id): Path<String>,
) -> Result<Json<EconomicBudgetStatusResponse>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let lookup_id = budget_id.clone();
    let status = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.economic_budget_status(&lookup_id)?)
        })
        .await?
        .ok_or_else(|| HttpError::NotFound(format!("Economic budget '{budget_id}' not found")))?;
    Ok(Json(status.into()))
}

/// `GET /api/v1/kernel/budgets/{budget_id}/commitments` — list immutable debits recorded against a budget.
#[utoipa::path(get, operation_id = "kernel_list_economic_budget_commitments", path = "/api/v1/kernel/budgets/{budget_id}/commitments", tag = "kernel",
    params(("budget_id" = String, Path, description = "Economic budget identifier"), ListBudgetCommitmentsQuery),
    responses((status = 200, description = "Immutable budget commitments", body = EconomicBudgetCommitmentListResponse),
        (status = 404, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn list_economic_budget_commitments(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(budget_id): Path<String>,
    Query(query): Query<ListBudgetCommitmentsQuery>,
) -> Result<Json<EconomicBudgetCommitmentListResponse>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let lookup_id = budget_id.clone();
    let limit = query.limit;
    let commitments = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            if commerce.economic_budget_status(&lookup_id)?.is_none() {
                return Err(HttpError::NotFound(format!(
                    "Economic budget '{lookup_id}' not found"
                )));
            }
            Ok(commerce.list_economic_budget_commitments(&lookup_id, limit)?)
        })
        .await?;
    let total = commitments.len();
    Ok(Json(EconomicBudgetCommitmentListResponse {
        budget_id,
        commitments: commitments.into_iter().map(Into::into).collect(),
        total,
    }))
}

/// `POST /api/v1/kernel/budgets` — provision an immutable durable economic budget (Admin / `ManageFinance` only).
#[utoipa::path(post, operation_id = "kernel_provision_economic_budget", path = "/api/v1/kernel/budgets", tag = "kernel",
    request_body = ProvisionEconomicBudgetRequest,
    responses((status = 201, description = "Provisioned economic budget status", body = EconomicBudgetStatusResponse),
        (status = 400, body = ErrorBody), (status = 403, body = ErrorBody), (status = 409, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers, req))]
pub(crate) async fn provision_economic_budget(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ProvisionEconomicBudgetRequest>,
) -> Result<(StatusCode, Json<EconomicBudgetStatusResponse>), HttpError> {
    let valid_from = DateTime::parse_from_rfc3339(&req.valid_from)
        .map_err(|e| HttpError::BadRequest(format!("Invalid valid_from RFC3339 timestamp: {e}")))?
        .with_timezone(&Utc);
    let expires_at = DateTime::parse_from_rfc3339(&req.expires_at)
        .map_err(|e| HttpError::BadRequest(format!("Invalid expires_at RFC3339 timestamp: {e}")))?
        .with_timezone(&Utc);

    let currency: CurrencyCode = req.limit.currency.parse().map_err(|e| {
        HttpError::BadRequest(format!(
            "Invalid ISO 4217 currency code '{}': {e}",
            req.limit.currency
        ))
    })?;

    let budget = EconomicBudget {
        budget_id: req.budget_id,
        principal_id: req.principal_id,
        tenant_id: req.tenant_id,
        store_id: req.store_id,
        limit: MoneyWire { amount: req.limit.amount, currency },
        valid_from,
        expires_at,
    };

    let tenant_id = tenant_id_from_headers(&headers);
    let status = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.provision_economic_budget(&budget)?)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(status.into())))
}

/// `GET /api/v1/kernel/outbox/health` — inspect live delivery counts for the durable outbox.
#[utoipa::path(get, operation_id = "kernel_outbox_health", path = "/api/v1/kernel/outbox/health", tag = "kernel",
    responses((status = 200, description = "Durable kernel outbox delivery health", body = KernelOutboxHealthResponse),
        (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn outbox_health(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<KernelOutboxHealthResponse>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let health = state
        .run_blocking(tenant_id.as_deref(), |commerce| Ok(commerce.outbox().delivery_health()?))
        .await?;
    Ok(Json(health.into()))
}

/// `GET /api/v1/kernel/outbox/dead-letters` — list dead-lettered outbox events.
#[utoipa::path(get, operation_id = "kernel_list_outbox_dead_letters", path = "/api/v1/kernel/outbox/dead-letters", tag = "kernel",
    params(ListOutboxDeadLettersQuery),
    responses((status = 200, description = "Dead-lettered outbox events", body = OutboxDeadLetterListResponse),
        (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn list_outbox_dead_letters(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListOutboxDeadLettersQuery>,
) -> Result<Json<OutboxDeadLetterListResponse>, HttpError> {
    let tenant_id = tenant_id_from_headers(&headers);
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    let events = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.outbox().dead_letters(limit)?)
        })
        .await?;
    let total = events.len();
    Ok(Json(OutboxDeadLetterListResponse {
        dead_letters: events.into_iter().map(Into::into).collect(),
        total,
    }))
}

/// `POST /api/v1/kernel/outbox/dead-letters/{id}/redrive` — return a dead-lettered event to ready (Admin / `ManageFinance` only).
#[utoipa::path(post, operation_id = "kernel_redrive_outbox_dead_letter", path = "/api/v1/kernel/outbox/dead-letters/{id}/redrive", tag = "kernel",
    params(("id" = String, Path, description = "Dead-lettered outbox event UUID")),
    request_body = RedriveDeadLetterRequest,
    responses((status = 200, description = "Dead-letter redriven to ready queue", body = RedriveDeadLetterResponse),
        (status = 400, body = ErrorBody), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers, req))]
pub(crate) async fn redrive_outbox_dead_letter(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    req: Option<Json<RedriveDeadLetterRequest>>,
) -> Result<Json<RedriveDeadLetterResponse>, HttpError> {
    let event_id = Uuid::parse_str(id.trim())
        .map_err(|e| HttpError::BadRequest(format!("Invalid outbox event UUID '{id}': {e}")))?;
    let reset_attempts = req.and_then(|Json(body)| body.reset_attempts).unwrap_or(true);
    let tenant_id = tenant_id_from_headers(&headers);
    let redriven = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.outbox().redrive_dead_letter(event_id, reset_attempts)?)
        })
        .await?;
    if !redriven {
        return Err(HttpError::NotFound(format!(
            "Dead-lettered outbox event '{event_id}' not found"
        )));
    }
    Ok(Json(RedriveDeadLetterResponse { id: event_id.to_string(), redriven, reset_attempts }))
}

/// `POST /api/v1/kernel/approvals` — enqueue a durable approval request for a policy-gated command.
#[utoipa::path(post, operation_id = "kernel_create_approval_request", path = "/api/v1/kernel/approvals", tag = "kernel",
    request_body = CreateApprovalRequestDto,
    responses((status = 201, description = "Created pending approval request", body = ApprovalRequestResponse),
        (status = 400, body = ErrorBody), (status = 409, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers, req))]
pub(crate) async fn create_approval_request(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateApprovalRequestDto>,
) -> Result<(StatusCode, Json<ApprovalRequestResponse>), HttpError> {
    let amount = match req.amount {
        Some(money) => {
            let currency: CurrencyCode = money.currency.parse().map_err(|e| {
                HttpError::BadRequest(format!(
                    "Invalid ISO 4217 currency code '{}': {e}",
                    money.currency
                ))
            })?;
            Some(MoneyWire { amount: money.amount, currency })
        }
        None => None,
    };
    let expires_at = match req.expires_at {
        Some(raw) if !raw.trim().is_empty() => Some(
            DateTime::parse_from_rfc3339(raw.trim())
                .map_err(|e| {
                    HttpError::BadRequest(format!("Invalid expires_at RFC3339 timestamp: {e}"))
                })?
                .with_timezone(&Utc),
        ),
        _ => None,
    };
    let scope = req
        .scope
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map_or_else(|| req.command_type.clone(), ToOwned::to_owned);
    let input = CreateApprovalRequest {
        command_type: req.command_type,
        idempotency_key: req.idempotency_key,
        requested_by: req.requested_by,
        tenant_id: req.tenant_id,
        store_id: req.store_id,
        scope,
        reason: req.reason,
        amount,
        payload_summary: req.payload_summary,
        expires_at,
    };
    let tenant_id = tenant_id_from_headers(&headers);
    let created = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.approvals().create(&input)?)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(created.into())))
}

/// `GET /api/v1/kernel/approvals` — list persisted multi-agent approval requests.
#[utoipa::path(get, operation_id = "kernel_list_approval_requests", path = "/api/v1/kernel/approvals", tag = "kernel",
    params(ListApprovalsQuery),
    responses((status = 200, description = "List of approval requests", body = ApprovalRequestListResponse),
        (status = 400, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn list_approval_requests(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListApprovalsQuery>,
) -> Result<Json<ApprovalRequestListResponse>, HttpError> {
    let status = match query.status.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(raw) => Some(
            raw.parse::<ApprovalRequestStatus>()
                .map_err(|e| HttpError::BadRequest(format!("Invalid approval status: {e}")))?,
        ),
        None => None,
    };
    let filter = ApprovalFilter {
        status,
        requested_by: query.requested_by,
        tenant_id: query.tenant_id,
        store_id: query.store_id,
        command_type: query.command_type,
        limit: query.limit,
    };
    let tenant_id = tenant_id_from_headers(&headers);
    let approvals = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.approvals().list(&filter)?)
        })
        .await?;
    let total = approvals.len();
    Ok(Json(ApprovalRequestListResponse {
        approvals: approvals.into_iter().map(Into::into).collect(),
        total,
    }))
}

/// `GET /api/v1/kernel/approvals/{id}` — inspect a single persisted approval request.
#[utoipa::path(get, operation_id = "kernel_get_approval_request", path = "/api/v1/kernel/approvals/{id}", tag = "kernel",
    params(("id" = String, Path, description = "Approval request UUID")),
    responses((status = 200, description = "Approval request details", body = ApprovalRequestResponse),
        (status = 400, body = ErrorBody), (status = 404, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers))]
pub(crate) async fn get_approval_request(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<ApprovalRequestResponse>, HttpError> {
    let approval_id = Uuid::parse_str(id.trim())
        .map_err(|e| HttpError::BadRequest(format!("Invalid approval UUID '{id}': {e}")))?;
    let tenant_id = tenant_id_from_headers(&headers);
    let record = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.approvals().get(approval_id)?)
        })
        .await?
        .ok_or_else(|| {
            HttpError::NotFound(format!("Approval request '{approval_id}' not found"))
        })?;
    Ok(Json(record.into()))
}

/// `POST /api/v1/kernel/approvals/{id}/approve` — approve a pending request and mint `ApprovalEvidence` (Admin / `ManageFinance` only).
#[utoipa::path(post, operation_id = "kernel_approve_approval_request", path = "/api/v1/kernel/approvals/{id}/approve", tag = "kernel",
    params(("id" = String, Path, description = "Approval request UUID")),
    request_body = ApprovalDecisionRequestDto,
    responses((status = 200, description = "Approval granted with minted ApprovalEvidence", body = ApprovalDecisionResponse),
        (status = 400, body = ErrorBody), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers, req))]
pub(crate) async fn approve_approval_request(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<ApprovalDecisionRequestDto>,
) -> Result<Json<ApprovalDecisionResponse>, HttpError> {
    let approval_id = Uuid::parse_str(id.trim())
        .map_err(|e| HttpError::BadRequest(format!("Invalid approval UUID '{id}': {e}")))?;
    let decision = ApprovalDecisionInput { decided_by: req.decided_by, note: req.note };
    let tenant_id = tenant_id_from_headers(&headers);
    let approved = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.approvals().approve(approval_id, &decision)?)
        })
        .await?;
    let evidence = approved.to_evidence(Utc::now()).ok().map(Into::into);
    Ok(Json(ApprovalDecisionResponse { approval: approved.into(), approval_evidence: evidence }))
}

/// `POST /api/v1/kernel/approvals/{id}/deny` — deny a pending approval request (Admin / `ManageFinance` only).
#[utoipa::path(post, operation_id = "kernel_deny_approval_request", path = "/api/v1/kernel/approvals/{id}/deny", tag = "kernel",
    params(("id" = String, Path, description = "Approval request UUID")),
    request_body = ApprovalDecisionRequestDto,
    responses((status = 200, description = "Approval denied", body = ApprovalDecisionResponse),
        (status = 400, body = ErrorBody), (status = 403, body = ErrorBody), (status = 404, body = ErrorBody), (status = 409, body = ErrorBody), (status = 500, body = ErrorBody)))]
#[tracing::instrument(skip(state, headers, req))]
pub(crate) async fn deny_approval_request(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<ApprovalDecisionRequestDto>,
) -> Result<Json<ApprovalDecisionResponse>, HttpError> {
    let approval_id = Uuid::parse_str(id.trim())
        .map_err(|e| HttpError::BadRequest(format!("Invalid approval UUID '{id}': {e}")))?;
    let decision = ApprovalDecisionInput { decided_by: req.decided_by, note: req.note };
    let tenant_id = tenant_id_from_headers(&headers);
    let denied = state
        .run_blocking(tenant_id.as_deref(), move |commerce| {
            Ok(commerce.approvals().deny(approval_id, &decision)?)
        })
        .await?;
    Ok(Json(ApprovalDecisionResponse { approval: denied.into(), approval_evidence: None }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use serde_json::json;
    use stateset_authz::{AuthzEngineBuilder, Role};
    use stateset_embedded::Commerce;
    use tower::ServiceExt;

    use crate::ServerBuilder;

    fn test_router() -> Router {
        let commerce = Commerce::new(":memory:").expect("in-memory commerce");
        let authz = AuthzEngineBuilder::new()
            .add_role(Role::admin())
            .add_role(Role::operator())
            .add_role(Role::viewer())
            .assign_role("op-admin", "admin")
            .assign_role("op-operator", "operator")
            .assign_role("op-viewer", "viewer")
            .build();
        ServerBuilder::new(commerce)
            .without_auth()
            .without_background_sweeps()
            .with_ignore_tenant_header()
            .add_bearer_auth_for_actor("admin-key", "op-admin")
            .add_bearer_auth_for_actor("operator-key", "op-operator")
            .add_bearer_auth_for_actor("viewer-key", "op-viewer")
            .with_authz_engine(authz)
            .build()
    }

    async fn json_response(
        router: &Router,
        mut req: Request<Body>,
    ) -> (StatusCode, serde_json::Value) {
        req.headers_mut()
            .entry("x-tenant-id")
            .or_insert_with(|| axum::http::HeaderValue::from_static("default"));
        let resp = router.clone().oneshot(req).await.expect("oneshot");
        let status = resp.status();
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024).await.expect("body");
        let body = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
        (status, body)
    }

    #[tokio::test]
    async fn kernel_audit_bundle_and_budget_control_plane_round_trip() {
        let router = test_router();

        // 1. Export portable audit bundle (empty store still exports a valid verifiable bundle)
        let (status, bundle_json) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/audit/bundle")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "bundle: {bundle_json}");
        assert_eq!(bundle_json["contract_version"], "1.0");
        assert_eq!(bundle_json["algorithm"], "sha256-jcs-v1");
        assert_eq!(bundle_json["checkpoint"]["entries"], 0);

        let parsed = serde_json::from_value(bundle_json).expect("valid KernelAuditBundle shape");
        let verified =
            stateset_embedded::KernelAudit::verify_bundle(&parsed).expect("offline verify");
        assert!(verified.valid);

        // 2. Standard operator role (Delete level) is denied provisioning a monetary budget (ManageFinance requires Admin)
        let payload = json!({
            "budget_id": "budget:ops-agent:2026",
            "principal_id": "agent:ops-buyer",
            "limit": { "amount": "500.00", "currency": "USD" },
            "valid_from": "2026-01-01T00:00:00Z",
            "expires_at": "2027-01-01T00:00:00Z"
        });
        let (denied_status, _) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/budgets")
                .header("authorization", "Bearer operator-key")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(denied_status, StatusCode::FORBIDDEN);

        // 3. Admin provisions durable budget -> 201 Created
        let (created_status, created) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/budgets")
                .header("authorization", "Bearer admin-key")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(created_status, StatusCode::CREATED, "created: {created}");
        assert_eq!(created["budget"]["budget_id"], "budget:ops-agent:2026");
        assert_eq!(created["available"]["amount"], "500.00");
        assert_eq!(created["committed"]["amount"], "0");

        // 4. List budgets, get single budget, list commitments, and 404 on unknown budget
        let (list_status, list_body) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/budgets?principal_id=agent:ops-buyer")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(list_status, StatusCode::OK);
        assert_eq!(list_body["total"], 1);

        let (get_status, get_body) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/budgets/budget:ops-agent:2026")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(get_status, StatusCode::OK);
        assert_eq!(get_body["available"]["amount"], "500.00");

        let (commit_status, commit_body) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/budgets/budget:ops-agent:2026/commitments")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(commit_status, StatusCode::OK);
        assert_eq!(commit_body["total"], 0);

        let (missing_status, _) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/budgets/budget:does-not-exist")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(missing_status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn kernel_state_proof_http_export_and_ed25519_signing() {
        let router = test_router();

        // 1. Unsigned GET /api/v1/kernel/state-proof -> 200 OK
        let (status, proof_json) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/state-proof")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "proof: {proof_json}");
        assert_eq!(proof_json["schema_version"], "stateset.state_proof.v1");
        assert_eq!(proof_json["hash_algorithm"], "sha384-jcs-v1");
        assert_eq!(proof_json["merkle_root_sha384"].as_str().map(str::len), Some(96));

        // 2. Signed request with no seed fails closed (400 Bad Request)
        let state = AppState::new(stateset_embedded::Commerce::in_memory().expect("in-memory"));
        let err = export_state_proof_with_signing(&state, None, Some("true"), None, None)
            .await
            .expect_err("must fail closed without signing seed");
        assert!(matches!(err, HttpError::BadRequest(_)));

        // 3. Signed request with valid 32-byte hex seed returns { public_key_hex, signed_state_proof }
        let signed_payload = export_state_proof_with_signing(
            &state,
            None,
            Some("ed25519"),
            Some("42".repeat(32)),
            Some("operator:http-node".into()),
        )
        .await
        .expect("signed proof");
        assert_eq!(
            signed_payload["public_key_hex"],
            "2152f8d19b791d24453242e15f2eab6cb7cffa7b6a5ed30097960e069881db12"
        );
        assert_eq!(signed_payload["signed_state_proof"]["signature_algorithm"], "ed25519");
        assert_eq!(signed_payload["signed_state_proof"]["signer_id"], "operator:http-node");

        // 3b. Pure CNSA 2.0 Level 5 ML-DSA-87 signed proof export & offline verification
        let pqc_payload = export_state_proof_with_signing(
            &state,
            None,
            Some("mldsa87"),
            Some("55".repeat(32)),
            Some("operator:cnsa2-node".into()),
        )
        .await
        .expect("mldsa87 signed proof");
        assert_eq!(pqc_payload["signed_state_proof"]["signature_algorithm"], "mldsa87");
        let pqc_signed =
            serde_json::from_value(pqc_payload["signed_state_proof"].clone()).expect("parse pqc");
        let pqc_pk_hex = pqc_payload["public_key_hex"].as_str().expect("pqc pubkey hex");
        let pqc_check = stateset_embedded::KernelAudit::verify_signed_state_proof_mldsa87_hex(
            &pqc_signed,
            pqc_pk_hex,
        )
        .expect("verify mldsa87");
        assert!(pqc_check.valid, "mldsa87 errors: {:?}", pqc_check.errors);

        // 4. POST /api/v1/kernel/state-proof/verify-quorum verifies valid 1-of-1 quorum (200)
        //    and returns 422 when required_threshold exceeds valid signers.
        let sig_entry = &signed_payload["signed_state_proof"];
        let quorum_req = json!({
            "quorum_state_proof": {
                "proof": sig_entry["proof"],
                "threshold": 1,
                "signatures": [{
                    "signer_id": sig_entry["signer_id"],
                    "signature_algorithm": sig_entry["signature_algorithm"],
                    "signature_hex": sig_entry["signature_hex"],
                    "signed_at": sig_entry["signed_at"]
                }]
            },
            "trusted_keys": {
                "operator:http-node": signed_payload["public_key_hex"]
            },
            "required_threshold": 1
        });
        let (q_status, q_body) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/state-proof/verify-quorum")
                .header("authorization", "Bearer viewer-key")
                .header("content-type", "application/json")
                .body(Body::from(quorum_req.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(q_status, StatusCode::OK, "quorum verify: {q_body}");
        assert_eq!(q_body["valid"], true);

        let mut short_req = quorum_req;
        short_req["required_threshold"] = json!(2);
        let (short_status, short_body) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/state-proof/verify-quorum")
                .header("authorization", "Bearer viewer-key")
                .header("content-type", "application/json")
                .body(Body::from(short_req.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(short_status, StatusCode::UNPROCESSABLE_ENTITY, "short: {short_body}");
        assert_eq!(short_body["valid"], false);

        // 5. CNSA 2.0 strict mode rejects classical ed25519 and legacy truncated mldsa87 signing
        let strict_ed_err = export_state_proof_with_signing_opts(
            &state,
            None,
            Some("ed25519"),
            Some("42".repeat(32)),
            None,
            Some("operator:strict".into()),
            true,
        )
        .await
        .expect_err("strict mode must reject ed25519");
        assert!(matches!(strict_ed_err, HttpError::BadRequest(_)));

        let strict_legacy_pqc_err = export_state_proof_with_signing_opts(
            &state,
            None,
            Some("mldsa87"),
            None,
            Some("55".repeat(32)),
            Some("operator:strict".into()),
            true,
        )
        .await
        .expect_err("strict mode must reject legacy truncated mldsa87");
        assert!(matches!(strict_legacy_pqc_err, HttpError::BadRequest(_)));

        // 6. Full 48-byte SHA-384 ML-DSA-87 + Hybrid export pass CNSA 2.0 strict mode
        let full_pqc_payload = export_state_proof_with_signing_opts(
            &state,
            None,
            Some("mldsa87-sha384"),
            None,
            Some("55".repeat(32)),
            Some("operator:cnsa2-l5".into()),
            true,
        )
        .await
        .expect("mldsa87-sha384 export");
        assert_eq!(full_pqc_payload["signed_state_proof"]["signature_algorithm"], "mldsa87-sha384");

        let full_hybrid_payload = export_state_proof_with_signing_opts(
            &state,
            None,
            Some("ed25519+mldsa87-sha384"),
            Some("42".repeat(32)),
            Some("55".repeat(32)),
            Some("operator:hybrid-l5".into()),
            true,
        )
        .await
        .expect("hybrid-sha384 export");
        assert_eq!(
            full_hybrid_payload["signed_state_proof"]["signature_algorithm"],
            "ed25519+mldsa87-sha384"
        );

        // 7. POST /api/v1/kernel/state-proof/verify-quorum with pure ML-DSA-87 under cnsa2_strict -> 200 OK
        let pq_sig = &full_pqc_payload["signed_state_proof"];
        let pq_quorum_req = json!({
            "quorum_state_proof": {
                "proof": pq_sig["proof"],
                "threshold": 1,
                "signatures": [{
                    "signer_id": pq_sig["signer_id"],
                    "signature_algorithm": pq_sig["signature_algorithm"],
                    "signature_hex": pq_sig["signature_hex"],
                    "signed_at": pq_sig["signed_at"]
                }]
            },
            "trusted_pqc_keys": {
                "operator:cnsa2-l5": {
                    "algorithm": "mldsa87",
                    "public_key_hex": full_pqc_payload["public_key_hex"]
                }
            },
            "security_policy": "cnsa2_strict",
            "required_threshold": 1
        });
        let (pq_q_status, pq_q_body) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/state-proof/verify-quorum")
                .header("authorization", "Bearer viewer-key")
                .header("content-type", "application/json")
                .body(Body::from(pq_quorum_req.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(pq_q_status, StatusCode::OK, "pq quorum verify: {pq_q_body}");
        assert_eq!(pq_q_body["valid"], true);

        // Classical Ed25519 quorum is rejected with 422 when security_policy = cnsa2_strict
        let mut strict_classical_req = json!({
            "quorum_state_proof": {
                "proof": sig_entry["proof"],
                "threshold": 1,
                "signatures": [{
                    "signer_id": sig_entry["signer_id"],
                    "signature_algorithm": sig_entry["signature_algorithm"],
                    "signature_hex": sig_entry["signature_hex"],
                    "signed_at": sig_entry["signed_at"]
                }]
            },
            "trusted_keys": {
                "operator:http-node": signed_payload["public_key_hex"]
            },
            "security_policy": "cnsa2_strict",
            "required_threshold": 1
        });
        let (strict_c_status, strict_c_body) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/state-proof/verify-quorum")
                .header("authorization", "Bearer viewer-key")
                .header("content-type", "application/json")
                .body(Body::from(strict_classical_req.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(
            strict_c_status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "cnsa2_strict must reject classical quorum: {strict_c_body}"
        );
        assert_eq!(strict_c_body["valid"], false);
        let _ = &mut strict_classical_req;

        // 8. Signed CNSA 2.0 audit checkpoints over HTTP (mldsa87-sha384, hybrid-sha384, strict rejection of ed25519)
        let cp_ed_rejected = export_audit_checkpoint_with_signing_opts(
            &state,
            None,
            Some("ed25519"),
            Some("42".repeat(32)),
            None,
            Some("operator:cp-strict".into()),
            Some("ed-k1".into()),
            true,
        )
        .await
        .expect_err("strict mode must reject classical ed25519 checkpoint signing");
        assert!(matches!(cp_ed_rejected, HttpError::BadRequest(_)));

        let cp_pqc = export_audit_checkpoint_with_signing_opts(
            &state,
            None,
            Some("mldsa87-sha384"),
            None,
            Some("55".repeat(32)),
            Some("operator:cp-cnsa2".into()),
            Some("pq-k1".into()),
            true,
        )
        .await
        .expect("mldsa87-sha384 checkpoint");
        assert_eq!(cp_pqc["signed_checkpoint"]["algorithm"], "mldsa87-sha384");
        let now = Utc::now();
        let registry_json = json!({
            "version": "2.0",
            "keys": {
                "pq-k1": {
                    "signer_id": "operator:cp-cnsa2",
                    "algorithm": "mldsa87",
                    "mldsa87_public_key_hex": cp_pqc["public_key_hex"],
                    "valid_from": (now - chrono::Duration::hours(1)).to_rfc3339(),
                    "valid_until": (now + chrono::Duration::hours(1)).to_rfc3339(),
                    "revoked": false
                }
            }
        });
        let cp_ok = stateset_embedded::KernelAudit::verify_signed_checkpoint_pqc_json(
            &cp_pqc["signed_checkpoint"].to_string(),
            &registry_json.to_string(),
            "operator:cp-cnsa2",
            stateset_embedded::StateProofSecurityPolicy::Cnsa2Strict,
            Some(now),
        )
        .expect("verify pq checkpoint json");
        assert!(cp_ok);

        let cp_hybrid = export_audit_checkpoint_with_signing_opts(
            &state,
            None,
            Some("ed25519+mldsa87-sha384"),
            Some("42".repeat(32)),
            Some("55".repeat(32)),
            Some("operator:cp-hybrid".into()),
            Some("hyb-k1".into()),
            true,
        )
        .await
        .expect("hybrid-sha384 checkpoint");
        assert_eq!(cp_hybrid["signed_checkpoint"]["algorithm"], "ed25519+mldsa87-sha384");
    }

    #[tokio::test]
    async fn kernel_verify_pq_finality_endpoint_verifies_golden_vector_and_rejects_tamper() {
        let router = test_router();
        let vector_raw =
            include_str!("../../../../bindings/test-vectors/pq-finality-dual-family-v1.json");
        let vector: serde_json::Value = serde_json::from_str(vector_raw).expect("parse vector");

        // 1. Golden dual-family vector verifies -> 200 OK
        let (status, body) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/pq-finality/verify")
                .header("authorization", "Bearer viewer-key")
                .header("content-type", "application/json")
                .body(Body::from(vector.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "golden pq finality: {body}");
        assert_eq!(body["finalized"], true);
        assert_eq!(body["checkpoint_sha384"], vector["expected_checkpoint_sha384"]);
        assert_eq!(body["verified_families"], json!(["hash-based", "module-lattice"]));
        assert_eq!(
            body["verified_witnesses"],
            json!(["witness:hash-slh-dsa", "witness:lattice-primary"])
        );

        // 2. Dropping the hash-based attestation fails dual-family quorum -> 422
        let mut lattice_only = vector.clone();
        lattice_only["checkpoint"]["attestations"] =
            json!([vector["checkpoint"]["attestations"][0].clone()]);
        let (l_status, l_body) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/pq-finality/verify")
                .header("authorization", "Bearer viewer-key")
                .header("content-type", "application/json")
                .body(Body::from(lattice_only.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(l_status, StatusCode::UNPROCESSABLE_ENTITY, "lattice only: {l_body}");
        assert_eq!(l_body["finalized"], false);
        assert_eq!(l_body["verified_families"], json!(["module-lattice"]));

        // 3. Tampering end_sequence invalidates attestations and expected digest -> 422
        let mut tampered = vector.clone();
        tampered["checkpoint"]["end_sequence"] = json!(101);
        let (t_status, t_body) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/pq-finality/verify")
                .header("authorization", "Bearer viewer-key")
                .header("content-type", "application/json")
                .body(Body::from(tampered.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(t_status, StatusCode::UNPROCESSABLE_ENTITY, "tampered: {t_body}");
        assert_eq!(t_body["finalized"], false);
        assert_eq!(t_body["verified_witnesses"], json!([]));

        // 4. CNSA 2.0 strict mode rejects require_dual_family: false fail-closed -> 422
        let mut non_dual_req: VerifyPqFinalityRequest =
            serde_json::from_value(vector).expect("deserialize req");
        non_dual_req.policy["require_dual_family"] = json!(false);
        let (s_status, Json(s_body)) =
            verify_pq_finality_with_opts(non_dual_req, true).expect("strict check");
        assert_eq!(s_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(!s_body.finalized);
        assert!(s_body.errors.iter().any(|e| e.contains("require_dual_family")));
    }

    #[tokio::test]
    async fn kernel_pq_finality_checkpoints_anchor_list_replay_and_reject_equivocation() {
        let router = test_router();
        let vector_raw =
            include_str!("../../../../bindings/test-vectors/pq-finality-dual-family-v1.json");
        let vector: serde_json::Value = serde_json::from_str(vector_raw).expect("parse vector");

        // 1. Fresh store lists empty anchored history
        let (list0_status, list0) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/pq-finality/checkpoints")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(list0_status, StatusCode::OK, "empty list: {list0}");
        assert_eq!(list0["total"], 0);
        assert_eq!(list0["finalized_sequence"], 0);

        // 2. Viewer key cannot anchor (ActionClass::Create -> 403 Forbidden)
        let (forbid_status, _) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/pq-finality/checkpoints")
                .header("authorization", "Bearer viewer-key")
                .header("content-type", "application/json")
                .body(Body::from(vector.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(forbid_status, StatusCode::FORBIDDEN);

        // 3. Operator anchors golden dual-family vector -> 201 Created
        let (create_status, created) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/pq-finality/checkpoints")
                .header("authorization", "Bearer operator-key")
                .header("content-type", "application/json")
                .body(Body::from(vector.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(create_status, StatusCode::CREATED, "anchor epoch 1: {created}");
        assert_eq!(created["anchored"], true);
        assert_eq!(created["idempotent_replay"], false);
        assert_eq!(created["record"]["epoch"], 1);
        assert_eq!(created["record"]["checkpoint_sha384"], vector["expected_checkpoint_sha384"]);

        // 4. Re-anchoring the identical checkpoint is an idempotent 200 OK replay
        let (replay_status, replayed) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/pq-finality/checkpoints")
                .header("authorization", "Bearer operator-key")
                .header("content-type", "application/json")
                .body(Body::from(vector.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(replay_status, StatusCode::OK, "idempotent replay: {replayed}");
        assert_eq!(replayed["idempotent_replay"], true);

        // 5. GET lists the anchored checkpoint with finalized_epoch=1 and finalized_sequence=100
        let (list1_status, list1) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/pq-finality/checkpoints")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(list1_status, StatusCode::OK, "anchored list: {list1}");
        assert_eq!(list1["total"], 1);
        assert_eq!(list1["finalized_epoch"], 1);
        assert_eq!(list1["finalized_sequence"], 100);
        assert_eq!(list1["latest_checkpoint_sha384"], vector["expected_checkpoint_sha384"]);

        // 6. Equivocating epoch 1 with a valid freshly-signed conflicting merkle root -> 409 Conflict
        let lattice = stateset_crypto::pqc::generate_agile_signing_keypair(
            stateset_crypto::pqc::SignatureAlgorithm::MlDsa87,
        )
        .unwrap();
        let mut lms = stateset_crypto::lms::generate_lms_keypair(
            stateset_crypto::lms::LmsAlgorithm::LmsSha256M32H5,
        );
        let mut witnesses = std::collections::BTreeMap::new();
        witnesses.insert(
            "w:lat".to_owned(),
            stateset_crypto::pq_finality::PqWitnessPublicKey::MlDsa87 {
                public_key: lattice.public.pq_public_key.clone(),
            },
        );
        witnesses.insert(
            "w:lms".to_owned(),
            stateset_crypto::pq_finality::PqWitnessPublicKey::LmsSha256(lms.public.clone()),
        );
        let fresh_policy = stateset_crypto::pq_finality::PqFinalityPolicy {
            quorum_threshold: 2,
            require_dual_family: true,
            witnesses,
        };
        let mut equiv_cp = stateset_crypto::pq_finality::PqFinalityCheckpoint {
            tenant_id: vector["checkpoint"]["tenant_id"].as_str().unwrap().to_owned(),
            store_id: vector["checkpoint"]["store_id"].as_str().unwrap().to_owned(),
            epoch: 1,
            start_sequence: 1,
            end_sequence: 100,
            merkle_root_sha384: vec![0xee_u8; 48],
            previous_checkpoint_sha384: None,
            attestations: vec![],
        };
        equiv_cp.attestations = vec![
            stateset_crypto::pq_finality::attest_pq_finality_agile(
                &equiv_cp,
                "w:lat",
                &lattice.private,
            )
            .unwrap(),
            stateset_crypto::pq_finality::attest_pq_finality_lms(
                &equiv_cp,
                "w:lms",
                &mut lms.private,
            )
            .unwrap(),
        ];
        let equiv_body = json!({
            "checkpoint": equiv_cp,
            "policy": fresh_policy,
        });
        let (conflict_status, conflict_body) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/pq-finality/checkpoints")
                .header("authorization", "Bearer operator-key")
                .header("content-type", "application/json")
                .body(Body::from(equiv_body.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(conflict_status, StatusCode::CONFLICT, "equivocation: {conflict_body}");

        // 7. Properly hash-chained epoch 2 advances finalized_epoch=2, finalized_sequence=200
        let prev_bytes =
            hex::decode(vector["expected_checkpoint_sha384"].as_str().unwrap()).unwrap();
        let mut epoch2_cp = stateset_crypto::pq_finality::PqFinalityCheckpoint {
            tenant_id: vector["checkpoint"]["tenant_id"].as_str().unwrap().to_owned(),
            store_id: vector["checkpoint"]["store_id"].as_str().unwrap().to_owned(),
            epoch: 2,
            start_sequence: 101,
            end_sequence: 200,
            merkle_root_sha384: vec![0x22_u8; 48],
            previous_checkpoint_sha384: Some(prev_bytes),
            attestations: vec![],
        };
        epoch2_cp.attestations = vec![
            stateset_crypto::pq_finality::attest_pq_finality_agile(
                &epoch2_cp,
                "w:lat",
                &lattice.private,
            )
            .unwrap(),
            stateset_crypto::pq_finality::attest_pq_finality_lms(
                &epoch2_cp,
                "w:lms",
                &mut lms.private,
            )
            .unwrap(),
        ];
        let epoch2_body = json!({
            "checkpoint": epoch2_cp,
            "policy": fresh_policy,
        });
        let (e2_status, e2) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/pq-finality/checkpoints")
                .header("authorization", "Bearer operator-key")
                .header("content-type", "application/json")
                .body(Body::from(epoch2_body.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(e2_status, StatusCode::CREATED, "epoch 2 anchor: {e2}");
        assert_eq!(e2["record"]["epoch"], 2);
        assert_eq!(e2["record"]["end_sequence"], 200);
    }

    #[test]
    fn operator_pq_finality_policy_overrides_caller_policy_and_fails_closed() {
        let vector_raw =
            include_str!("../../../../bindings/test-vectors/pq-finality-dual-family-v1.json");
        let vector: serde_json::Value = serde_json::from_str(vector_raw).expect("parse vector");
        let valid_operator_policy = vector["policy"].to_string();

        let caller_policy = json!({ "quorum_threshold": 1, "witnesses": {} });
        let passthrough = resolve_anchor_pq_finality_policy(caller_policy.clone(), None)
            .expect("unset operator policy falls back to request in non-strict mode");
        assert_eq!(passthrough, caller_policy);

        let overridden =
            resolve_anchor_pq_finality_policy(caller_policy.clone(), Some(&valid_operator_policy))
                .expect("valid operator policy parses");
        assert_eq!(overridden["quorum_threshold"], 2);
        assert_eq!(overridden["require_dual_family"], true);

        let invalid = resolve_anchor_pq_finality_policy(caller_policy.clone(), Some("{not valid"))
            .expect_err("malformed operator policy must fail closed");
        assert!(matches!(invalid, HttpError::InternalError(_)));

        // CNSA 2.0 strict mode requires operator policy (no caller fallback) and dual-family quorum
        let missing_strict =
            resolve_anchor_pq_finality_policy_with_mode(caller_policy.clone(), None, true)
                .expect_err("strict mode must reject missing operator policy");
        assert!(matches!(missing_strict, HttpError::InternalError(_)));

        let strict_ok = resolve_anchor_pq_finality_policy_with_mode(
            caller_policy,
            Some(&valid_operator_policy),
            true,
        )
        .expect("dual-family operator policy passes strict mode");
        assert_eq!(strict_ok["quorum_threshold"], 2);

        // CNSA 2.0 strict mode forbids caller downgrade on quorum state-proof verification
        assert!(resolve_quorum_security_policy(Some("legacy_compatible"), true).is_err());
        assert_eq!(
            resolve_quorum_security_policy(None, true).expect("default strict"),
            stateset_embedded::StateProofSecurityPolicy::Cnsa2Strict
        );
        assert!(parse_cnsa2_strict_from_values(None, None, Some("true")));
    }

    #[tokio::test]
    async fn kernel_outbox_and_approval_queue_http_round_trip() {
        let commerce = Commerce::new(":memory:").expect("in-memory commerce");
        // Seed one dead-lettered outbox event so we can test health, dead-letters & redrive
        commerce
            .customers()
            .create(stateset_core::CreateCustomer {
                email: "http-outbox-test@example.com".into(),
                first_name: "Outbox".into(),
                last_name: "Tester".into(),
                ..Default::default()
            })
            .expect("seed customer");
        let outcome = commerce
            .outbox()
            .deliver_batch_with_backoff("http-test-worker", 10, 30, 0, 60, 1, |_| {
                Err("simulated downstream 503".into())
            })
            .expect("dead-letter batch");
        assert_eq!(outcome.dead_lettered, 1);

        let authz = AuthzEngineBuilder::new()
            .add_role(Role::admin())
            .add_role(Role::operator())
            .add_role(Role::viewer())
            .assign_role("op-admin", "admin")
            .assign_role("op-operator", "operator")
            .assign_role("op-viewer", "viewer")
            .build();
        let router = ServerBuilder::new(commerce)
            .without_auth()
            .without_background_sweeps()
            .with_ignore_tenant_header()
            .with_metrics_bearer_auth("metrics-key")
            .add_bearer_auth_for_actor("admin-key", "op-admin")
            .add_bearer_auth_for_actor("operator-key", "op-operator")
            .add_bearer_auth_for_actor("viewer-key", "op-viewer")
            .with_authz_engine(authz)
            .build();

        // 1. Outbox health & dead-letters inspection
        let (health_status, health_body) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/outbox/health")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(health_status, StatusCode::OK, "outbox health: {health_body}");
        assert_eq!(health_body["dead_lettered"], 1);

        let (dl_status, dl_body) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/outbox/dead-letters?limit=10")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(dl_status, StatusCode::OK);
        assert_eq!(dl_body["total"], 1);
        let dead_id = dl_body["dead_letters"][0]["id"].as_str().expect("dead id");

        // Operator cannot redrive (ManageFinance -> Admin only)
        let (op_redrive_status, _) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/kernel/outbox/dead-letters/{dead_id}/redrive"))
                .header("authorization", "Bearer operator-key")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "reset_attempts": true }).to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(op_redrive_status, StatusCode::FORBIDDEN);

        // Admin redrives cleanly
        let (admin_redrive_status, redrive_body) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/kernel/outbox/dead-letters/{dead_id}/redrive"))
                .header("authorization", "Bearer admin-key")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "reset_attempts": true }).to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(admin_redrive_status, StatusCode::OK, "redrive: {redrive_body}");
        assert_eq!(redrive_body["redriven"], true);

        // /metrics exposes durable outbox Prometheus lag gauges
        let metrics_resp = router
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri("/metrics")
                    .header("authorization", "Bearer metrics-key")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .expect("metrics");
        assert_eq!(metrics_resp.status(), StatusCode::OK);
        let metrics_text = String::from_utf8(
            axum::body::to_bytes(metrics_resp.into_body(), 1024 * 1024).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(metrics_text.contains("stateset_kernel_outbox_ready "));
        assert!(metrics_text.contains("stateset_kernel_outbox_dead_lettered 0"));

        // 2. Persistent approval queue lifecycle
        let create_body = json!({
            "command_type": "payments.create_refund",
            "idempotency_key": "http-approval-1",
            "requested_by": "agent:cx-bot",
            "tenant_id": "tenant:acme",
            "store_id": "store:prod",
            "reason": "High-value refund over $100",
            "amount": { "amount": "249.50", "currency": "USD" },
            "payload_summary": { "order_id": "ord-999" }
        });
        let (c_status, created) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri("/api/v1/kernel/approvals")
                .header("authorization", "Bearer operator-key")
                .header("content-type", "application/json")
                .body(Body::from(create_body.to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(c_status, StatusCode::CREATED, "create approval: {created}");
        let approval_id = created["id"].as_str().expect("approval id");
        assert_eq!(created["status"], "pending");

        // Self-approval fails closed with 403 Forbidden
        let (self_status, _) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/kernel/approvals/{approval_id}/approve"))
                .header("authorization", "Bearer admin-key")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "decided_by": "agent:cx-bot" }).to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(self_status, StatusCode::FORBIDDEN);

        // Non-admin operator cannot approve (ManageFinance)
        let (op_approve_status, _) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/kernel/approvals/{approval_id}/approve"))
                .header("authorization", "Bearer operator-key")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "decided_by": "op-operator" }).to_string()))
                .unwrap(),
        )
        .await;
        assert_eq!(op_approve_status, StatusCode::FORBIDDEN);

        // Admin approves -> returns minted ApprovalEvidence
        let (approve_status, approved) = json_response(
            &router,
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/kernel/approvals/{approval_id}/approve"))
                .header("authorization", "Bearer admin-key")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({ "decided_by": "op-admin", "note": "Verified invoice" }).to_string(),
                ))
                .unwrap(),
        )
        .await;
        assert_eq!(approve_status, StatusCode::OK, "approve: {approved}");
        assert_eq!(approved["approval"]["status"], "approved");
        assert_eq!(approved["approval_evidence"]["approval_id"], approval_id);
        assert_eq!(approved["approval_evidence"]["approved_by"], "op-admin");

        // List & get return the approved record
        let (list_status, list_body) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri("/api/v1/kernel/approvals?status=approved")
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(list_status, StatusCode::OK);
        assert_eq!(list_body["total"], 1);

        let (get_status, get_body) = json_response(
            &router,
            Request::builder()
                .method("GET")
                .uri(format!("/api/v1/kernel/approvals/{approval_id}"))
                .header("authorization", "Bearer viewer-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(get_status, StatusCode::OK);
        assert_eq!(get_body["decided_by"], "op-admin");
    }
}
