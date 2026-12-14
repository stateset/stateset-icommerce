#![cfg(feature = "sqlite")]
//! Kernel executor economic money-binding proofs for ERP finance & value commands.
//!
//! Every monetary command listed in `supports_observed_money_binding` must:
//! 1. Reject a mismatched declared `EconomicCommitment` (amount or currency) and
//!    roll back its savepoint so no domain row is persisted.
//! 2. Validate both money binding and budget availability in `Preview` mode
//!    without persisting domain rows or debiting the budget.
//! 3. Atomically commit the domain row, budget debit, outbox event, and receipt
//!    in `Apply` mode.
//! 4. Reject when the budget would be exceeded and roll back the savepoint.

use chrono::{Duration, Utc};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use stateset_core::{
    AccountsPayableRepository, CommandEnvelope, CreateBill, CreateBillItem, CreateCustomer,
    CreateGiftCard, CreateInvoice, CreateInvoiceItem, CreateStoreCredit, CreateSupplier,
    CurrencyCode, CustomerRepository, EconomicBudget, EconomicCommitment, ExecutionMode,
    ExecutionStatus, GiftCardRepository, InvoiceRepository, KernelCommandPolicy, KernelPolicy,
    KernelPrincipal, Money, PrincipalKind, PurchaseOrderRepository, StoreCreditReason,
    StoreCreditRepository,
};
use stateset_db::SqliteDatabase;

fn finance_money_policy() -> KernelPolicy {
    KernelPolicy::new("finance-money-policy-1")
        .allow(
            "gift_cards.create",
            KernelCommandPolicy::requiring(["gift_cards.create"])
                .with_max_amount(Money::new(dec!(200.00), CurrencyCode::USD))
                .with_budget(),
        )
        .allow(
            "store_credits.create",
            KernelCommandPolicy::requiring(["store_credits.create"])
                .with_max_amount(Money::new(dec!(200.00), CurrencyCode::USD))
                .with_budget(),
        )
        .allow(
            "ap.bill.create",
            KernelCommandPolicy::requiring(["ap.bill.create"])
                .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
                .with_budget(),
        )
        .allow(
            "invoices.create",
            KernelCommandPolicy::requiring(["invoices.create"])
                .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
                .with_budget(),
        )
}

fn principal(capability: &str) -> KernelPrincipal {
    KernelPrincipal {
        id: "agent:finance-bot".into(),
        kind: PrincipalKind::Agent,
        tenant_id: Some("tenant:1".into()),
        delegated_by: Some("user:cfo".into()),
        capabilities: vec![capability.into()],
    }
}

fn envelope<C>(
    command_type: &str,
    key: &str,
    mode: ExecutionMode,
    payload: C,
    commitment: Option<EconomicCommitment>,
) -> CommandEnvelope<C> {
    let mut cmd = CommandEnvelope::preview(command_type, key, principal(command_type), payload);
    cmd.store_id = Some("store:1".into());
    cmd.policy_version = Some("finance-money-policy-1".into());
    cmd.mode = mode;
    cmd.commitment = commitment;
    cmd
}

fn money_commitment(
    budget_id: &str,
    amount: Decimal,
    currency: CurrencyCode,
) -> Option<EconomicCommitment> {
    Some(EconomicCommitment {
        budget_id: Some(budget_id.into()),
        amount: Some(Money::new(amount, currency).to_wire()),
        asset_amount: None,
        counterparty_id: None,
        quantity: None,
        evidence: vec![],
    })
}

fn provision_budget(
    db: &SqliteDatabase,
    executor: &stateset_db::sqlite::SqliteKernelExecutor,
    id: &str,
    limit: Decimal,
) {
    let _ = db;
    let now = Utc::now();
    let budget = EconomicBudget::new(
        id,
        "agent:finance-bot",
        Money::new(limit, CurrencyCode::USD),
        now - Duration::minutes(1),
        now + Duration::days(1),
    )
    .for_scope("tenant:1", "store:1");
    executor.provision_economic_budget(&budget).expect("provision budget");
}

#[test]
fn gift_card_create_enforces_observed_money_binding_and_budget() {
    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let executor = db.kernel_executor(finance_money_policy());
    provision_budget(&db, &executor, "budget:gc-1", dec!(100.00));

    let payload = CreateGiftCard {
        code: None,
        initial_balance: dec!(60.00),
        currency: CurrencyCode::USD,
        recipient_email: None,
        sender_name: None,
        message: None,
        expires_at: None,
    };

    // 1. Under-declared commitment must reject and roll back the gift card.
    let mismatch = executor
        .execute_create_gift_card(&envelope(
            "gift_cards.create",
            "gc-mismatch-1",
            ExecutionMode::Apply,
            payload.clone(),
            money_commitment("budget:gc-1", dec!(10.00), CurrencyCode::USD),
        ))
        .expect("execute mismatch");
    assert_eq!(mismatch.status, ExecutionStatus::Rejected);
    assert_eq!(mismatch.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.gift_cards().list(Default::default()).expect("list").is_empty());

    // 2. Preview with exact commitment succeeds without persisting or debiting budget.
    let preview = executor
        .execute_create_gift_card(&envelope(
            "gift_cards.create",
            "gc-preview-1",
            ExecutionMode::Preview,
            payload.clone(),
            money_commitment("budget:gc-1", dec!(60.00), CurrencyCode::USD),
        ))
        .expect("execute preview");
    assert_eq!(preview.status, ExecutionStatus::Previewed);
    assert!(db.gift_cards().list(Default::default()).expect("list").is_empty());

    // 3. Apply with exact commitment persists gift card and debits $60 of $100 budget.
    let applied = executor
        .execute_create_gift_card(&envelope(
            "gift_cards.create",
            "gc-apply-1",
            ExecutionMode::Apply,
            payload.clone(),
            money_commitment("budget:gc-1", dec!(60.00), CurrencyCode::USD),
        ))
        .expect("execute apply");
    assert_eq!(applied.status, ExecutionStatus::Succeeded);
    assert_eq!(db.gift_cards().list(Default::default()).expect("list").len(), 1);

    // 4. Second $60 gift card exceeds remaining $40 budget and must roll back.
    let over_budget = executor
        .execute_create_gift_card(&envelope(
            "gift_cards.create",
            "gc-over-budget-2",
            ExecutionMode::Apply,
            payload,
            money_commitment("budget:gc-1", dec!(60.00), CurrencyCode::USD),
        ))
        .expect("execute over budget");
    assert_eq!(over_budget.status, ExecutionStatus::Rejected);
    assert_eq!(over_budget.error_code.as_deref(), Some("kernel.budget_exceeded"));
    assert_eq!(db.gift_cards().list(Default::default()).expect("list").len(), 1);
}

#[test]
fn store_credit_create_rejects_currency_mismatch_and_rolls_back() {
    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "sc@example.com".into(),
            first_name: "Ada".into(),
            last_name: "Lovelace".into(),
            ..Default::default()
        })
        .expect("customer");
    let executor = db.kernel_executor(finance_money_policy());
    provision_budget(&db, &executor, "budget:sc-1", dec!(100.00));

    let payload = CreateStoreCredit {
        customer_id: customer.id,
        amount: dec!(25.00),
        currency: CurrencyCode::USD,
        reason: StoreCreditReason::Compensation,
        reference_id: None,
        note: None,
        expires_at: None,
    };

    // Wrong currency in commitment fails closed and rolls back.
    let wrong_currency = executor
        .execute_create_store_credit(&envelope(
            "store_credits.create",
            "sc-wrong-ccy",
            ExecutionMode::Apply,
            payload.clone(),
            money_commitment("budget:sc-1", dec!(25.00), CurrencyCode::EUR),
        ))
        .expect("execute wrong currency");
    assert_eq!(wrong_currency.status, ExecutionStatus::Rejected);
    assert!(db.store_credits().list(Default::default()).expect("list").is_empty());

    // Exact commitment succeeds.
    let ok = executor
        .execute_create_store_credit(&envelope(
            "store_credits.create",
            "sc-ok",
            ExecutionMode::Apply,
            payload,
            money_commitment("budget:sc-1", dec!(25.00), CurrencyCode::USD),
        ))
        .expect("execute ok");
    assert_eq!(ok.status, ExecutionStatus::Succeeded);
    assert_eq!(db.store_credits().list(Default::default()).expect("list").len(), 1);
}

#[test]
fn ap_bill_and_invoice_create_bind_computed_totals_and_rollback_on_mismatch() {
    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: "Acme Parts".into(), ..Default::default() })
        .expect("supplier");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "inv@example.com".into(),
            first_name: "Grace".into(),
            last_name: "Hopper".into(),
            ..Default::default()
        })
        .expect("customer");
    let executor = db.kernel_executor(finance_money_policy());
    provision_budget(&db, &executor, "budget:erp-1", dec!(400.00));

    let bill_payload = CreateBill {
        supplier_id: supplier.id,
        due_date: Utc::now() + Duration::days(30),
        currency: Some(CurrencyCode::USD),
        items: vec![CreateBillItem {
            description: "Steel plates".into(),
            quantity: dec!(5),
            unit_price: dec!(25.00),
            ..Default::default()
        }],
        ..Default::default()
    };
    // Computed bill total is 5 * 25 = $125.00. Declaring $100.00 must fail and roll back.
    let bill_mismatch = executor
        .execute_create_bill(&envelope(
            "ap.bill.create",
            "bill-mismatch",
            ExecutionMode::Apply,
            bill_payload.clone(),
            money_commitment("budget:erp-1", dec!(100.00), CurrencyCode::USD),
        ))
        .expect("bill mismatch");
    assert_eq!(bill_mismatch.status, ExecutionStatus::Rejected);
    assert_eq!(bill_mismatch.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.accounts_payable().list_bills(Default::default()).expect("bills").is_empty());

    // Exact $125.00 commitment succeeds and debits budget.
    let bill_ok = executor
        .execute_create_bill(&envelope(
            "ap.bill.create",
            "bill-ok",
            ExecutionMode::Apply,
            bill_payload,
            money_commitment("budget:erp-1", dec!(125.00), CurrencyCode::USD),
        ))
        .expect("bill ok");
    assert_eq!(bill_ok.status, ExecutionStatus::Succeeded);
    assert_eq!(db.accounts_payable().list_bills(Default::default()).expect("bills").len(), 1);

    let invoice_payload = CreateInvoice {
        customer_id: customer.id,
        currency: Some(CurrencyCode::USD),
        items: vec![CreateInvoiceItem {
            description: "Annual support".into(),
            quantity: dec!(2),
            unit_price: dec!(100.00),
            ..Default::default()
        }],
        ..Default::default()
    };
    // Computed invoice total is $200.00. Declaring $50.00 fails and rolls back.
    let inv_mismatch = executor
        .execute_create_invoice(&envelope(
            "invoices.create",
            "inv-mismatch",
            ExecutionMode::Apply,
            invoice_payload.clone(),
            money_commitment("budget:erp-1", dec!(50.00), CurrencyCode::USD),
        ))
        .expect("inv mismatch");
    assert_eq!(inv_mismatch.status, ExecutionStatus::Rejected);
    assert_eq!(inv_mismatch.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.invoices().list(Default::default()).expect("invoices").is_empty());

    // Exact $200.00 commitment succeeds (total debited: $135 + $200 = $335 <= $400).
    let inv_ok = executor
        .execute_create_invoice(&envelope(
            "invoices.create",
            "inv-ok",
            ExecutionMode::Apply,
            invoice_payload,
            money_commitment("budget:erp-1", dec!(200.00), CurrencyCode::USD),
        ))
        .expect("inv ok");
    assert_eq!(inv_ok.status, ExecutionStatus::Succeeded);
    assert_eq!(db.invoices().list(Default::default()).expect("invoices").len(), 1);
}

#[test]
fn ap_bill_create_enforces_supplier_counterparty_binding_and_rolls_back() {
    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let approved_supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: "Approved Vendor".into(), ..Default::default() })
        .expect("approved supplier");
    let unapproved_supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: "Shadow Vendor".into(), ..Default::default() })
        .expect("unapproved supplier");

    let approved_id = format!("supplier:{}", approved_supplier.id);
    let policy = KernelPolicy::new("finance-money-policy-1").allow(
        "ap.bill.create",
        KernelCommandPolicy::requiring(["ap.bill.create"])
            .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
            .with_budget()
            .for_counterparties([approved_id.as_str()]),
    );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:vendor-1", dec!(500.00));

    let bad_bill = CreateBill {
        supplier_id: unapproved_supplier.id,
        due_date: Utc::now() + Duration::days(30),
        currency: Some(CurrencyCode::USD),
        items: vec![CreateBillItem {
            description: "Unapproved goods".into(),
            quantity: dec!(1),
            unit_price: dec!(50.00),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Declaring the approved supplier while targeting the unapproved supplier must reject and roll back.
    let spoofed = executor
        .execute_create_bill(&envelope(
            "ap.bill.create",
            "bill-counterparty-spoof",
            ExecutionMode::Apply,
            bad_bill,
            Some(EconomicCommitment {
                budget_id: Some("budget:vendor-1".into()),
                amount: Some(Money::new(dec!(50.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(approved_id.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("spoofed bill");
    assert_eq!(spoofed.status, ExecutionStatus::Rejected);
    assert_eq!(spoofed.error_code.as_deref(), Some("kernel.commitment_counterparty_mismatch"));
    assert!(db.accounts_payable().list_bills(Default::default()).expect("bills").is_empty());

    // Matching approved supplier succeeds and debits budget.
    let good_bill = CreateBill {
        supplier_id: approved_supplier.id,
        due_date: Utc::now() + Duration::days(30),
        currency: Some(CurrencyCode::USD),
        items: vec![CreateBillItem {
            description: "Approved goods".into(),
            quantity: dec!(2),
            unit_price: dec!(50.00),
            ..Default::default()
        }],
        ..Default::default()
    };
    let ok = executor
        .execute_create_bill(&envelope(
            "ap.bill.create",
            "bill-counterparty-ok",
            ExecutionMode::Apply,
            good_bill,
            Some(EconomicCommitment {
                budget_id: Some("budget:vendor-1".into()),
                amount: Some(Money::new(dec!(100.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(approved_id),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("approved bill");
    assert_eq!(ok.status, ExecutionStatus::Succeeded);
    assert_eq!(db.accounts_payable().list_bills(Default::default()).expect("bills").len(), 1);
}
