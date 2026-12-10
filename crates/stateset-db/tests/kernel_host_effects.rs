//! Host operations must never redispatch after an acknowledgement is lost.
use serde_json::json;
use stateset_core::{
    CommandEnvelope, ExecutionStatus, HostEffectEvidence, HostEffectFinish, HostEffectIntent,
    HostEffectOutcome, KernelCommandPolicy, KernelPolicy, KernelPrincipal, PrincipalKind,
    ReconcileHostEffect,
};
use stateset_db::kernel::host_effect::{IntentCommand, RECONCILE, ReconcileCommand};
use uuid::Uuid;

const TOOL: &str = "host.a2a_pay";

fn principal(kind: PrincipalKind, grant: &str) -> KernelPrincipal {
    KernelPrincipal {
        id: "subject".into(),
        kind,
        tenant_id: Some("tenant".into()),
        delegated_by: Some("owner".into()),
        capabilities: vec![grant.into()],
    }
}
fn policy() -> KernelPolicy {
    KernelPolicy::new("policy")
        .allow(TOOL, KernelCommandPolicy::requiring([TOOL]))
        .allow(RECONCILE, KernelCommandPolicy::requiring([RECONCILE]))
}
fn intent() -> IntentCommand {
    let mut c = CommandEnvelope::preview(
        TOOL,
        Uuid::new_v4().to_string(),
        principal(PrincipalKind::Agent, TOOL),
        HostEffectIntent {
            args_digest: "a".repeat(64),
            context_digest: "b".repeat(64),
            effect:
                json!({"tool":"a2a_pay","amount":"12.50","asset":"USD","counterparty":"recipient"})
                    .as_object()
                    .unwrap()
                    .clone(),
        },
    );
    c.policy_version = Some("policy".into());
    c.store_id = Some("store".into());
    c
}
fn evidence(outcome: HostEffectOutcome) -> HostEffectEvidence {
    HostEffectEvidence {
        outcome,
        result_digest: "c".repeat(64),
        summary: json!({"reference":"provider-123"}).as_object().unwrap().clone(),
    }
}
fn reconcile(key: &str, receipt: Uuid) -> ReconcileCommand {
    let mut c = CommandEnvelope::preview(
        RECONCILE,
        Uuid::new_v4().to_string(),
        principal(PrincipalKind::Human, RECONCILE),
        ReconcileHostEffect {
            original_idempotency_key: key.into(),
            expected_receipt_id: receipt,
            evidence: evidence(HostEffectOutcome::Confirmed),
        },
    );
    c.store_id = Some("store".into());
    c.policy_version = Some("policy".into());
    c
}

#[cfg(feature = "sqlite")]
#[test]
fn sqlite_single_dispatch_and_verified_recovery_after_restart() {
    use stateset_db::{DatabaseConfig, SqliteDatabase};
    use std::sync::{Arc, Barrier};
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("effect.db");
    let config = DatabaseConfig::sqlite(path.to_str().unwrap());
    let db = SqliteDatabase::new(&config).unwrap();
    let executor = db.kernel_executor(policy());
    let mut command = intent();
    let preview = executor.begin_kernel_host_effect(&command).unwrap();
    assert_eq!(preview.receipt.status, ExecutionStatus::Previewed);
    assert!(preview.claim_token.is_none());
    command = command.into_apply();
    const WORKERS: usize = 5;
    let barrier = Arc::new(Barrier::new(WORKERS));
    let claims = std::thread::scope(|s| {
        let workers: Vec<_> = (0..WORKERS)
            .map(|_| {
                let b = barrier.clone();
                let e = executor.clone();
                let mut c = command.clone();
                c.command_id = Uuid::new_v4();
                s.spawn(move || {
                    b.wait();
                    let claim = e.begin_kernel_host_effect(&c).unwrap();
                    (c, claim)
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).collect::<Vec<_>>()
    });
    assert!(claims.iter().all(|(_, r)| r.receipt.status == ExecutionStatus::Pending));
    assert_eq!(claims.iter().filter(|(_, r)| r.claim_token.is_some()).count(), 1);
    let (winner, claim) = claims.into_iter().find(|(_, r)| r.claim_token.is_some()).unwrap();
    let token = claim.claim_token.unwrap();
    // If recording a successful observation fails, the worker may retry the
    // confirmation, but a competing process must still see a pending claim.
    let conn = db.conn().unwrap();
    conn.execute_batch("CREATE TRIGGER fail_observation BEFORE INSERT ON kernel_receipt_audit_log WHEN json_extract(NEW.receipt,'$.status')='succeeded' BEGIN SELECT RAISE(ABORT,'audit unavailable'); END").unwrap();
    let payment_proof = HostEffectFinish {
        claim_token: token.clone(),
        evidence: evidence(HostEffectOutcome::Confirmed),
    };
    assert!(executor.finish_kernel_host_effect(&winner, &payment_proof).is_err());
    assert!(executor.begin_kernel_host_effect(&winner).unwrap().claim_token.is_none());
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM kernel_outbox WHERE event_type = 'host_effect.observed.v1' AND command_id=?", [winner.command_id.to_string()], |r|r.get::<_,i64>(0)).unwrap(),0);
    conn.execute_batch("DROP TRIGGER fail_observation").unwrap();
    drop(conn);

    assert!(!serde_json::to_string(&claim.receipt).unwrap().contains(&token));
    let mut confirmation = HostEffectFinish {
        claim_token: "0".repeat(64),
        evidence: evidence(HostEffectOutcome::Unknown),
    };
    assert!(executor.finish_kernel_host_effect(&winner, &confirmation).is_err());
    confirmation.claim_token = token;
    let mut different = winner.clone();
    different.payload.args_digest = "d".repeat(64);
    assert!(executor.finish_kernel_host_effect(&different, &confirmation).is_err());
    let conflict = executor.begin_kernel_host_effect(&different).unwrap();
    assert_eq!(conflict.receipt.error_code.as_deref(), Some("kernel.idempotency_conflict"));
    let uncertain = executor.finish_kernel_host_effect(&winner, &confirmation).unwrap();
    assert_eq!(uncertain.error_code.as_deref(), Some("kernel.host_effect_uncertain"));
    assert_eq!(executor.finish_kernel_host_effect(&winner, &confirmation).unwrap(), uncertain);
    drop(executor);
    drop(db);
    let db = SqliteDatabase::new(&config).unwrap();
    let executor = db.kernel_executor(policy());
    let retry = executor.begin_kernel_host_effect(&command).unwrap();
    assert!(retry.claim_token.is_none());
    assert_eq!(retry.receipt, uncertain);
    let settlement = reconcile(&winner.idempotency_key, uncertain.receipt_id);
    let r = executor.reconcile_kernel_host_effect(&settlement).unwrap();
    assert_eq!(r.status, ExecutionStatus::Previewed);
    let mut wrong = settlement.clone().into_apply();
    wrong.principal.kind = PrincipalKind::Agent;
    wrong.idempotency_key = Uuid::new_v4().to_string();
    wrong.command_id = Uuid::new_v4();
    assert_eq!(
        executor.reconcile_kernel_host_effect(&wrong).unwrap().status,
        ExecutionStatus::Rejected
    );
    let mut wrong_store = settlement.clone().into_apply();
    wrong_store.store_id = Some("another-store".into());
    wrong_store.idempotency_key = Uuid::new_v4().to_string();
    wrong_store.command_id = Uuid::new_v4();
    assert_eq!(
        executor.reconcile_kernel_host_effect(&wrong_store).unwrap().status,
        ExecutionStatus::Rejected
    );
    let settlement = settlement.into_apply();
    let reconciled = executor.reconcile_kernel_host_effect(&settlement).unwrap();
    assert_eq!(reconciled.status, ExecutionStatus::Succeeded);
    assert_eq!(executor.reconcile_kernel_host_effect(&settlement).unwrap(), reconciled);
    let final_result = executor.begin_kernel_host_effect(&command).unwrap();
    assert!(final_result.claim_token.is_none());
    assert_eq!(Some(final_result.receipt.receipt_id), reconciled.result);
    assert_eq!(final_result.receipt.status, ExecutionStatus::Succeeded);
    assert!(db.kernel_outbox().verify_audit_chain().unwrap().valid);
}

#[cfg(feature = "sqlite")]
#[test]
fn missing_materialized_receipt_and_failed_audit_write_do_not_issue_a_claim() {
    let db = stateset_db::SqliteDatabase::in_memory().unwrap();
    let executor = db.kernel_executor(policy());
    let c = intent().into_apply();
    let mut denied = c.clone();
    denied.idempotency_key = "denied".into();
    denied.command_id = Uuid::new_v4();
    denied.principal.capabilities.clear();
    let rejected = executor.begin_kernel_host_effect(&denied).unwrap();
    assert_eq!(rejected.receipt.status, ExecutionStatus::Rejected);
    assert!(rejected.claim_token.is_none());
    let conn = db.conn().unwrap();
    conn.execute_batch("CREATE TRIGGER fail_host_audit BEFORE INSERT ON kernel_receipt_audit_log BEGIN SELECT RAISE(ABORT,'audit unavailable'); END").unwrap();
    assert!(executor.begin_kernel_host_effect(&c).is_err());
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM kernel_outbox WHERE event_type='host_effect.claimed.v1'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    conn.execute_batch("DROP TRIGGER fail_host_audit").unwrap();
    let fresh = executor.begin_kernel_host_effect(&c).unwrap();
    assert!(fresh.claim_token.is_some());
    conn.execute("DELETE FROM kernel_receipts WHERE idempotency_key=?", [&c.idempotency_key])
        .unwrap();
    assert!(executor.begin_kernel_host_effect(&c).is_err());
}

#[cfg(feature = "postgres")]
#[tokio::test]
async fn postgres_external_dispatch_claim_serializes_and_outcome_survives_retry() {
    use stateset_db::PostgresDatabase;
    use std::sync::Arc;
    let Some(url) = stateset_test_utils::postgres_url() else {
        return;
    };
    let db = Arc::new(PostgresDatabase::connect(&url).await.unwrap());
    let c = intent().into_apply();
    let mut workers = Vec::new();
    for _ in 0..5 {
        let db = db.clone();
        let mut c = c.clone();
        c.command_id = Uuid::new_v4();
        workers.push(tokio::spawn(async move {
            let r = db.kernel_executor(policy()).begin_kernel_host_effect_async(&c).await.unwrap();
            (c, r)
        }));
    }
    let mut winners = Vec::new();
    for worker in workers {
        let (owner, claim) = worker.await.unwrap();
        assert_eq!(claim.receipt.status, ExecutionStatus::Pending);
        if let Some(token) = claim.claim_token {
            winners.push((owner, token));
        }
    }
    assert_eq!(winners.len(), 1);
    let e = db.kernel_executor(policy());
    let (owner, token) = winners.pop().unwrap();
    let f =
        HostEffectFinish { claim_token: token, evidence: evidence(HostEffectOutcome::Confirmed) };
    let completed = e.finish_kernel_host_effect_async(&owner, &f).await.unwrap();
    assert_eq!(completed.status, ExecutionStatus::Succeeded);
    let retry = e.begin_kernel_host_effect_async(&c).await.unwrap();
    assert!(retry.claim_token.is_none());
    assert_eq!(retry.receipt, completed);
    let c = intent().into_apply();
    let claimed = e.begin_kernel_host_effect_async(&c).await.unwrap();
    let rec = reconcile(&c.idempotency_key, claimed.receipt.receipt_id).into_apply();
    // Collide with the original command's primary key while storing the second
    // receipt. Both the original update and its outbox event must roll back.
    let mut collision = rec.clone();
    collision.command_id = c.command_id;
    assert!(e.reconcile_kernel_host_effect_async(&collision).await.is_err());
    let outstanding = e.begin_kernel_host_effect_async(&c).await.unwrap();
    assert_eq!(outstanding.receipt, claimed.receipt);
    assert!(outstanding.claim_token.is_none());
    assert_eq!(
        e.reconcile_kernel_host_effect_async(&rec).await.unwrap().status,
        ExecutionStatus::Succeeded
    );
    let final_outcome = e.begin_kernel_host_effect_async(&c).await.unwrap();
    assert_eq!(final_outcome.receipt.status, ExecutionStatus::Succeeded);
    assert!(final_outcome.claim_token.is_none());
    let late = HostEffectFinish {
        claim_token: claimed.claim_token.unwrap(),
        evidence: evidence(HostEffectOutcome::Unknown),
    };
    assert!(e.finish_kernel_host_effect_async(&c, &late).await.is_err());
    assert!(db.kernel_outbox().verify_audit_chain_async().await.unwrap().valid);
}

#[cfg(feature = "sqlite")]
#[test]
fn every_host_tool_requires_its_own_grant_and_honors_preview() {
    let db = stateset_db::SqliteDatabase::in_memory().unwrap();
    let commands = stateset_core::kernel_host_commands();
    let policy = commands.iter().fold(KernelPolicy::new("policy"), |p, name| {
        // Even a broadly written policy must not turn one tool grant into another.
        p.allow(name, KernelCommandPolicy::requiring(std::iter::empty::<String>()))
    });
    let executor = db.kernel_executor(policy);
    for name in commands {
        let mut command = intent();
        command.command_type = name.clone();
        command.payload.effect.insert("tool".into(), json!(name.strip_prefix("host.").unwrap()));
        command.principal.capabilities = vec![name.clone()];
        let authorized = executor.begin_kernel_host_effect(&command).unwrap();
        assert_eq!(authorized.receipt.status, ExecutionStatus::Previewed, "{name}");
        assert!(authorized.claim_token.is_none());
        command.command_id = Uuid::new_v4();
        command.idempotency_key = Uuid::new_v4().to_string();
        command.principal.capabilities = vec!["host.unrelated_tool".into()];
        let refused = executor.begin_kernel_host_effect(&command.into_apply()).unwrap();
        assert_eq!(
            refused.receipt.error_code.as_deref(),
            Some("kernel.host_capability_required"),
            "{name}"
        );
        assert!(refused.claim_token.is_none());
    }
    assert!(db.kernel_outbox().verify_audit_chain().unwrap().valid);
}
