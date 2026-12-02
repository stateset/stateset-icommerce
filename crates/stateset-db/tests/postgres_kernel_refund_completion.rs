#![cfg(feature = "postgres")]

//! Live backend proofs; the URL helper refuses a silent CI skip.
use rust_decimal_macros::dec;
use stateset_core::{
    CommandEnvelope, CompleteRefund, CreatePayment, CreateRefund, ExecutionMode, ExecutionStatus,
    KernelCommandPolicy, KernelPolicy, KernelPrincipal, PrincipalKind, Refund, RefundStatus,
};
use stateset_db::PostgresDatabase;
use uuid::Uuid;

const COMMAND: &str = "payments.complete_refund";

fn policy() -> KernelPolicy {
    KernelPolicy::new("refund-v1").allow(COMMAND, KernelCommandPolicy::requiring([COMMAND]))
}

fn command(id: Uuid) -> CommandEnvelope<CompleteRefund> {
    let mut command = CommandEnvelope::preview(
        COMMAND,
        Uuid::new_v4().to_string(),
        KernelPrincipal {
            id: "agent:refunds".into(),
            kind: PrincipalKind::Agent,
            tenant_id: Some("tenant:test".into()),
            delegated_by: Some("operator:test".into()),
            capabilities: vec![COMMAND.into()],
        },
        CompleteRefund { refund_id: id },
    );
    command.store_id = Some("store:test".into());
    command.policy_version = Some("refund-v1".into());
    command
}

async fn pending_refund(db: &PostgresDatabase) -> Refund {
    let payment = db
        .payments()
        .create_async(CreatePayment { amount: dec!(9007199254740993.25), ..Default::default() })
        .await
        .unwrap();
    db.payments().mark_completed_async(payment.id.into_uuid()).await.unwrap();
    db.payments()
        .create_refund_async(CreateRefund {
            payment_id: payment.id,
            amount: Some(dec!(0.10)),
            ..Default::default()
        })
        .await
        .unwrap()
}

async fn completed_facts(db: &PostgresDatabase, id: Uuid) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM kernel_outbox WHERE event_type='payments.refund_completed.v1' AND aggregate_id=$1")
        .bind(id.to_string()).fetch_one(db.pool()).await.unwrap()
}

#[tokio::test]
async fn preview_replay_and_exact_partial_refunds_work_with_one_connection() {
    let Some(url) = stateset_test_utils::postgres_url() else { return };
    let db = PostgresDatabase::connect_with_options(&url, 1, 5).await.unwrap();
    let refund = pending_refund(&db).await;
    let mut request = command(refund.id);
    let preview =
        db.kernel_executor(policy()).execute_complete_refund_async(&request).await.unwrap();
    assert_eq!(preview.status, ExecutionStatus::Previewed);
    assert_eq!(
        db.payments().get_refund_async(refund.id).await.unwrap().unwrap().status,
        RefundStatus::Pending
    );
    assert_eq!(completed_facts(&db, refund.id).await, 0);
    request.mode = ExecutionMode::Apply;
    request.command_id = Uuid::new_v4();
    let settled =
        db.kernel_executor(policy()).execute_complete_refund_async(&request).await.unwrap();
    assert_eq!(settled.status, ExecutionStatus::Succeeded);
    assert_eq!(settled.event_ids.len(), 1);
    assert!(settled.audit_hash.is_some());
    drop(db);
    let db = PostgresDatabase::connect_with_options(&url, 1, 5).await.unwrap();
    request.command_id = Uuid::new_v4();
    let replay =
        db.kernel_executor(policy()).execute_complete_refund_async(&request).await.unwrap();
    assert_eq!(replay.receipt_id, settled.receipt_id);
    assert_eq!(completed_facts(&db, refund.id).await, 1);
    let remainder = db
        .payments()
        .create_refund_async(CreateRefund {
            payment_id: refund.payment_id,
            amount: Some(dec!(9007199254740993.15)),
            ..Default::default()
        })
        .await
        .unwrap();
    let mut request = command(remainder.id);
    request.mode = ExecutionMode::Apply;
    assert_eq!(
        db.kernel_executor(policy()).execute_complete_refund_async(&request).await.unwrap().status,
        ExecutionStatus::Succeeded
    );
    let payment = db.payments().get_async(refund.payment_id.into_uuid()).await.unwrap().unwrap();
    assert_eq!(payment.amount_refunded, dec!(9007199254740993.25));
    assert_eq!(payment.status.to_string(), "refunded");
    assert!(db.kernel_outbox().verify_audit_chain_async().await.unwrap().valid);
}

#[tokio::test]
async fn required_evidence_failures_roll_back_settlement() {
    let Some(url) = stateset_test_utils::postgres_url() else { return };
    let db = PostgresDatabase::connect_with_options(url, 1, 5).await.unwrap();
    for (table, operation) in [
        ("kernel_receipts", "INSERT"),
        ("kernel_receipts", "UPDATE"),
        ("kernel_receipt_audit_log", "INSERT"),
        ("kernel_outbox", "INSERT"),
    ] {
        for refusal in ["RETURN NULL", "RAISE EXCEPTION 'injected settlement failure'"] {
            let refund = pending_refund(&db).await;
            let mut request = command(refund.id);
            if operation == "UPDATE" {
                assert_eq!(
                    db.kernel_executor(policy())
                        .execute_complete_refund_async(&request)
                        .await
                        .unwrap()
                        .status,
                    ExecutionStatus::Previewed
                );
            }
            let name = format!("refund_fault_{}", Uuid::new_v4().simple());
            let predicate = match table {
                "kernel_outbox" => format!(
                    "NEW.aggregate_id='{}' AND NEW.event_type='payments.refund_completed.v1'",
                    refund.id
                ),
                "kernel_receipt_audit_log" => {
                    format!("NEW.receipt->>'idempotency_key'='{}'", request.idempotency_key)
                }
                _ => format!("NEW.idempotency_key='{}'", request.idempotency_key),
            };
            sqlx::raw_sql(&format!(
                "CREATE FUNCTION {name}() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN
                 IF {predicate} THEN {refusal}; END IF; RETURN NEW; END; $$;
                 CREATE TRIGGER {name} BEFORE {operation} ON {table} FOR EACH ROW EXECUTE FUNCTION {name}();"
            )).execute(db.pool()).await.unwrap();
            request.mode = ExecutionMode::Apply;
            let result = db.kernel_executor(policy()).execute_complete_refund_async(&request).await;
            sqlx::raw_sql(&format!("DROP TRIGGER {name} ON {table}; DROP FUNCTION {name}();"))
                .execute(db.pool())
                .await
                .unwrap();
            assert!(result.is_err(), "{table} {operation} {refusal}: {result:?}");
            assert_eq!(
                db.payments().get_refund_async(refund.id).await.unwrap().unwrap().status,
                RefundStatus::Pending
            );
            assert_eq!(
                db.payments()
                    .get_async(refund.payment_id.into_uuid())
                    .await
                    .unwrap()
                    .unwrap()
                    .amount_refunded,
                dec!(0)
            );
            assert_eq!(completed_facts(&db, refund.id).await, 0);
            let retained = db
                .kernel_outbox()
                .receipt_by_idempotency_key_async(&request.idempotency_key)
                .await
                .unwrap();
            if operation == "UPDATE" {
                assert_eq!(retained.unwrap().receipt["status"], "previewed");
            } else {
                assert!(retained.is_none());
            }
            assert_eq!(
                db.kernel_executor(policy())
                    .execute_complete_refund_async(&request)
                    .await
                    .unwrap()
                    .status,
                ExecutionStatus::Succeeded
            );
            assert_eq!(completed_facts(&db, refund.id).await, 1);
        }
    }
    assert!(db.kernel_outbox().verify_audit_chain_async().await.unwrap().valid);
}

#[tokio::test]
async fn concurrent_sibling_refunds_and_retries_conserve_the_capture() {
    let Some(url) = stateset_test_utils::postgres_url() else { return };
    let db = std::sync::Arc::new(PostgresDatabase::connect(url).await.unwrap());
    let first = pending_refund(&db).await;
    let second = db
        .payments()
        .create_refund_async(CreateRefund {
            payment_id: first.payment_id,
            amount: Some(dec!(9007199254740993.15)),
            ..Default::default()
        })
        .await
        .unwrap();
    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(4));
    let mut workers = Vec::new();
    for id in [first.id, first.id, second.id, second.id] {
        let db = db.clone();
        let barrier = barrier.clone();
        workers.push(tokio::spawn(async move {
            let mut request = command(id);
            request.mode = ExecutionMode::Apply;
            barrier.wait().await;
            db.kernel_executor(policy())
                .execute_complete_refund_async(&request)
                .await
                .unwrap()
                .status
        }));
    }
    let mut successes = 0;
    for worker in workers {
        let status = worker.await.unwrap();
        if status == ExecutionStatus::Succeeded {
            successes += 1;
        } else {
            assert_eq!(status, ExecutionStatus::Rejected);
        }
    }
    assert_eq!(successes, 2);
    assert_eq!(completed_facts(&db, first.id).await, 1);
    assert_eq!(completed_facts(&db, second.id).await, 1);
    assert_eq!(
        db.payments()
            .get_async(first.payment_id.into_uuid())
            .await
            .unwrap()
            .unwrap()
            .amount_refunded,
        dec!(9007199254740993.25)
    );
}
