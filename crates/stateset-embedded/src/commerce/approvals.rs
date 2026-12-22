//! Backend-neutral persistent multi-agent approval queue (`Commerce::approvals()`).

use std::sync::Arc;

use chrono::{DateTime, Utc};
use stateset_core::{
    ApprovalDecisionInput, ApprovalEvidence, ApprovalFilter, ApprovalRequest, CommerceError,
    CreateApprovalRequest, Result,
};
use stateset_db::{Database, KernelApprovalRepository};
use uuid::Uuid;

/// Backend-neutral interface to the persistent multi-agent approval queue.
///
/// Works identically on SQLite and PostgreSQL backends, enforcing non-self-approval,
/// expiry checks, atomic outbox event emission (`kernel.approval.*`), and
/// deterministic conversion to [`ApprovalEvidence`] for governed commands.
pub struct Approvals {
    db: Arc<dyn Database>,
}

impl std::fmt::Debug for Approvals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Approvals").field("backend", &self.db.backend_name()).finish()
    }
}

impl Approvals {
    pub(crate) const fn new(db: Arc<dyn Database>) -> Self {
        Self { db }
    }

    fn repo(&self) -> Result<Box<dyn KernelApprovalRepository>> {
        self.db.kernel_approvals_repo().ok_or_else(|| {
            CommerceError::NotPermitted(format!(
                "{} backend does not expose a persistent kernel approval queue",
                self.db.backend_name()
            ))
        })
    }

    /// Create a new pending approval request.
    pub fn create(&self, input: &CreateApprovalRequest) -> Result<ApprovalRequest> {
        self.repo()?.create(input)
    }

    /// Fetch one approval request by identifier.
    pub fn get(&self, id: Uuid) -> Result<Option<ApprovalRequest>> {
        self.repo()?.get(id)
    }

    /// Fetch one approval request by its command idempotency key.
    pub fn get_by_idempotency_key(&self, idempotency_key: &str) -> Result<Option<ApprovalRequest>> {
        self.repo()?.get_by_idempotency_key(idempotency_key)
    }

    /// List approval requests matching optional filters.
    pub fn list(&self, filter: &ApprovalFilter) -> Result<Vec<ApprovalRequest>> {
        self.repo()?.list(filter)
    }

    /// Approve a pending, unexpired request (fails closed on self-approval).
    pub fn approve(&self, id: Uuid, decision: &ApprovalDecisionInput) -> Result<ApprovalRequest> {
        self.repo()?.approve(id, decision)
    }

    /// Deny a pending, unexpired request (fails closed on self-approval).
    pub fn deny(&self, id: Uuid, decision: &ApprovalDecisionInput) -> Result<ApprovalRequest> {
        self.repo()?.deny(id, decision)
    }

    /// Transition all pending requests whose `expires_at <= now` to `expired`.
    pub fn expire_stale(&self, now: DateTime<Utc>) -> Result<u64> {
        self.repo()?.expire_stale(now)
    }

    /// Produce [`ApprovalEvidence`] for an approved, unexpired request so an
    /// agent can attach it to its governed [`stateset_core::CommandEnvelope`].
    pub fn evidence_for(&self, id: Uuid) -> Result<ApprovalEvidence> {
        let record = self.get(id)?.ok_or(CommerceError::NotFound)?;
        record
            .to_evidence(Utc::now())
            .map_err(|err| CommerceError::ValidationError(err.to_string()))
    }
}

#[cfg(all(test, feature = "sqlite"))]
mod tests {
    use super::*;
    use crate::Commerce;
    use chrono::Duration;
    use stateset_core::{ApprovalRequestStatus, CurrencyCode, MoneyWire};

    #[test]
    fn approval_queue_enforces_non_self_approval_and_mints_evidence() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let created = commerce
            .approvals()
            .create(&CreateApprovalRequest {
                command_type: "payments.create_refund".into(),
                idempotency_key: "refund-approval-1".into(),
                requested_by: "agent:refund-bot".into(),
                tenant_id: Some("tenant:acme".into()),
                store_id: Some("store:prod".into()),
                scope: "payments.create_refund".into(),
                reason: Some("Customer received damaged item".into()),
                amount: Some(MoneyWire { amount: "149.99".into(), currency: CurrencyCode::USD }),
                payload_summary: serde_json::json!({ "order_id": "ord_123" }),
                expires_at: Some(Utc::now() + Duration::hours(4)),
            })
            .expect("create approval");

        assert_eq!(created.status, ApprovalRequestStatus::Pending);

        // Self-approval MUST be rejected fail-closed
        let self_err = commerce
            .approvals()
            .approve(
                created.id,
                &ApprovalDecisionInput { decided_by: "agent:refund-bot".into(), note: None },
            )
            .expect_err("self-approval must fail");
        assert!(matches!(self_err, CommerceError::NotPermitted(_)));

        // Operator approves -> evidence minted and outbox facts emitted
        let approved = commerce
            .approvals()
            .approve(
                created.id,
                &ApprovalDecisionInput {
                    decided_by: "operator:alice".into(),
                    note: Some("Verified return photo".into()),
                },
            )
            .expect("operator approve");
        assert_eq!(approved.status, ApprovalRequestStatus::Approved);
        assert_eq!(approved.decided_by.as_deref(), Some("operator:alice"));

        let evidence = commerce.approvals().evidence_for(created.id).expect("evidence");
        assert_eq!(evidence.approval_id, created.id.to_string());
        assert_eq!(evidence.approved_by, "operator:alice");
        assert_eq!(evidence.idempotency_key.as_deref(), Some("refund-approval-1"));

        // Re-deciding an already-approved request fails with Conflict
        let conflict = commerce
            .approvals()
            .deny(
                created.id,
                &ApprovalDecisionInput { decided_by: "operator:bob".into(), note: None },
            )
            .expect_err("re-decision must conflict");
        assert!(matches!(conflict, CommerceError::Conflict(_)));

        // Durable outbox received both created and approved facts atomically
        let outbox = commerce.outbox().pending(20).expect("outbox pending");
        let types: Vec<&str> = outbox.iter().map(|e| e.event_type.as_str()).collect();
        assert!(types.contains(&"kernel.approval.created"));
        assert!(types.contains(&"kernel.approval.approved"));
    }

    #[test]
    fn approval_queue_expires_stale_requests() {
        let commerce = Commerce::in_memory().expect("in-memory commerce");
        let soon = Utc::now() + Duration::seconds(5);
        let req = commerce
            .approvals()
            .create(&CreateApprovalRequest {
                command_type: "orders.transition".into(),
                idempotency_key: "expire-approval-1".into(),
                requested_by: "agent:ops".into(),
                tenant_id: None,
                store_id: None,
                scope: "orders.transition".into(),
                reason: None,
                amount: None,
                payload_summary: serde_json::json!({}),
                expires_at: Some(soon),
            })
            .expect("create");

        let expired =
            commerce.approvals().expire_stale(soon + Duration::seconds(1)).expect("expire stale");
        assert_eq!(expired, 1);

        let loaded = commerce.approvals().get(req.id).expect("get").expect("exists");
        assert_eq!(loaded.status, ApprovalRequestStatus::Expired);
    }
}
