//! PostgreSQL parity & concurrency integration tests for the unified durable
//! outbox (`PgKernelOutboxRepository` / `KernelOutboxRepository`) and persistent
//! multi-agent approval queue (`PgKernelApprovalRepository` / `KernelApprovalRepository`).
//!
//! Automatically discovered and executed by `scripts/ci/run_postgres_parity_matrix.sh`.
//! Skips cleanly when `POSTGRES_URL` / `DATABASE_URL` is unset.

#![cfg(feature = "postgres")]

use chrono::{Duration, Utc};
use stateset_core::{
    ApprovalDecisionInput, ApprovalFilter, ApprovalRequestStatus, CommerceError,
    CreateApprovalRequest, CurrencyCode, MoneyWire,
};
use stateset_db::{Database, PostgresDatabase};
use uuid::Uuid;

fn postgres_url() -> Option<String> {
    std::env::var("POSTGRES_URL").ok().or_else(|| std::env::var("DATABASE_URL").ok())
}

#[tokio::test]
async fn postgres_approval_queue_and_outbox_skip_locked_parity() {
    let Some(url) = postgres_url() else {
        eprintln!("skipping postgres_multitenant_outbox_approvals: POSTGRES_URL not set");
        return;
    };

    let db = PostgresDatabase::connect(&url).await.expect("connect postgres");
    let unique = Uuid::new_v4();
    let key = format!("pg-approval-{unique}");

    let approvals = db.kernel_approvals();
    let created = approvals
        .create_async(&CreateApprovalRequest {
            command_type: "payments.create_refund".into(),
            idempotency_key: key.clone(),
            requested_by: format!("agent:pg-{unique}"),
            tenant_id: Some("tenant:pg-ci".into()),
            store_id: Some("store:pg-ci".into()),
            scope: "payments.create_refund".into(),
            reason: Some("Postgres parity verification".into()),
            amount: Some(MoneyWire { amount: "42.75".into(), currency: CurrencyCode::USD }),
            payload_summary: serde_json::json!({ "case": unique.to_string() }),
            expires_at: Some(Utc::now() + Duration::hours(1)),
        })
        .await
        .expect("create pg approval");
    assert_eq!(created.status, ApprovalRequestStatus::Pending);

    // Self-approval fails closed on Postgres identically to SQLite
    let self_err = approvals
        .approve_async(
            created.id,
            &ApprovalDecisionInput { decided_by: created.requested_by.clone(), note: None },
        )
        .await
        .expect_err("self approval must be forbidden");
    assert!(matches!(self_err, CommerceError::NotPermitted(_)));

    // Operator approves -> transitions to Approved and mints valid ApprovalEvidence
    let approved = approvals
        .approve_async(
            created.id,
            &ApprovalDecisionInput {
                decided_by: "operator:pg-admin".into(),
                note: Some("Approved in PG CI".into()),
            },
        )
        .await
        .expect("approve pg request");
    assert_eq!(approved.status, ApprovalRequestStatus::Approved);
    let evidence = approved.to_evidence(Utc::now()).expect("mint evidence");
    assert_eq!(evidence.approval_id, created.id.to_string());
    assert_eq!(evidence.approved_by, "operator:pg-admin");

    // Verify backend-neutral trait accessors work via Database::kernel_outbox_repo & kernel_approvals_repo
    let list = approvals
        .list_async(&ApprovalFilter {
            status: Some(ApprovalRequestStatus::Approved),
            tenant_id: Some("tenant:pg-ci".into()),
            store_id: Some("store:pg-ci".into()),
            limit: Some(50),
            ..Default::default()
        })
        .await
        .expect("list approvals");
    assert!(list.iter().any(|r| r.id == created.id));

    // Verify outbox SKIP LOCKED concurrent leasing never double-claims the same event
    let outbox = db.kernel_outbox();
    let (batch_a, batch_b) = tokio::join!(
        outbox.claim_pending_async("pg-worker-a", 50, 30),
        outbox.claim_pending_async("pg-worker-b", 50, 30),
    );
    let batch_a = batch_a.expect("claim worker a");
    let batch_b = batch_b.expect("claim worker b");
    let ids_a: std::collections::HashSet<Uuid> = batch_a.iter().map(|e| e.id).collect();
    let ids_b: std::collections::HashSet<Uuid> = batch_b.iter().map(|e| e.id).collect();
    assert!(
        ids_a.is_disjoint(&ids_b),
        "SKIP LOCKED must prevent concurrent workers from leasing the same outbox event"
    );

    // Ensure Database trait exposes both backend-neutral repos
    assert!(db.kernel_outbox_repo().is_some());
    assert!(db.kernel_approvals_repo().is_some());

    // Settle any claimed events cleanly so the shared test database stays tidy
    for event in batch_a.into_iter().chain(batch_b) {
        if let Some(token) = event.lease_owner.as_deref() {
            let _ = outbox.mark_published_by_async(event.id, token).await;
        }
    }
}
