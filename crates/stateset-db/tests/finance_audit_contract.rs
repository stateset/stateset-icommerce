//! Transactional mutation-evidence contracts for core finance & B2B billing
//! (General Ledger accounts/periods/entries/reversals/auto-posting & Invoices).
//!
//! Verifies that every write path emits PII-free `kernel_outbox` facts inside
//! the same transaction as the domain mutation and rolls back cleanly under
//! both explicit abort errors and silent `RAISE(IGNORE)` trigger suppression.
#![cfg(feature = "sqlite")]

use chrono::NaiveDate;
use rust_decimal_macros::dec;
use serde_json::Value;
use stateset_core::{
    AccountType, CreateAutoPostingConfig, CreateCustomer, CreateGlAccount, CreateGlPeriod,
    CreateInvoice, CreateInvoiceItem, CreateJournalEntry, CreateJournalEntryLine, CurrencyCode,
    CustomerRepository, GeneralLedgerRepository, InvoiceRepository, InvoiceStatus,
    RecordInvoicePayment, UpdateGlAccount, UpdateInvoice,
};
use stateset_db::SqliteDatabase;
use uuid::Uuid;

#[derive(Debug)]
struct OutboxFact {
    event_type: String,
    payload: Value,
    tier: String,
}

fn load_facts(db: &SqliteDatabase, aggregate_type: &str, aggregate_id: &str) -> Vec<OutboxFact> {
    let conn = db.conn().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT event_type, payload, tier
             FROM kernel_outbox
             WHERE aggregate_type = ?1 AND aggregate_id = ?2
             ORDER BY created_at, id",
        )
        .unwrap();
    stmt.query_map([aggregate_type, aggregate_id], |row| {
        let payload_raw: String = row.get(1)?;
        Ok(OutboxFact {
            event_type: row.get(0)?,
            payload: serde_json::from_str(&payload_raw).unwrap(),
            tier: row.get(2)?,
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
            "DROP TRIGGER IF EXISTS block_finance_fact;
             CREATE TRIGGER block_finance_fact BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = '{event_type}'
             BEGIN SELECT {refusal}; END;"
        ))
        .unwrap();
}

fn remove_outbox_blocker(db: &SqliteDatabase) {
    db.conn().unwrap().execute_batch("DROP TRIGGER IF EXISTS block_finance_fact").unwrap();
}

#[test]
fn sqlite_general_ledger_lifecycle_emits_facts_and_rolls_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();
    let gl = db.general_ledger();

    // 1. Account create blocked (ABORT + RAISE(IGNORE)) -> rollback leaves no account
    for silently in [false, true] {
        install_outbox_blocker(&db, "ledger.account_created.v1", silently);
        let err = gl.create_account(CreateGlAccount {
            account_number: "1000".into(),
            name: "Cash".into(),
            description: None,
            account_type: AccountType::Asset,
            account_sub_type: None,
            parent_account_id: None,
            is_header: Some(false),
            is_posting: Some(true),
            currency: Some(CurrencyCode::USD),
        });
        assert!(err.is_err(), "create_account must roll back (silently={silently})");
        remove_outbox_blocker(&db);
        assert!(gl.get_account_by_number("1000").unwrap().is_none());
    }

    // Create accounts needed for journal entries + auto-posting config
    let mk_acct = |num: &str, name: &str, kind: AccountType| {
        gl.create_account(CreateGlAccount {
            account_number: num.into(),
            name: name.into(),
            description: None,
            account_type: kind,
            account_sub_type: None,
            parent_account_id: None,
            is_header: Some(false),
            is_posting: Some(true),
            currency: Some(CurrencyCode::USD),
        })
        .unwrap()
    };
    let cash = mk_acct("1000", "Cash", AccountType::Asset);
    let ar = mk_acct("1200", "Accounts Receivable", AccountType::Asset);
    let inv = mk_acct("1300", "Inventory", AccountType::Asset);
    let ap = mk_acct("2000", "Accounts Payable", AccountType::Liability);
    let rev = mk_acct("4000", "Sales Revenue", AccountType::Revenue);
    let cogs = mk_acct("5000", "COGS", AccountType::Expense);
    let temp = mk_acct("9999", "Temporary Account", AccountType::Expense);

    gl.update_account(
        temp.id,
        UpdateGlAccount { name: Some("Temporary Renamed".into()), ..Default::default() },
    )
    .unwrap();
    gl.delete_account(temp.id).unwrap();

    let temp_facts = load_facts(&db, "gl_account", &temp.id.to_string());
    assert_eq!(
        temp_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["ledger.account_created.v1", "ledger.account_updated.v1", "ledger.account_deleted.v1"]
    );

    // 2. Period lifecycle: create -> open -> close -> reopen -> close -> lock
    let period = gl
        .create_period(CreateGlPeriod {
            period_name: "2026-Q1".into(),
            fiscal_year: 2026,
            period_number: 1,
            start_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            end_date: NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
        })
        .unwrap();
    gl.open_period(period.id).unwrap();

    // 3. Auto-posting config
    let cfg = gl
        .set_auto_posting_config(CreateAutoPostingConfig {
            config_name: "default".into(),
            cash_account_id: cash.id,
            accounts_receivable_account_id: ar.id,
            inventory_account_id: inv.id,
            accounts_payable_account_id: ap.id,
            unearned_revenue_account_id: None,
            sales_revenue_account_id: rev.id,
            shipping_revenue_account_id: None,
            sales_tax_payable_account_id: None,
            goods_received_not_invoiced_account_id: None,
            inventory_adjustment_account_id: None,
            work_in_progress_account_id: None,
            cogs_account_id: cogs.id,
            bad_debt_expense_account_id: None,
            fx_gain_loss_account_id: None,
            auto_post_depreciation: false,
            auto_post_revenue_recognition: false,
        })
        .unwrap();
    let cfg_facts = load_facts(&db, "gl_auto_posting_config", &cfg.id.to_string());
    assert_eq!(
        cfg_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["ledger.auto_posting_config_updated.v1"]
    );

    // 4. Draft journal entry -> post -> reverse
    let entry = gl
        .create_journal_entry(CreateJournalEntry {
            entry_date: NaiveDate::from_ymd_opt(2026, 2, 15).unwrap(),
            entry_type: None,
            description: "Manual sale".into(),
            lines: vec![
                CreateJournalEntryLine {
                    account_id: cash.id,
                    description: Some("Cash received".into()),
                    debit_amount: dec!(250.00),
                    credit_amount: dec!(0),
                    reference_type: None,
                    reference_id: None,
                },
                CreateJournalEntryLine {
                    account_id: rev.id,
                    description: Some("Revenue".into()),
                    debit_amount: dec!(0),
                    credit_amount: dec!(250.00),
                    reference_type: None,
                    reference_id: None,
                },
            ],
            source_document_type: None,
            source_document_id: None,
            auto_post: Some(false),
            fx: None,
        })
        .unwrap();
    gl.post_journal_entry(entry.id, "controller").unwrap();

    // Reverse blocked -> rolls back both reversing entry and status update
    install_outbox_blocker(&db, "ledger.journal_entry_reversed.v1", false);
    assert!(
        gl.reverse_journal_entry(entry.id, NaiveDate::from_ymd_opt(2026, 2, 16).unwrap()).is_err()
    );
    remove_outbox_blocker(&db);

    let reversal =
        gl.reverse_journal_entry(entry.id, NaiveDate::from_ymd_opt(2026, 2, 16).unwrap()).unwrap();
    assert_eq!(reversal.reversed_entry_id, Some(entry.id));

    let entry_facts = load_facts(&db, "journal_entry", &entry.id.to_string());
    assert_eq!(
        entry_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec![
            "ledger.journal_entry_created.v1",
            "ledger.journal_entry_posted.v1",
            "ledger.journal_entry_reversed.v1",
        ]
    );

    // Period close -> reopen -> close -> lock
    gl.close_period(period.id, "controller").unwrap();
    gl.reopen_period(period.id).unwrap();
    gl.close_period(period.id, "controller").unwrap();
    gl.lock_period(period.id, "cfo").unwrap();

    let period_facts = load_facts(&db, "gl_period", &period.id.to_string());
    assert_eq!(
        period_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec![
            "ledger.period_created.v1",
            "ledger.period_status_changed.v1",
            "ledger.period_status_changed.v1",
            "ledger.period_status_changed.v1",
            "ledger.period_status_changed.v1",
            "ledger.period_status_changed.v1",
        ]
    );
}

#[test]
fn sqlite_invoice_lifecycle_emits_pii_free_facts_and_rolls_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "billing-secret@example.com".into(),
            first_name: "Grace".into(),
            last_name: "Hopper".into(),
            ..Default::default()
        })
        .unwrap();

    let make_invoice = || CreateInvoice {
        customer_id: customer.id,
        order_id: None,
        invoice_type: None,
        invoice_date: None,
        due_date: None,
        days_until_due: Some(30),
        payment_terms: Some("NET30".into()),
        currency: Some(CurrencyCode::USD),
        billing_name: Some("Grace Hopper Confidential".into()),
        billing_email: Some("billing-secret@example.com".into()),
        billing_address: Some("100 Navy Yard Private".into()),
        billing_city: Some("Washington".into()),
        billing_state: Some("DC".into()),
        billing_postal_code: Some("20001".into()),
        billing_country: Some("US".into()),
        discount_amount: None,
        discount_percent: None,
        tax_amount: Some(dec!(10.00)),
        tax_rate: None,
        shipping_amount: None,
        po_number: Some("PO-123".into()),
        notes: Some("Internal credit note".into()),
        terms: None,
        footer: None,
        items: vec![CreateInvoiceItem {
            description: "Compiler License".into(),
            quantity: dec!(2),
            unit_price: dec!(50.00),
            ..Default::default()
        }],
    };

    // 1. Create rollback under ABORT & silent RAISE(IGNORE)
    for silently in [false, true] {
        install_outbox_blocker(&db, "invoice.created", silently);
        assert!(db.invoices().create(make_invoice()).is_err());
        remove_outbox_blocker(&db);
        assert!(db.invoices().for_customer(customer.id).unwrap().is_empty());
    }

    // 2. Create, add/update/remove item, update, send, mark_viewed, record_payment (including idempotent retry!)
    let inv = db.invoices().create(make_invoice()).unwrap();
    let extra = db
        .invoices()
        .add_item(
            inv.id,
            CreateInvoiceItem {
                sku: Some("SVC-01".into()),
                description: "Onboarding".into(),
                quantity: dec!(1),
                unit_price: dec!(25.00),
                ..Default::default()
            },
        )
        .unwrap();
    db.invoices()
        .update_item(
            extra.id,
            CreateInvoiceItem {
                sku: Some("SVC-01".into()),
                description: "Onboarding Updated".into(),
                quantity: dec!(2),
                unit_price: dec!(25.00),
                ..Default::default()
            },
        )
        .unwrap();
    db.invoices().remove_item(extra.id).unwrap();
    db.invoices()
        .update(
            inv.id,
            UpdateInvoice {
                billing_email: Some("updated-secret@example.com".into()),
                tax_amount: Some(dec!(12.00)),
                ..Default::default()
            },
        )
        .unwrap();
    db.invoices().send(inv.id).unwrap();
    db.invoices().mark_viewed(inv.id).unwrap();

    // Payment rollback check
    let payment_id = Uuid::new_v4();
    install_outbox_blocker(&db, "invoice.payment_recorded", false);
    assert!(
        db.invoices()
            .record_payment(
                inv.id,
                RecordInvoicePayment {
                    amount: dec!(50.00),
                    payment_id: Some(payment_id),
                    ..Default::default()
                },
            )
            .is_err()
    );
    remove_outbox_blocker(&db);
    assert_eq!(db.invoices().get(inv.id).unwrap().unwrap().amount_paid, dec!(0));

    let paid = db
        .invoices()
        .record_payment(
            inv.id,
            RecordInvoicePayment {
                amount: dec!(112.00),
                payment_id: Some(payment_id),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(paid.status, InvoiceStatus::Paid);

    // Idempotent retry must NOT emit a duplicate payment_recorded fact
    let replay = db
        .invoices()
        .record_payment(
            inv.id,
            RecordInvoicePayment {
                amount: dec!(112.00),
                payment_id: Some(payment_id),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(replay.status, InvoiceStatus::Paid);

    let facts = load_facts(&db, "invoice", &inv.id.to_string());
    assert_eq!(
        facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec![
            "invoice.created",
            "invoice.item_added",
            "invoice.item_updated",
            "invoice.item_removed",
            "invoice.updated",
            "invoice.status_changed",
            "invoice.viewed",
            "invoice.payment_recorded",
        ]
    );
    for fact in &facts {
        assert_eq!(fact.tier, "recorded");
        let serialized = fact.payload.to_string();
        assert!(!serialized.contains("Grace Hopper Confidential"), "billing_name leaked");
        assert!(!serialized.contains("billing-secret@example.com"), "billing_email leaked");
        assert!(!serialized.contains("updated-secret@example.com"), "billing_email leaked");
        assert!(!serialized.contains("100 Navy Yard Private"), "billing_address leaked");
        assert!(!serialized.contains("Internal credit note"), "notes leaked");
    }

    // 3. Batch atomic create, update, delete + single draft delete
    let batch = db.invoices().create_batch_atomic(vec![make_invoice(), make_invoice()]).unwrap();
    assert_eq!(batch.len(), 2);
    db.invoices()
        .update_batch_atomic(vec![(
            batch[0].id,
            UpdateInvoice { notes: Some("Batch secret".into()), ..Default::default() },
        )])
        .unwrap();

    install_outbox_blocker(&db, "invoice.deleted", true);
    assert!(db.invoices().delete_batch_atomic(vec![batch[0].id, batch[1].id]).is_err());
    remove_outbox_blocker(&db);
    assert!(db.invoices().get(batch[0].id).unwrap().is_some());

    db.invoices().delete_batch_atomic(vec![batch[0].id, batch[1].id]).unwrap();
    assert!(db.invoices().get(batch[0].id).unwrap().is_none());
    let b0_facts = load_facts(&db, "invoice", &batch[0].id.to_string());
    assert_eq!(
        b0_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["invoice.created", "invoice.updated", "invoice.deleted"]
    );
}
