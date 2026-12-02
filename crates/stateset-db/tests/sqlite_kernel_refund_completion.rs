#![cfg(feature = "sqlite")]

//! Settlement, accounting, receipts and facts are one governed transaction.
use chrono::{Datelike, NaiveDate, Utc};
use rust_decimal_macros::dec;
use stateset_core::{
    CommandEnvelope, CompleteRefund, CreateAutoPostingConfig, CreateCustomer, CreateGlPeriod,
    CreateOrder, CreateOrderItem, CreatePayment, CreateRefund, CustomerRepository, ExecutionMode,
    ExecutionStatus, GeneralLedgerRepository, KernelCommandPolicy, KernelPolicy, KernelPrincipal,
    OrderRepository, PaymentRepository, PrincipalKind, ProductId, Refund, RefundStatus,
};
use stateset_db::{DatabaseConfig, SqliteDatabase};
use uuid::Uuid;

const COMMAND: &str = "payments.complete_refund";

fn policy() -> KernelPolicy {
    KernelPolicy::new("refund-v1").allow(COMMAND, KernelCommandPolicy::requiring([COMMAND]))
}

fn command(id: Uuid, key: &str) -> CommandEnvelope<CompleteRefund> {
    let mut command = CommandEnvelope::preview(
        COMMAND,
        key,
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

fn pending_refund(db: &SqliteDatabase) -> Refund {
    let payment =
        db.payments().create(CreatePayment { amount: dec!(0.30), ..Default::default() }).unwrap();
    db.payments().mark_completed(payment.id).unwrap();
    db.payments()
        .create_refund(CreateRefund {
            payment_id: payment.id,
            amount: Some(dec!(0.10)),
            ..Default::default()
        })
        .unwrap()
}

fn evidence_counts(db: &SqliteDatabase) -> (i64, i64, i64, i64) {
    db.conn().unwrap().query_row(
        "SELECT (SELECT COUNT(*) FROM kernel_receipts),
                (SELECT COUNT(*) FROM kernel_receipt_audit_log),
                (SELECT COUNT(*) FROM kernel_outbox WHERE event_type='payments.refund_completed.v1'),
                (SELECT COUNT(*) FROM gl_journal_entries WHERE source_document_type='refund')",
        [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ).unwrap()
}

fn configure_accounting(db: &SqliteDatabase) {
    let gl = db.general_ledger();
    gl.initialize_chart_of_accounts().unwrap();
    let acct = |number| gl.get_account_by_number(number).unwrap().unwrap().id;
    let year = Utc::now().year();
    let period = gl
        .create_period(CreateGlPeriod {
            period_name: format!("{year}-refund"),
            fiscal_year: year,
            period_number: 1,
            start_date: NaiveDate::from_ymd_opt(year, 1, 1).unwrap(),
            end_date: NaiveDate::from_ymd_opt(year, 12, 31).unwrap(),
        })
        .unwrap();
    gl.open_period(period.id).unwrap();
    gl.set_auto_posting_config(CreateAutoPostingConfig {
        config_name: "default".into(),
        cash_account_id: acct("1010"),
        accounts_receivable_account_id: acct("1100"),
        inventory_account_id: acct("1200"),
        accounts_payable_account_id: acct("2010"),
        unearned_revenue_account_id: None,
        sales_revenue_account_id: acct("4010"),
        shipping_revenue_account_id: None,
        sales_tax_payable_account_id: None,
        goods_received_not_invoiced_account_id: None,
        inventory_adjustment_account_id: None,
        work_in_progress_account_id: None,
        cogs_account_id: acct("5010"),
        bad_debt_expense_account_id: None,
        fx_gain_loss_account_id: None,
        auto_post_depreciation: false,
        auto_post_revenue_recognition: false,
    })
    .unwrap();
}

#[test]
fn preview_apply_and_restart_replay_preserve_one_exact_settlement() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("refund.db");
    let db = SqliteDatabase::new(&DatabaseConfig::sqlite(path.to_str().unwrap())).unwrap();
    configure_accounting(&db);
    let refund = pending_refund(&db);
    let mut request = command(refund.id, "settle-refund");
    let preview = db.kernel_executor(policy()).execute_complete_refund(&request).unwrap();
    assert_eq!(preview.status, ExecutionStatus::Previewed);
    assert_eq!(db.payments().get_refund(refund.id).unwrap().unwrap().status, RefundStatus::Pending);
    assert_eq!(evidence_counts(&db), (1, 1, 0, 0));

    request.command_id = Uuid::new_v4();
    request.mode = ExecutionMode::Apply;
    let settled = db.kernel_executor(policy()).execute_complete_refund(&request).unwrap();
    assert_eq!(settled.status, ExecutionStatus::Succeeded);
    assert_eq!(settled.event_ids.len(), 1);
    assert!(settled.audit_hash.is_some());
    assert_eq!(db.payments().get(refund.payment_id).unwrap().unwrap().amount_refunded, dec!(0.10));
    assert_eq!(evidence_counts(&db), (1, 2, 1, 1));
    let totals: (String, String, String) = db.conn().unwrap().query_row(
        "SELECT total_debits, total_credits, status FROM gl_journal_entries WHERE source_document_id=?",
        [refund.id.to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    ).unwrap();
    assert_eq!(totals.0.parse::<rust_decimal::Decimal>().unwrap(), dec!(0.10));
    assert_eq!(totals.1.parse::<rust_decimal::Decimal>().unwrap(), dec!(0.10));
    assert_eq!(totals.2, "posted");
    drop(db);

    let db = SqliteDatabase::new(&DatabaseConfig::sqlite(path.to_str().unwrap())).unwrap();
    request.command_id = Uuid::new_v4();
    let replay = db.kernel_executor(policy()).execute_complete_refund(&request).unwrap();
    assert_eq!(replay.receipt_id, settled.receipt_id);
    assert_eq!(evidence_counts(&db), (1, 2, 1, 1));
    assert!(db.kernel_outbox().verify_audit_chain().unwrap().valid);

    let mut other = command(refund.id, "second-settlement");
    other.mode = ExecutionMode::Apply;
    assert_eq!(
        db.kernel_executor(policy()).execute_complete_refund(&other).unwrap().status,
        ExecutionStatus::Rejected
    );
    assert_eq!(evidence_counts(&db).2, 1);
    assert_eq!(evidence_counts(&db).3, 1);
}

#[test]
fn required_receipt_audit_event_and_journal_failures_roll_back_refund_and_order() {
    for (table, operation) in [
        ("kernel_receipts", "INSERT"),
        ("kernel_receipts", "UPDATE"),
        ("kernel_receipt_audit_log", "INSERT"),
        ("kernel_outbox", "INSERT"),
        ("gl_journal_entries", "INSERT"),
    ] {
        for failure in ["IGNORE", "ABORT, 'injected settlement failure'"] {
            let db = SqliteDatabase::in_memory().unwrap();
            configure_accounting(&db);
            let customer = db
                .customers()
                .create(CreateCustomer {
                    email: "refund@example.com".into(),
                    first_name: "Refund".into(),
                    last_name: "Test".into(),
                    ..Default::default()
                })
                .unwrap();
            let order = db
                .orders()
                .create(CreateOrder {
                    customer_id: customer.id,
                    items: vec![CreateOrderItem {
                        product_id: ProductId::new(),
                        sku: "REFUND".into(),
                        name: "Refund".into(),
                        quantity: 1,
                        unit_price: dec!(0.30),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .unwrap();
            let payment = db
                .payments()
                .create(CreatePayment {
                    order_id: Some(order.id),
                    amount: dec!(0.30),
                    ..Default::default()
                })
                .unwrap();
            db.payments().mark_completed(payment.id).unwrap();
            let refund = db
                .payments()
                .create_refund(CreateRefund {
                    payment_id: payment.id,
                    amount: Some(dec!(0.30)),
                    ..Default::default()
                })
                .unwrap();
            let mut request = command(refund.id, "faulted-refund");
            if operation == "UPDATE" {
                assert_eq!(
                    db.kernel_executor(policy()).execute_complete_refund(&request).unwrap().status,
                    ExecutionStatus::Previewed
                );
            }
            let before = evidence_counts(&db);
            let payment_before =
                serde_json::to_value(db.payments().get(payment.id).unwrap()).unwrap();
            let order_before = serde_json::to_value(db.orders().get(order.id).unwrap()).unwrap();
            db.conn().unwrap().execute_batch(&format!(
                "CREATE TRIGGER fault BEFORE {operation} ON {table} BEGIN SELECT RAISE({failure}); END;"
            )).unwrap();
            request.mode = ExecutionMode::Apply;
            let result = db.kernel_executor(policy()).execute_complete_refund(&request);
            assert!(result.is_err(), "{table} {operation} {failure}: {result:?}");
            assert_eq!(evidence_counts(&db), before);
            assert_eq!(
                serde_json::to_value(db.payments().get(payment.id).unwrap()).unwrap(),
                payment_before
            );
            assert_eq!(
                serde_json::to_value(db.orders().get(order.id).unwrap()).unwrap(),
                order_before
            );
            assert_eq!(
                db.payments().get_refund(refund.id).unwrap().unwrap().status,
                RefundStatus::Pending
            );
            db.conn().unwrap().execute_batch("DROP TRIGGER fault").unwrap();
            let settled = db.kernel_executor(policy()).execute_complete_refund(&request).unwrap();
            assert_eq!(settled.status, ExecutionStatus::Succeeded);
            assert_eq!(
                db.orders().get(order.id).unwrap().unwrap().payment_status.to_string(),
                "refunded"
            );
            assert_eq!(evidence_counts(&db).2, 1);
            assert_eq!(evidence_counts(&db).3, 1);
            assert!(db.kernel_outbox().verify_audit_chain().unwrap().valid);
        }
    }
}

#[test]
fn concurrent_completions_cannot_duplicate_settlement() {
    let db = std::sync::Arc::new(SqliteDatabase::in_memory().unwrap());
    let refund = pending_refund(&db);
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(4));
    let workers: Vec<_> = (0..4)
        .map(|i| {
            let db = db.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let mut request = command(refund.id, &format!("concurrent-{i}"));
                request.mode = ExecutionMode::Apply;
                barrier.wait();
                db.kernel_executor(policy()).execute_complete_refund(&request).unwrap().status
            })
        })
        .collect();
    let statuses: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
    assert_eq!(statuses.iter().filter(|s| **s == ExecutionStatus::Succeeded).count(), 1);
    assert_eq!(statuses.iter().filter(|s| **s == ExecutionStatus::Rejected).count(), 3);
    assert_eq!(db.payments().get(refund.payment_id).unwrap().unwrap().amount_refunded, dec!(0.10));
    assert_eq!(evidence_counts(&db).2, 1);
}

#[test]
fn refund_completion_rechecks_capture_capacity_currency_and_policy() {
    for change in [
        "amount='0.05'",
        "amount_refunded='0.25'",
        "currency='EUR'",
        "amount_refunded='-0.01'",
        "amount_refunded='0.001'",
    ] {
        let db = SqliteDatabase::in_memory().unwrap();
        let refund = pending_refund(&db);
        db.conn()
            .unwrap()
            .execute(
                &format!("UPDATE payments SET {change} WHERE id=?"),
                [refund.payment_id.to_string()],
            )
            .unwrap();
        let mut request = command(refund.id, "changed-capture");
        request.mode = ExecutionMode::Apply;
        let receipt = db.kernel_executor(policy()).execute_complete_refund(&request).unwrap();
        assert_eq!(receipt.status, ExecutionStatus::Rejected, "{change}");
        assert!(
            db.payments().complete_refund(refund.id).is_err(),
            "repository must share the guard"
        );
        assert_eq!(
            db.payments().get_refund(refund.id).unwrap().unwrap().status,
            RefundStatus::Pending
        );
        assert_eq!(evidence_counts(&db).2, 0);
    }
    let db = SqliteDatabase::in_memory().unwrap();
    let refund = pending_refund(&db);
    let mut request = command(refund.id, "denied-refund");
    request.mode = ExecutionMode::Apply;
    request.principal.capabilities.clear();
    let receipt = db.kernel_executor(policy()).execute_complete_refund(&request).unwrap();
    assert_eq!(receipt.error_code.as_deref(), Some("kernel.policy_denied"));
    assert_eq!(db.payments().get_refund(refund.id).unwrap().unwrap().status, RefundStatus::Pending);
    assert_eq!(evidence_counts(&db).2, 0);
}
