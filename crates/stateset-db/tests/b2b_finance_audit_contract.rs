//! Behavioral mutation-evidence contracts for the complete B2B & Finance Suite:
//! accounts payable, accounts receivable, credit management, fixed assets,
//! B2B companies/contacts, payment obligations, prepayments, vendor credits,
//! and vendor returns.
#![cfg(feature = "sqlite")]

use chrono::{NaiveDate, Utc};
use rust_decimal_macros::dec;
use stateset_core::{
    AccountsPayableRepository, AccountsReceivableRepository, ApplyCreditMemo, ApplyPrepayment,
    ApplyVendorCredit, CompanyRepository, CreateBill, CreateBillItem, CreateBillPayment,
    CreateCollectionActivity, CreateCompany, CreateContact, CreateCreditAccount, CreateCreditMemo,
    CreateCustomer, CreateFixedAsset, CreateInvoice, CreateInvoiceItem, CreatePaymentObligation,
    CreatePaymentRun, CreatePrepayment, CreateVendorCredit, CreateWriteOff, CreditHoldType,
    CreditMemoReason, CreditRepository, CurrencyCode, CustomerRepository, DepreciationMethod,
    DunningLetterType, FixedAssetCategory, FixedAssetRepository, InvoiceRepository,
    PaymentAllocationInput, PaymentMethodAP, PaymentObligationRepository, PaymentObligationStatus,
    PlaceCreditHold, PrepaymentRepository, PrepaymentTargetType, ReleaseCreditHold,
    ReviewCreditApplication, SubmitCreditApplication, UpdateBill, UpdateCompany,
    UpdateCreditAccount, UpdateFixedAsset, VendorCreditRepository, VendorCreditTargetType,
    WriteOffReason,
};
use stateset_db::{DatabaseConfig, SqliteDatabase};
use uuid::Uuid;

fn list_outbox_events(db: &SqliteDatabase) -> Vec<(String, String, String)> {
    let conn = db.pool().get().expect("conn");
    let mut stmt = conn
        .prepare("SELECT event_type, aggregate_id, payload FROM kernel_outbox ORDER BY id ASC")
        .expect("prepare");
    stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .expect("query")
        .collect::<std::result::Result<Vec<_>, _>>()
        .expect("collect")
}

fn install_abort_trigger(db: &SqliteDatabase) {
    let conn = db.pool().get().expect("conn");
    conn.execute_batch(
        "CREATE TRIGGER block_outbox_abort BEFORE INSERT ON kernel_outbox
         BEGIN
             SELECT RAISE(ABORT, 'injected outbox failure');
         END;",
    )
    .expect("abort trigger");
}

fn install_ignore_trigger(db: &SqliteDatabase) {
    let conn = db.pool().get().expect("conn");
    conn.execute_batch(
        "CREATE TRIGGER block_outbox_ignore BEFORE INSERT ON kernel_outbox
         BEGIN
             SELECT RAISE(IGNORE);
         END;",
    )
    .expect("ignore trigger");
}

fn drop_triggers(db: &SqliteDatabase) {
    let conn = db.pool().get().expect("conn");
    conn.execute_batch(
        "DROP TRIGGER IF EXISTS block_outbox_abort;
         DROP TRIGGER IF EXISTS block_outbox_ignore;",
    )
    .expect("drop triggers");
}

#[test]
fn b2b_finance_mutations_emit_facts_and_redact_sensitive_fields() {
    let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "buyer-b2b@example.com".into(),
            first_name: "Ada".into(),
            last_name: "Lovelace".into(),
            ..Default::default()
        })
        .expect("customer");

    // 1. Companies & Contacts (must redact email, phone, contact names)
    let company = db
        .companies()
        .create(CreateCompany {
            name: "Acme Wholesale".into(),
            reference: Some("ACME-01".into()),
            email: Some("secret-ap@acme.example".into()),
            phone: Some("+1-555-0199".into()),
            currency: Some(CurrencyCode::USD),
            payment_terms_days: Some(30),
            tags: vec!["vip-secret-tag".into()],
            metadata: serde_json::json!({"secret_meta": "do-not-leak"}),
        })
        .expect("company");
    db.companies()
        .update(company.id, UpdateCompany { payment_terms_days: Some(45), ..Default::default() })
        .expect("update company");
    db.companies()
        .create_contact(CreateContact {
            first_name: "SecretFirst".into(),
            last_name: Some("SecretLast".into()),
            email: Some("secret-contact@acme.example".into()),
            phone: Some("+1-555-0144".into()),
            title: Some("CFO".into()),
            company_ids: vec![company.id],
        })
        .expect("contact");
    db.companies().delete(company.id).expect("delete company");
    let count_after_first_delete = list_outbox_events(&db).len();
    db.companies().delete(company.id).expect("repeat delete no-op");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_first_delete,
        "repeat delete of missing company must emit no duplicate fact"
    );

    // 2. Payment Obligations + idempotent link_bill
    let supplier_id = Uuid::new_v4();
    let obl = db
        .payment_obligations()
        .create(CreatePaymentObligation {
            supplier_id,
            purchase_order_id: None,
            amount: dec!(500.00),
            currency: Some(CurrencyCode::USD),
            due_date: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            notes: Some("SECRET-OBLIGATION-NOTE".into()),
        })
        .expect("obligation");
    db.payment_obligations()
        .set_status(obl.id, PaymentObligationStatus::Scheduled)
        .expect("schedule");
    let linked_bill_id = Uuid::new_v4();
    db.payment_obligations().link_bill(obl.id, linked_bill_id).expect("link bill");
    let count_after_link = list_outbox_events(&db).len();
    db.payment_obligations().link_bill(obl.id, linked_bill_id).expect("idempotent link bill");
    assert_eq!(
        list_outbox_events(&db).len(),
        count_after_link,
        "idempotent re-link of same bill must emit no duplicate fact"
    );
    db.payment_obligations().record_payment(obl.id, dec!(100.00)).expect("pay obl");

    // 3. Accounts Payable (bill + payment + run; redacts bank_account & check_number)
    let bill = db
        .accounts_payable()
        .create_bill(CreateBill {
            created_by: None,
            bill_number: None,
            supplier_id,
            purchase_order_id: None,
            bill_date: None,
            due_date: Utc::now(),
            payment_terms: Some("NET30".into()),
            currency: Some(CurrencyCode::USD),
            reference_number: Some("SECRET-VENDOR-REF".into()),
            memo: Some("SECRET-BILL-MEMO".into()),
            items: vec![CreateBillItem {
                description: "Servers".into(),
                quantity: dec!(2),
                unit_price: dec!(250.00),
                ..Default::default()
            }],
        })
        .expect("bill");
    db.accounts_payable()
        .update_bill(
            bill.id,
            UpdateBill { memo: Some("SECRET-UPDATED-MEMO".into()), ..Default::default() },
        )
        .expect("update bill");
    let extra_item = db
        .accounts_payable()
        .add_bill_item(
            bill.id,
            CreateBillItem {
                description: "Cables".into(),
                quantity: dec!(1),
                unit_price: dec!(25.00),
                ..Default::default()
            },
        )
        .expect("add item");
    db.accounts_payable().remove_bill_item(extra_item.id).expect("remove item");
    db.accounts_payable().approve_bill(bill.id).expect("approve bill");
    db.accounts_payable().dispute_bill(bill.id).expect("dispute bill");
    db.accounts_payable().resolve_bill_dispute(bill.id).expect("resolve dispute");

    let ap_pay = db
        .accounts_payable()
        .create_payment(CreateBillPayment {
            supplier_id,
            payment_date: None,
            payment_method: PaymentMethodAP::Ach,
            amount: dec!(100.00),
            currency: Some(CurrencyCode::USD),
            reference_number: Some("SECRET-ACH-REF".into()),
            bank_account: Some("ROUTING-999999999-ACCT-8888".into()),
            check_number: Some("CHK-SECRET-42".into()),
            memo: Some("SECRET-PAY-MEMO".into()),
            allocations: vec![PaymentAllocationInput { bill_id: bill.id, amount: dec!(100.00) }],
        })
        .expect("ap payment");
    db.accounts_payable().clear_payment(ap_pay.id).expect("clear payment");
    db.accounts_payable().void_payment(ap_pay.id).expect("void payment");

    let run = db
        .accounts_payable()
        .create_payment_run(CreatePaymentRun {
            payment_date: Utc::now(),
            payment_method: PaymentMethodAP::Wire,
            bill_ids: vec![bill.id],
            notes: Some("SECRET-RUN-NOTES".into()),
            created_by: Some("creator@example.com".into()),
        })
        .expect("run");
    db.accounts_payable().approve_payment_run(run.id, "approver@example.com").expect("approve run");
    db.accounts_payable().cancel_payment_run(run.id).expect("cancel run");

    // 4. Prepayments & Vendor Credits
    let prep = db
        .prepayments()
        .create(CreatePrepayment {
            supplier_id,
            amount: dec!(150.00),
            currency: Some(CurrencyCode::USD),
            method: Some("wire".into()),
            reference: Some("SECRET-WIRE-REF".into()),
            memo: Some("SECRET-PREPAY-MEMO".into()),
        })
        .expect("prepayment");
    db.prepayments()
        .apply(
            prep.id,
            ApplyPrepayment {
                target_type: PrepaymentTargetType::Bill,
                target_id: bill.id,
                amount: dec!(50.00),
            },
        )
        .expect("apply prep");
    let prep_apps = db.prepayments().list_applications(prep.id).expect("apps");
    db.prepayments().reverse_application(prep.id, prep_apps[0].id).expect("reverse prep");
    db.prepayments().refund(prep.id).expect("refund prep");

    let vc = db
        .vendor_credits()
        .create(CreateVendorCredit {
            supplier_id,
            vendor_return_id: None,
            amount: dec!(75.00),
            currency: Some(CurrencyCode::USD),
            memo: Some("SECRET-VC-MEMO".into()),
        })
        .expect("vendor credit");
    db.vendor_credits()
        .apply(
            vc.id,
            ApplyVendorCredit {
                target_type: VendorCreditTargetType::Bill,
                target_id: bill.id,
                amount: dec!(25.00),
            },
        )
        .expect("apply vc");
    let vc_apps = db.vendor_credits().list_applications(vc.id).expect("vc apps");
    db.vendor_credits().reverse_application(vc.id, vc_apps[0].id).expect("reverse vc");
    db.vendor_credits().cancel(vc.id).expect("cancel vc");

    // 5. Accounts Receivable (collection, dunning, write-off, credit memo)
    let inv = db
        .invoices()
        .create(CreateInvoice {
            customer_id: customer.id,
            items: vec![CreateInvoiceItem {
                description: "Consulting".into(),
                quantity: dec!(1),
                unit_price: dec!(200.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("invoice");
    db.invoices().send(inv.id).expect("send invoice");
    db.accounts_receivable()
        .log_collection_activity(CreateCollectionActivity {
            invoice_id: inv.id.into_uuid(),
            activity_type: stateset_core::CollectionActivityType::PhoneCall,
            notes: Some("SECRET-COLLECTION-CALL-NOTE".into()),
            contact_method: Some("phone-secret".into()),
            performed_by: Some("agent-secret-name".into()),
            ..Default::default()
        })
        .expect("log collection");
    db.accounts_receivable()
        .send_dunning_letter(inv.id, DunningLetterType::Reminder1, Some("collector-secret"))
        .expect("dunning");
    let cm = db
        .accounts_receivable()
        .create_credit_memo(CreateCreditMemo {
            customer_id: customer.id.into_uuid(),
            original_invoice_id: Some(inv.id.into_uuid()),
            reason: CreditMemoReason::PricingError,
            amount: dec!(50.00),
            notes: Some("SECRET-CM-NOTE".into()),
        })
        .expect("credit memo");
    db.accounts_receivable()
        .apply_credit_memo(ApplyCreditMemo {
            credit_memo_id: cm.id,
            invoice_id: inv.id.into_uuid(),
            amount: dec!(50.00),
        })
        .expect("apply cm");
    let wo = db
        .accounts_receivable()
        .create_write_off(CreateWriteOff {
            invoice_id: inv.id.into_uuid(),
            amount: dec!(150.00),
            reason: WriteOffReason::Uncollectible,
            notes: Some("SECRET-WO-NOTE".into()),
            approved_by: Some("cfo-secret".into()),
        })
        .expect("write off");
    db.accounts_receivable().reverse_write_off(wo.id).expect("reverse wo");

    // 6. Credit Management (redacts tax_id, bank_reference, trade_references)
    let acct = db
        .credit()
        .create_credit_account(CreateCreditAccount {
            customer_id: customer.id,
            credit_limit: dec!(1000.00),
            ..Default::default()
        })
        .expect("credit account");
    db.credit()
        .update_credit_account(
            acct.id,
            UpdateCreditAccount { notes: Some("SECRET-CREDIT-NOTES".into()), ..Default::default() },
        )
        .expect("update credit");
    let hold = db
        .credit()
        .place_hold(PlaceCreditHold {
            customer_id: customer.id,
            order_id: None,
            hold_type: CreditHoldType::Manual,
            hold_amount: dec!(100.00),
            reason: "SECRET-HOLD-REASON".into(),
            placed_by: Some("risk-officer-secret".into()),
        })
        .expect("hold");
    db.credit()
        .release_hold(ReleaseCreditHold {
            hold_id: hold.id,
            released_by: Some("manager-secret".into()),
            release_notes: Some("SECRET-RELEASE-NOTE".into()),
        })
        .expect("release hold");
    let app = db
        .credit()
        .submit_application(SubmitCreditApplication {
            customer_id: customer.id,
            requested_limit: dec!(2500.00),
            business_name: Some("SECRET-CORP-LLC".into()),
            tax_id: Some("EIN-99-8877665".into()),
            years_in_business: Some(5),
            annual_revenue: Some(dec!(5000000)),
            bank_reference: Some("BANK-ROUTING-SECRET".into()),
            trade_references: Some("TRADE-REF-SECRET".into()),
        })
        .expect("submit app");
    db.credit()
        .review_application(ReviewCreditApplication {
            application_id: app.id,
            status: stateset_core::CreditApplicationStatus::Denied,
            approved_limit: None,
            reviewed_by: "underwriter-secret".into(),
            decision_notes: Some("SECRET-UNDERWRITING-NOTE".into()),
        })
        .expect("review app");

    // 7. Fixed Assets
    let asset = db
        .fixed_assets()
        .create(CreateFixedAsset {
            asset_number: None,
            name: "CNC Mill".into(),
            description: Some("SECRET-ASSET-DESC".into()),
            category: FixedAssetCategory::Machinery,
            acquisition_date: NaiveDate::from_ymd_opt(2025, 1, 1).unwrap(),
            acquisition_cost: dec!(12000.00),
            salvage_value: dec!(0),
            useful_life_months: 12,
            depreciation_method: DepreciationMethod::StraightLine,
            in_service_date: None,
            location_id: None,
            asset_account_id: None,
            accumulated_depreciation_account_id: None,
            acquisition_offset_account_id: None,
            disposal_gain_loss_account_id: None,
            depreciation_expense_account_id: None,
            currency: Some(CurrencyCode::USD),
        })
        .expect("asset");
    db.fixed_assets()
        .update(
            asset.id,
            UpdateFixedAsset {
                description: Some("SECRET-ASSET-UPDATED".into()),
                ..Default::default()
            },
        )
        .expect("update asset");
    db.fixed_assets()
        .place_in_service(asset.id, NaiveDate::from_ymd_opt(2025, 1, 1).unwrap())
        .expect("in service");
    db.fixed_assets().generate_schedule(asset.id).expect("schedule");
    db.fixed_assets().post_depreciation(asset.id, 1).expect("depreciate");

    let events = list_outbox_events(&db);
    let event_types: Vec<&str> = events.iter().map(|(t, _, _)| t.as_str()).collect();
    for expected in [
        "company.created",
        "company.updated",
        "contact.created",
        "company.deleted",
        "payment_obligation.created",
        "payment_obligation.status_changed",
        "payment_obligation.bill_linked",
        "payment_obligation.payment_recorded",
        "bill.created",
        "bill.updated",
        "bill.item_added",
        "bill.item_removed",
        "bill.approved",
        "bill.disputed",
        "bill.dispute_resolved",
        "ap_payment.created",
        "ap_payment.cleared",
        "ap_payment.voided",
        "ap_payment_run.created",
        "ap_payment_run.approved",
        "ap_payment_run.cancelled",
        "prepayment.created",
        "prepayment.applied",
        "prepayment.application_reversed",
        "prepayment.refunded",
        "vendor_credit.created",
        "vendor_credit.applied",
        "vendor_credit.application_reversed",
        "vendor_credit.cancelled",
        "ar_collection.activity_logged",
        "ar_dunning.letter_sent",
        "ar_credit_memo.created",
        "ar_credit_memo.applied",
        "ar_write_off.created",
        "ar_write_off.reversed",
        "credit_account.created",
        "credit_account.updated",
        "credit_hold.placed",
        "credit_hold.released",
        "credit_application.submitted",
        "credit_application.reviewed",
        "fixed_asset.created",
        "fixed_asset.updated",
        "fixed_asset.status_changed",
        "fixed_asset.schedule_generated",
        "fixed_asset.depreciation_posted",
    ] {
        assert!(
            event_types.contains(&expected),
            "expected outbox fact '{expected}', got: {event_types:?}"
        );
    }

    let joined_payloads: String =
        events.iter().map(|(_, _, p)| p.as_str()).collect::<Vec<_>>().join("\n");
    for secret in [
        "secret-ap@acme.example",
        "+1-555-0199",
        "do-not-leak",
        "SecretFirst",
        "SecretLast",
        "secret-contact@acme.example",
        "SECRET-OBLIGATION-NOTE",
        "SECRET-VENDOR-REF",
        "SECRET-BILL-MEMO",
        "ROUTING-999999999-ACCT-8888",
        "CHK-SECRET-42",
        "SECRET-PAY-MEMO",
        "SECRET-RUN-NOTES",
        "SECRET-WIRE-REF",
        "SECRET-PREPAY-MEMO",
        "SECRET-VC-MEMO",
        "SECRET-COLLECTION-CALL-NOTE",
        "agent-secret-name",
        "collector-secret",
        "SECRET-CM-NOTE",
        "SECRET-WO-NOTE",
        "cfo-secret",
        "SECRET-CREDIT-NOTES",
        "SECRET-HOLD-REASON",
        "risk-officer-secret",
        "manager-secret",
        "SECRET-RELEASE-NOTE",
        "SECRET-CORP-LLC",
        "EIN-99-8877665",
        "BANK-ROUTING-SECRET",
        "TRADE-REF-SECRET",
        "underwriter-secret",
        "SECRET-UNDERWRITING-NOTE",
        "SECRET-ASSET-DESC",
        "SECRET-ASSET-UPDATED",
    ] {
        assert!(
            !joined_payloads.contains(secret),
            "sensitive field '{secret}' leaked into kernel_outbox payloads"
        );
    }
}

#[test]
fn b2b_finance_writes_roll_back_on_abort_and_silent_ignore_outbox_triggers() {
    let db = SqliteDatabase::new(&DatabaseConfig::in_memory()).expect("db");
    let supplier_id = Uuid::new_v4();

    // Test both explicit RAISE(ABORT) and silent RAISE(IGNORE)
    for use_ignore in [false, true] {
        if use_ignore {
            install_ignore_trigger(&db);
        } else {
            install_abort_trigger(&db);
        }

        let before_events = list_outbox_events(&db).len();

        assert!(
            db.companies()
                .create(CreateCompany {
                    name: "Rolled Back Co".into(),
                    reference: None,
                    email: None,
                    phone: None,
                    currency: Some(CurrencyCode::USD),
                    payment_terms_days: Some(30),
                    tags: vec![],
                    metadata: serde_json::Value::Null,
                })
                .is_err()
        );
        assert!(db.companies().list(Default::default()).expect("list").is_empty());

        assert!(
            db.accounts_payable()
                .create_bill(CreateBill {
                    created_by: None,
                    bill_number: None,
                    supplier_id,
                    purchase_order_id: None,
                    bill_date: None,
                    due_date: Utc::now(),
                    payment_terms: None,
                    currency: Some(CurrencyCode::USD),
                    reference_number: None,
                    memo: None,
                    items: vec![CreateBillItem {
                        description: "Rolled back item".into(),
                        quantity: dec!(1),
                        unit_price: dec!(100.00),
                        ..Default::default()
                    }],
                })
                .is_err()
        );
        assert!(db.accounts_payable().list_bills(Default::default()).expect("bills").is_empty());

        assert!(
            db.prepayments()
                .create(CreatePrepayment {
                    supplier_id,
                    amount: dec!(200.00),
                    currency: Some(CurrencyCode::USD),
                    method: None,
                    reference: None,
                    memo: None,
                })
                .is_err()
        );
        assert!(db.prepayments().list(Default::default()).expect("prepayments").is_empty());

        assert!(
            db.fixed_assets()
                .create(CreateFixedAsset {
                    asset_number: None,
                    name: "Rolled back asset".into(),
                    description: None,
                    category: FixedAssetCategory::Equipment,
                    acquisition_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                    acquisition_cost: dec!(5000.00),
                    salvage_value: dec!(0),
                    useful_life_months: 24,
                    depreciation_method: DepreciationMethod::StraightLine,
                    in_service_date: None,
                    location_id: None,
                    asset_account_id: None,
                    accumulated_depreciation_account_id: None,
                    acquisition_offset_account_id: None,
                    disposal_gain_loss_account_id: None,
                    depreciation_expense_account_id: None,
                    currency: Some(CurrencyCode::USD),
                })
                .is_err()
        );
        assert!(db.fixed_assets().list(Default::default()).expect("assets").is_empty());

        assert_eq!(
            list_outbox_events(&db).len(),
            before_events,
            "failed mutations must leave kernel_outbox unchanged"
        );
        drop_triggers(&db);
    }

    // Retry cleanly after removing triggers
    let company = db
        .companies()
        .create(CreateCompany {
            name: "Recovered Co".into(),
            reference: None,
            email: None,
            phone: None,
            currency: Some(CurrencyCode::USD),
            payment_terms_days: Some(15),
            tags: vec![],
            metadata: serde_json::Value::Null,
        })
        .expect("retry company");
    assert_eq!(company.name, "Recovered Co");
    assert_eq!(list_outbox_events(&db).len(), 1);
}
