//! Backend-neutral persistent approval queue for governed kernel commands.

use chrono::{DateTime, Utc};
use stateset_core::{
    ApprovalDecisionInput, ApprovalFilter, ApprovalRequest, ApprovalRequestStatus, CommerceError,
    CreateApprovalRequest, Result,
};
use uuid::Uuid;

/// Backend-neutral repository for durable multi-agent approval workflows.
///
/// Implemented identically on SQLite (`SqliteKernelApprovalRepository`) and
/// PostgreSQL (`PgKernelApprovalRepository`). Every mutation emits a durable
/// `kernel.approval.*` outbox fact in the same database transaction.
pub trait KernelApprovalRepository: Send + Sync {
    /// Persist a new pending approval request (idempotent by `idempotency_key`
    /// only when rejected as a duplicate conflict).
    fn create(&self, input: &CreateApprovalRequest) -> Result<ApprovalRequest>;

    /// Fetch one approval request by identifier.
    fn get(&self, id: Uuid) -> Result<Option<ApprovalRequest>>;

    /// Fetch one approval request by its command idempotency key.
    fn get_by_idempotency_key(&self, idempotency_key: &str) -> Result<Option<ApprovalRequest>>;

    /// List approval requests matching optional status, actor, scope, and command filters.
    fn list(&self, filter: &ApprovalFilter) -> Result<Vec<ApprovalRequest>>;

    /// Approve a pending, unexpired request on behalf of an operator other than the requester.
    fn approve(&self, id: Uuid, decision: &ApprovalDecisionInput) -> Result<ApprovalRequest>;

    /// Deny a pending, unexpired request on behalf of an operator other than the requester.
    fn deny(&self, id: Uuid, decision: &ApprovalDecisionInput) -> Result<ApprovalRequest>;

    /// Mark all pending requests whose `expires_at <= now` as `expired`, returning the count updated.
    fn expire_stale(&self, now: DateTime<Utc>) -> Result<u64>;
}

/// Shared backend-neutral guard run before recording an approval or denial.
///
/// Enforces:
/// 1. Valid non-empty `decided_by` principal.
/// 2. Non-self-approval (`decided_by != requested_by`).
/// 3. Request is still `Pending`.
/// 4. Request has not expired at `now`.
pub(crate) fn validate_approval_decision(
    existing: &ApprovalRequest,
    decision: &ApprovalDecisionInput,
    now: DateTime<Utc>,
) -> Result<()> {
    decision.validate().map_err(|err| CommerceError::ValidationError(err.to_string()))?;
    if existing.status != ApprovalRequestStatus::Pending {
        return Err(CommerceError::Conflict(format!(
            "approval request {} is already {} and cannot be decided again",
            existing.id, existing.status
        )));
    }
    if existing.expires_at.is_some_and(|exp| exp <= now) {
        return Err(CommerceError::Conflict(format!(
            "approval request {} has expired and can no longer be decided",
            existing.id
        )));
    }
    if decision.decided_by.trim() == existing.requested_by.trim() {
        return Err(CommerceError::NotPermitted(
            "requester cannot approve or deny their own approval request".into(),
        ));
    }
    Ok(())
}
