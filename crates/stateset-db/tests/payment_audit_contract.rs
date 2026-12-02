//! Transactional mutation-evidence contract for Payments & Payment Methods across SQLite and PostgreSQL.
//!
//! Verifies that payment updates, completion, failure, batch deletes, and customer
//! payment method creation/default-switch/deletion emit required PII-free
//! `kernel_outbox` facts (`tier = recorded`) in the same transaction as the business
//! write, and roll back completely under explicit abort errors and silent
//! `RAISE(IGNORE)` trigger suppression.
#![cfg(feature = "sqlite")]

use rust_decimal_macros::dec;
use serde_json::Value;
use stateset_core::{
    CardBrand, CreateCustomer, CreatePayment, CreatePaymentMethod, CustomerRepository,
    PaymentMethodType, PaymentRepository, PaymentTransactionStatus, UpdatePayment,
};
use stateset_db::SqliteDatabase;

#[derive(Debug)]
struct OutboxFact {
    event_type: String,
    aggregate_type: String,
    aggregate_id: String,
    payload: Value,
    tier: String,
    principal_type: Option<String>,
    principal_id: Option<String>,
}

fn load_facts(db: &SqliteDatabase, aggregate_type: &str, aggregate_id: &str) -> Vec<OutboxFact> {
    let conn = db.conn().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT event_type, aggregate_type, aggregate_id, payload, tier, principal_type, principal_id
             FROM kernel_outbox
             WHERE aggregate_type = ?1 AND aggregate_id = ?2
             ORDER BY created_at, id",
        )
        .unwrap();
    stmt.query_map([aggregate_type, aggregate_id], |row| {
        let payload_raw: String = row.get(3)?;
        Ok(OutboxFact {
            event_type: row.get(0)?,
            aggregate_type: row.get(1)?,
            aggregate_id: row.get(2)?,
            payload: serde_json::from_str(&payload_raw).unwrap(),
            tier: row.get(4)?,
            principal_type: row.get(5)?,
            principal_id: row.get(6)?,
        })
    })
    .unwrap()
    .collect::<Result<Vec<_>, _>>()
    .unwrap()
}

fn install_outbox_blocker(db: &SqliteDatabase, event_type: &str, silently: bool) {
    let refusal = if silently { "RAISE(IGNORE)" } else { "RAISE(ABORT, 'outbox unavailable')" };
    db.conn()
        .unwrap()
        .execute_batch(&format!(
            "DROP TRIGGER IF EXISTS block_payment_fact;
             CREATE TRIGGER block_payment_fact BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = '{event_type}'
             BEGIN SELECT {refusal}; END;"
        ))
        .unwrap();
}

fn remove_outbox_blocker(db: &SqliteDatabase) {
    db.conn().unwrap().execute_batch("DROP TRIGGER IF EXISTS block_payment_fact").unwrap();
}

#[test]
fn sqlite_payment_and_method_lifecycle_emits_required_facts_and_rolls_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "pay-audit@example.com".into(),
            first_name: "Ada".into(),
            last_name: "Lovelace".into(),
            ..Default::default()
        })
        .unwrap();

    // 1. Payment completion rolls back on outbox refusal, then emits `payments.completed.v1`.
    let pay1 = db
        .payments()
        .create(CreatePayment {
            customer_id: Some(customer.id),
            payment_method: PaymentMethodType::CreditCard,
            amount: dec!(42.50),
            ..Default::default()
        })
        .unwrap();
    let pay1_id_str = pay1.id.to_string();

    for silently in [false, true] {
        install_outbox_blocker(&db, "payments.completed.v1", silently);
        assert!(db.payments().mark_completed(pay1.id).is_err());
        assert_eq!(
            db.payments().get(pay1.id).unwrap().unwrap().status,
            PaymentTransactionStatus::Pending
        );
        remove_outbox_blocker(&db);
    }

    let completed = db.payments().mark_completed(pay1.id).unwrap();
    assert_eq!(completed.status, PaymentTransactionStatus::Completed);
    let comp_facts: Vec<_> = load_facts(&db, "payment", &pay1_id_str)
        .into_iter()
        .filter(|f| f.event_type == "payments.completed.v1")
        .collect();
    assert_eq!(comp_facts.len(), 1);
    assert_eq!(comp_facts[0].aggregate_type, "payment");
    assert_eq!(comp_facts[0].aggregate_id, pay1_id_str);
    assert_eq!(comp_facts[0].tier, "recorded");
    assert_eq!(comp_facts[0].principal_type, None);
    assert_eq!(comp_facts[0].principal_id, None);
    assert_eq!(comp_facts[0].payload["amount"], "42.50");

    // 2. Payment failure rolls back on refusal, then emits PII-free `payment.failed`.
    let pay2 = db
        .payments()
        .create(CreatePayment {
            customer_id: Some(customer.id),
            payment_method: PaymentMethodType::CreditCard,
            amount: dec!(19.99),
            ..Default::default()
        })
        .unwrap();
    let pay2_id_str = pay2.id.to_string();

    install_outbox_blocker(&db, "payment.failed", true);
    assert!(
        db.payments()
            .mark_failed(pay2.id, "Sensitive issuer message for Ada", Some("do_not_honor"))
            .is_err()
    );
    assert_eq!(
        db.payments().get(pay2.id).unwrap().unwrap().status,
        PaymentTransactionStatus::Pending
    );
    remove_outbox_blocker(&db);

    let failed = db
        .payments()
        .mark_failed(pay2.id, "Sensitive issuer message for Ada", Some("do_not_honor"))
        .unwrap();
    assert_eq!(failed.status, PaymentTransactionStatus::Failed);
    let fail_facts: Vec<_> = load_facts(&db, "payment", &pay2_id_str)
        .into_iter()
        .filter(|f| f.event_type == "payment.failed")
        .collect();
    assert_eq!(fail_facts.len(), 1);
    assert_eq!(fail_facts[0].payload["failure_code"], "do_not_honor");
    assert!(!fail_facts[0].payload.to_string().contains("Sensitive issuer message"));

    // 3. Payment update & atomic batch delete roll back on refusal, then emit `payment.updated` / `payment.deleted`.
    let pay3 = db
        .payments()
        .create(CreatePayment {
            customer_id: Some(customer.id),
            payment_method: PaymentMethodType::CreditCard,
            amount: dec!(15.00),
            ..Default::default()
        })
        .unwrap();
    let pay3_id_str = pay3.id.to_string();

    install_outbox_blocker(&db, "payment.updated", true);
    assert!(
        db.payments()
            .update(
                pay3.id,
                UpdatePayment {
                    status: Some(PaymentTransactionStatus::Processing),
                    metadata: Some("secret-card-meta".into()),
                    ..Default::default()
                },
            )
            .is_err()
    );
    assert_eq!(
        db.payments().get(pay3.id).unwrap().unwrap().status,
        PaymentTransactionStatus::Pending
    );
    remove_outbox_blocker(&db);

    db.payments()
        .update(
            pay3.id,
            UpdatePayment {
                status: Some(PaymentTransactionStatus::Processing),
                metadata: Some("secret-card-meta".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let upd_facts: Vec<_> = load_facts(&db, "payment", &pay3_id_str)
        .into_iter()
        .filter(|f| f.event_type == "payment.updated")
        .collect();
    assert_eq!(upd_facts.len(), 1);
    assert_eq!(upd_facts[0].payload["previous_status"], "pending");
    assert_eq!(upd_facts[0].payload["status"], "processing");
    assert!(!upd_facts[0].payload.to_string().contains("secret-card-meta"));

    install_outbox_blocker(&db, "payment.deleted", true);
    assert!(db.payments().delete_batch_atomic(vec![pay3.id]).is_err());
    assert!(db.payments().get(pay3.id).unwrap().is_some());
    remove_outbox_blocker(&db);

    db.payments().delete_batch_atomic(vec![pay3.id]).unwrap();
    assert!(db.payments().get(pay3.id).unwrap().is_none());
    assert_eq!(
        load_facts(&db, "payment", &pay3_id_str)
            .into_iter()
            .filter(|f| f.event_type == "payment.deleted")
            .count(),
        1
    );

    // 4. Customer payment methods: create, set default, delete emit PII-free facts and roll back on refusal.
    let make_pm = |is_default: bool| CreatePaymentMethod {
        customer_id: customer.id,
        method_type: PaymentMethodType::CreditCard,
        is_default: Some(is_default),
        card_brand: Some(CardBrand::Visa),
        card_last4: Some("4242".into()),
        card_exp_month: Some(12),
        card_exp_year: Some(2030),
        cardholder_name: Some("Ada Lovelace Private".into()),
        bank_name: None,
        account_last4: None,
        external_id: None,
        billing_address: Some("123 Secret Lane".into()),
        blockchain_network: None,
        stablecoin_type: None,
        wallet_address: None,
    };
    install_outbox_blocker(&db, "payment_method.created", true);
    assert!(db.payments().create_payment_method(make_pm(true)).is_err());
    assert!(db.payments().get_payment_methods(customer.id).unwrap().is_empty());
    remove_outbox_blocker(&db);

    let pm1 = db.payments().create_payment_method(make_pm(true)).unwrap();
    let pm2 = db.payments().create_payment_method(make_pm(false)).unwrap();
    let pm1_facts = load_facts(&db, "payment_method", &pm1.id.to_string());
    assert_eq!(pm1_facts.len(), 1);
    assert_eq!(pm1_facts[0].event_type, "payment_method.created");
    assert!(!pm1_facts[0].payload.to_string().contains("4242"));
    assert!(!pm1_facts[0].payload.to_string().contains("Secret Lane"));

    install_outbox_blocker(&db, "payment_method.default_changed", true);
    assert!(db.payments().set_default_payment_method(customer.id, pm2.id).is_err());
    let methods = db.payments().get_payment_methods(customer.id).unwrap();
    assert!(methods.iter().find(|m| m.id == pm1.id).unwrap().is_default);
    remove_outbox_blocker(&db);

    db.payments().set_default_payment_method(customer.id, pm2.id).unwrap();
    assert!(
        load_facts(&db, "payment_method", &pm2.id.to_string())
            .iter()
            .any(|f| f.event_type == "payment_method.default_changed")
    );

    install_outbox_blocker(&db, "payment_method.deleted", true);
    assert!(db.payments().delete_payment_method(pm1.id).is_err());
    assert_eq!(db.payments().get_payment_methods(customer.id).unwrap().len(), 2);
    remove_outbox_blocker(&db);

    db.payments().delete_payment_method(pm1.id).unwrap();
    assert_eq!(db.payments().get_payment_methods(customer.id).unwrap().len(), 1);
    // Repeat delete is a no-op emitting no duplicate fact.
    db.payments().delete_payment_method(pm1.id).unwrap();
    assert_eq!(
        load_facts(&db, "payment_method", &pm1.id.to_string())
            .into_iter()
            .filter(|f| f.event_type == "payment_method.deleted")
            .count(),
        1
    );
}
