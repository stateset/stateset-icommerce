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

#[test]
fn payment_obligation_enforces_money_and_counterparty_binding() {
    use stateset_core::{CreatePaymentObligation, PayObligation, PaymentObligationRepository};

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: "Obligation Vendor".into(), ..Default::default() })
        .expect("supplier");
    let supplier_counterparty = format!("supplier:{}", supplier.id);

    let policy = KernelPolicy::new("finance-money-policy-1")
        .allow(
            "payment_obligations.create",
            KernelCommandPolicy::requiring(["payment_obligations.create"])
                .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
                .for_counterparties([supplier_counterparty.clone()])
                .with_budget(),
        )
        .allow(
            "payment_obligations.record_payment",
            KernelCommandPolicy::requiring(["payment_obligations.record_payment"])
                .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
                .for_counterparties([supplier_counterparty.clone()])
                .with_budget(),
        );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:po-obl-1", dec!(300.00));

    let create_payload = CreatePaymentObligation {
        supplier_id: supplier.id,
        purchase_order_id: None,
        amount: dec!(150.00),
        currency: Some(CurrencyCode::USD),
        due_date: (Utc::now() + Duration::days(30)).date_naive(),
        notes: None,
    };

    // Mismatched amount must reject and roll back.
    let mismatch = executor
        .execute_create_payment_obligation(&envelope(
            "payment_obligations.create",
            "obl-create-mismatch",
            ExecutionMode::Apply,
            create_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some("budget:po-obl-1".into()),
                amount: Some(Money::new(dec!(50.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(supplier_counterparty.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("mismatch obligation");
    assert_eq!(mismatch.status, ExecutionStatus::Rejected);
    assert_eq!(mismatch.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.payment_obligations().list(Default::default()).expect("obligations").is_empty());

    // Matching apply succeeds and debits $150 from $300 budget.
    let created = executor
        .execute_create_payment_obligation(&envelope(
            "payment_obligations.create",
            "obl-create-ok",
            ExecutionMode::Apply,
            create_payload,
            Some(EconomicCommitment {
                budget_id: Some("budget:po-obl-1".into()),
                amount: Some(Money::new(dec!(150.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(supplier_counterparty.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("create obligation");
    assert_eq!(created.status, ExecutionStatus::Succeeded);
    let obl = created.result.expect("obligation result");

    // Recording a $100 payment succeeds and debits another $100.
    let paid = executor
        .execute_record_payment_obligation_payment(&envelope(
            "payment_obligations.record_payment",
            "obl-pay-ok",
            ExecutionMode::Apply,
            PayObligation { id: obl.id, amount: dec!(100.00) },
            Some(EconomicCommitment {
                budget_id: Some("budget:po-obl-1".into()),
                amount: Some(Money::new(dec!(100.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(supplier_counterparty),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("pay obligation");
    assert_eq!(paid.status, ExecutionStatus::Succeeded);
    let status =
        executor.economic_budget_status("budget:po-obl-1").expect("budget status").unwrap();
    assert_eq!(status.committed.amount.parse::<Decimal>().unwrap(), dec!(250.00));
    assert_eq!(status.available.amount.parse::<Decimal>().unwrap(), dec!(50.00));
}

#[test]
fn transfer_order_create_enforces_observed_quantity_binding() {
    use stateset_core::{
        CreateLocation, CreateProduct, CreateProductVariant, CreateTransferOrder,
        CreateTransferOrderItem, CreateWarehouse, ProductRepository, TransferOrderRepository,
        WarehouseId, WarehouseRepository, WarehouseType,
    };

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let product = db
        .products()
        .create(CreateProduct {
            name: "Transfer Widget".into(),
            variants: Some(vec![
                CreateProductVariant {
                    sku: "SKU-A".into(),
                    price: dec!(10.00),
                    ..Default::default()
                },
                CreateProductVariant {
                    sku: "SKU-B".into(),
                    price: dec!(15.00),
                    ..Default::default()
                },
            ]),
            ..Default::default()
        })
        .expect("product");
    let wh = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: "WH-MAIN".into(),
            name: "Main Warehouse".into(),
            warehouse_type: WarehouseType::Distribution,
            ..Default::default()
        })
        .expect("warehouse");
    let loc_src = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh.id,
            code: Some("LOC-SRC".into()),
            ..Default::default()
        })
        .expect("src location");
    let loc_dst = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh.id,
            code: Some("LOC-DST".into()),
            is_receivable: Some(true),
            ..Default::default()
        })
        .expect("dst location");

    let policy = KernelPolicy::new("finance-money-policy-1").allow(
        "transfers.create",
        KernelCommandPolicy::requiring(["transfers.create"]).with_max_quantity(dec!(10)),
    );
    let executor = db.kernel_executor(policy);

    let payload = CreateTransferOrder {
        source_warehouse_id: WarehouseId::new(),
        destination_warehouse_id: WarehouseId::new(),
        source_location_id: loc_src.id,
        destination_location_id: loc_dst.id,
        items: vec![
            CreateTransferOrderItem {
                sku: "SKU-A".into(),
                product_id: product.id,
                lot_id: None,
                quantity: dec!(4),
            },
            CreateTransferOrderItem {
                sku: "SKU-B".into(),
                product_id: product.id,
                lot_id: None,
                quantity: dec!(3),
            },
        ],
        expected_at: None,
        notes: None,
    };

    // Declaring quantity 1 while moving 7 units must reject and roll back savepoint.
    let mismatch = executor
        .execute_create_transfer_order(&envelope(
            "transfers.create",
            "transfer-qty-mismatch",
            ExecutionMode::Apply,
            payload.clone(),
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("1".into()),
                evidence: vec![],
            }),
        ))
        .expect("mismatch transfer");
    assert_eq!(mismatch.status, ExecutionStatus::Rejected);
    assert_eq!(mismatch.error_code.as_deref(), Some("kernel.commitment_quantity_mismatch"));
    assert!(db.transfer_orders().list(Default::default()).expect("transfers").is_empty());

    // Preview with exact declared quantity 7 succeeds without persisting.
    let preview = executor
        .execute_create_transfer_order(&envelope(
            "transfers.create",
            "transfer-qty-preview",
            ExecutionMode::Preview,
            payload.clone(),
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("7".into()),
                evidence: vec![],
            }),
        ))
        .expect("preview transfer");
    assert_eq!(preview.status, ExecutionStatus::Previewed);
    assert!(db.transfer_orders().list(Default::default()).expect("transfers").is_empty());

    // Apply with exact declared quantity 7 persists 1 transfer order.
    let applied = executor
        .execute_create_transfer_order(&envelope(
            "transfers.create",
            "transfer-qty-apply",
            ExecutionMode::Apply,
            payload,
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("7".into()),
                evidence: vec![],
            }),
        ))
        .expect("apply transfer");
    assert_eq!(applied.status, ExecutionStatus::Succeeded);
    assert_eq!(db.transfer_orders().list(Default::default()).expect("transfers").len(), 1);
}

#[test]
fn ar_write_off_create_enforces_money_and_customer_counterparty_binding() {
    use stateset_core::{AccountsReceivableRepository, CreateWriteOff, WriteOffReason};

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "ar-wo@example.com".into(),
            first_name: "Ar".into(),
            last_name: "Customer".into(),
            ..Default::default()
        })
        .expect("customer");
    let invoice = db
        .invoices()
        .create(CreateInvoice {
            customer_id: customer.id,
            currency: Some(CurrencyCode::USD),
            items: vec![CreateInvoiceItem {
                description: "Consulting".into(),
                quantity: dec!(1),
                unit_price: dec!(200.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("invoice");
    db.invoices().send(invoice.id).expect("send invoice");

    let customer_cp = format!("customer:{}", customer.id);
    let policy = KernelPolicy::new("finance-money-policy-1").allow(
        "ar.write_off.create",
        KernelCommandPolicy::requiring(["ar.write_off.create"])
            .with_max_amount(Money::new(dec!(250.00), CurrencyCode::USD))
            .for_counterparties([customer_cp.clone()])
            .with_budget(),
    );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:ar-wo-1", dec!(250.00));

    let payload = CreateWriteOff {
        invoice_id: invoice.id.into_uuid(),
        amount: dec!(200.00),
        reason: WriteOffReason::Uncollectible,
        notes: Some("aged > 120d".into()),
        approved_by: None,
    };

    // Mismatched amount rejects and rolls back.
    let bad_amount = executor
        .execute_create_write_off(&envelope(
            "ar.write_off.create",
            "wo-bad-amt",
            ExecutionMode::Apply,
            payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some("budget:ar-wo-1".into()),
                amount: Some(Money::new(dec!(50.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("bad amt write-off");
    assert_eq!(bad_amount.status, ExecutionStatus::Rejected);
    assert_eq!(bad_amount.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.accounts_receivable().list_write_offs(Default::default()).expect("wos").is_empty());

    // Matching amount + customer counterparty succeeds and debits budget.
    let ok = executor
        .execute_create_write_off(&envelope(
            "ar.write_off.create",
            "wo-ok",
            ExecutionMode::Apply,
            payload,
            Some(EconomicCommitment {
                budget_id: Some("budget:ar-wo-1".into()),
                amount: Some(Money::new(dec!(200.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok write-off");
    assert_eq!(ok.status, ExecutionStatus::Succeeded);
    assert_eq!(db.accounts_receivable().list_write_offs(Default::default()).expect("wos").len(), 1);
    let status = executor.economic_budget_status("budget:ar-wo-1").expect("status").unwrap();
    assert_eq!(status.committed.amount.parse::<Decimal>().unwrap(), dec!(200.00));
}

#[test]
fn gift_card_charge_and_store_credit_apply_enforce_money_and_counterparty_binding() {
    use stateset_core::{GiftCardAmount, StoreCreditAmount};

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "sc-apply@example.com".into(),
            first_name: "Store".into(),
            last_name: "Credit".into(),
            ..Default::default()
        })
        .expect("customer");
    let card = db
        .gift_cards()
        .create(CreateGiftCard {
            code: None,
            initial_balance: dec!(100.00),
            currency: CurrencyCode::USD,
            recipient_email: None,
            sender_name: None,
            message: None,
            expires_at: None,
        })
        .expect("gift card");
    let credit = db
        .store_credits()
        .create(CreateStoreCredit {
            customer_id: customer.id,
            amount: dec!(100.00),
            currency: CurrencyCode::USD,
            reason: StoreCreditReason::Return,
            reference_id: None,
            note: None,
            expires_at: None,
        })
        .expect("store credit");

    let customer_cp = format!("customer:{}", customer.id);
    let policy = KernelPolicy::new("finance-money-policy-1")
        .allow(
            "gift_cards.charge",
            KernelCommandPolicy::requiring(["gift_cards.charge"])
                .with_max_amount(Money::new(dec!(100.00), CurrencyCode::USD))
                .with_budget(),
        )
        .allow(
            "store_credits.apply",
            KernelCommandPolicy::requiring(["store_credits.apply"])
                .with_max_amount(Money::new(dec!(100.00), CurrencyCode::USD))
                .for_counterparties([customer_cp.clone()])
                .with_budget(),
        );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:gc-sc-1", dec!(120.00));

    // gift_cards.charge mismatch rolls back balance.
    let bad_gc = executor
        .execute_charge_gift_card(&envelope(
            "gift_cards.charge",
            "gc-charge-mismatch",
            ExecutionMode::Apply,
            GiftCardAmount { id: card.id, amount: dec!(40.00), reference_id: None },
            money_commitment("budget:gc-sc-1", dec!(10.00), CurrencyCode::USD),
        ))
        .expect("bad gc charge");
    assert_eq!(bad_gc.status, ExecutionStatus::Rejected);
    assert_eq!(bad_gc.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert_eq!(db.gift_cards().get(card.id).expect("gc").unwrap().current_balance, dec!(100.00));

    // gift_cards.charge match succeeds and debits $40.
    let ok_gc = executor
        .execute_charge_gift_card(&envelope(
            "gift_cards.charge",
            "gc-charge-ok",
            ExecutionMode::Apply,
            GiftCardAmount { id: card.id, amount: dec!(40.00), reference_id: None },
            money_commitment("budget:gc-sc-1", dec!(40.00), CurrencyCode::USD),
        ))
        .expect("ok gc charge");
    assert_eq!(ok_gc.status, ExecutionStatus::Succeeded);
    assert_eq!(db.gift_cards().get(card.id).expect("gc").unwrap().current_balance, dec!(60.00));

    // store_credits.apply match succeeds and debits $35.
    let ok_sc = executor
        .execute_apply_store_credit(&envelope(
            "store_credits.apply",
            "sc-apply-ok",
            ExecutionMode::Apply,
            StoreCreditAmount { id: credit.id, amount: dec!(35.00), reference_id: None },
            Some(EconomicCommitment {
                budget_id: Some("budget:gc-sc-1".into()),
                amount: Some(Money::new(dec!(35.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok sc apply");
    assert_eq!(ok_sc.status, ExecutionStatus::Succeeded);
    assert_eq!(
        db.store_credits().get(credit.id).expect("sc").unwrap().current_balance,
        dec!(65.00)
    );
    let status = executor.economic_budget_status("budget:gc-sc-1").expect("status").unwrap();
    assert_eq!(status.committed.amount.parse::<Decimal>().unwrap(), dec!(75.00));
}

#[test]
fn inventory_adjust_and_lot_create_enforce_observed_quantity_binding() {
    use stateset_core::{
        AdjustInventory, CreateInventoryItem, CreateLot, InventoryRepository, LotRepository,
    };

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    db.inventory()
        .create_item(CreateInventoryItem {
            sku: "SKU-QTY-BIND".into(),
            name: "Quantity Bound Widget".into(),
            initial_quantity: Some(dec!(100)),
            ..Default::default()
        })
        .expect("inventory item");

    let policy = KernelPolicy::new("finance-money-policy-1")
        .allow(
            "inventory.adjust",
            KernelCommandPolicy::requiring(["inventory.adjust"]).with_max_quantity(dec!(50)),
        )
        .allow(
            "lots.create",
            KernelCommandPolicy::requiring(["lots.create"]).with_max_quantity(dec!(50)),
        );
    let executor = db.kernel_executor(policy);

    let adjust_payload = AdjustInventory {
        sku: "SKU-QTY-BIND".into(),
        location_id: None,
        quantity: dec!(-15),
        reason: "cycle count shrinkage".into(),
        reference_type: None,
        reference_id: None,
    };

    // Declaring quantity 1 while adjusting -15 units must reject and roll back stock.
    let bad_adjust = executor
        .execute_adjust_inventory(&envelope(
            "inventory.adjust",
            "inv-adjust-qty-mismatch",
            ExecutionMode::Apply,
            adjust_payload.clone(),
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("1".into()),
                evidence: vec![],
            }),
        ))
        .expect("bad adjust");
    assert_eq!(bad_adjust.status, ExecutionStatus::Rejected);
    assert_eq!(bad_adjust.error_code.as_deref(), Some("kernel.commitment_quantity_mismatch"));
    assert_eq!(
        db.inventory().get_stock("SKU-QTY-BIND").expect("stock").unwrap().total_on_hand,
        dec!(100)
    );

    // Declaring exact magnitude 15 succeeds and updates stock to 85.
    let ok_adjust = executor
        .execute_adjust_inventory(&envelope(
            "inventory.adjust",
            "inv-adjust-qty-ok",
            ExecutionMode::Apply,
            adjust_payload,
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("15".into()),
                evidence: vec![],
            }),
        ))
        .expect("ok adjust");
    assert_eq!(ok_adjust.status, ExecutionStatus::Succeeded);
    assert_eq!(
        db.inventory().get_stock("SKU-QTY-BIND").expect("stock").unwrap().total_on_hand,
        dec!(85)
    );

    let lot_payload = CreateLot {
        lot_number: Some("LOT-BIND-001".into()),
        sku: "SKU-QTY-BIND".into(),
        quantity: dec!(25),
        ..Default::default()
    };

    // Declaring quantity 5 while producing a lot of 25 must reject and roll back lot creation.
    let bad_lot = executor
        .execute_create_lot(&envelope(
            "lots.create",
            "lot-create-qty-mismatch",
            ExecutionMode::Apply,
            lot_payload.clone(),
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("5".into()),
                evidence: vec![],
            }),
        ))
        .expect("bad lot");
    assert_eq!(bad_lot.status, ExecutionStatus::Rejected);
    assert_eq!(bad_lot.error_code.as_deref(), Some("kernel.commitment_quantity_mismatch"));
    assert!(db.lots().get_by_number("LOT-BIND-001").expect("lot lookup").is_none());

    // Declaring exact quantity 25 succeeds and persists the lot.
    let ok_lot = executor
        .execute_create_lot(&envelope(
            "lots.create",
            "lot-create-qty-ok",
            ExecutionMode::Apply,
            lot_payload,
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("25".into()),
                evidence: vec![],
            }),
        ))
        .expect("ok lot");
    assert_eq!(ok_lot.status, ExecutionStatus::Succeeded);
    assert_eq!(
        db.lots().get_by_number("LOT-BIND-001").expect("lot lookup").unwrap().quantity_produced,
        dec!(25)
    );
}

#[test]
fn ar_credit_memo_and_payment_apply_enforce_money_and_counterparty_binding() {
    use stateset_core::{
        AccountsReceivableRepository, ApplyCreditMemo, ApplyPaymentToInvoices, CreateCreditMemo,
        CreatePayment, CreditMemoReason, PaymentApplicationLine, PaymentMethodType,
        PaymentRepository,
    };

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "ar-cm@example.com".into(),
            first_name: "Credit".into(),
            last_name: "Customer".into(),
            ..Default::default()
        })
        .expect("customer");
    let invoice = db
        .invoices()
        .create(CreateInvoice {
            customer_id: customer.id,
            currency: Some(CurrencyCode::USD),
            items: vec![CreateInvoiceItem {
                description: "Annual Plan".into(),
                quantity: dec!(1),
                unit_price: dec!(300.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("invoice");
    db.invoices().send(invoice.id).expect("send invoice");

    let payment = db
        .payments()
        .create(CreatePayment {
            customer_id: Some(customer.id),
            payment_method: PaymentMethodType::BankTransfer,
            amount: dec!(150.00),
            currency: Some(CurrencyCode::USD),
            ..Default::default()
        })
        .expect("payment");
    db.payments().mark_completed(payment.id).expect("complete payment");

    let customer_cp = format!("customer:{}", customer.id);
    let policy = KernelPolicy::new("finance-money-policy-1")
        .allow(
            "ar.credit_memo.create",
            KernelCommandPolicy::requiring(["ar.credit_memo.create"])
                .with_max_amount(Money::new(dec!(200.00), CurrencyCode::USD))
                .for_counterparties([customer_cp.clone()])
                .with_budget(),
        )
        .allow(
            "ar.credit_memo.apply",
            KernelCommandPolicy::requiring(["ar.credit_memo.apply"])
                .with_max_amount(Money::new(dec!(200.00), CurrencyCode::USD))
                .for_counterparties([customer_cp.clone()])
                .with_budget(),
        )
        .allow(
            "ar.payment.apply",
            KernelCommandPolicy::requiring(["ar.payment.apply"])
                .with_max_amount(Money::new(dec!(200.00), CurrencyCode::USD))
                .for_counterparties([customer_cp.clone()])
                .with_budget(),
        );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:ar-cm-1", dec!(500.00));

    let cm_payload = CreateCreditMemo {
        customer_id: customer.id.into_uuid(),
        original_invoice_id: Some(invoice.id.into_uuid()),
        reason: CreditMemoReason::PricingError,
        amount: dec!(50.00),
        notes: Some("billing adjustment".into()),
    };

    // 1. ar.credit_memo.create mismatch rejects and rolls back.
    let bad_cm = executor
        .execute_create_credit_memo(&envelope(
            "ar.credit_memo.create",
            "cm-create-mismatch",
            ExecutionMode::Apply,
            cm_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some("budget:ar-cm-1".into()),
                amount: Some(Money::new(dec!(10.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("bad cm create");
    assert_eq!(bad_cm.status, ExecutionStatus::Rejected);
    assert_eq!(bad_cm.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(
        db.accounts_receivable()
            .list_credit_memos(Default::default())
            .expect("list cms")
            .is_empty()
    );

    // 2. ar.credit_memo.create truthful commitment succeeds.
    let ok_cm = executor
        .execute_create_credit_memo(&envelope(
            "ar.credit_memo.create",
            "cm-create-ok",
            ExecutionMode::Apply,
            cm_payload,
            Some(EconomicCommitment {
                budget_id: Some("budget:ar-cm-1".into()),
                amount: Some(Money::new(dec!(50.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok cm create");
    assert_eq!(ok_cm.status, ExecutionStatus::Succeeded);
    let cm = ok_cm.result.expect("credit memo");

    // 3. ar.credit_memo.apply mismatch rejects and rolls back.
    let apply_cm_payload = ApplyCreditMemo {
        credit_memo_id: cm.id,
        invoice_id: invoice.id.into_uuid(),
        amount: dec!(50.00),
    };
    let bad_apply_cm = executor
        .execute_apply_credit_memo(&envelope(
            "ar.credit_memo.apply",
            "cm-apply-mismatch",
            ExecutionMode::Apply,
            apply_cm_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some("budget:ar-cm-1".into()),
                amount: Some(Money::new(dec!(5.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("bad cm apply");
    assert_eq!(bad_apply_cm.status, ExecutionStatus::Rejected);
    assert_eq!(bad_apply_cm.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert_eq!(
        db.accounts_receivable().get_credit_memo(cm.id).expect("cm").unwrap().applied_amount,
        dec!(0)
    );

    // 4. ar.credit_memo.apply truthful commitment succeeds.
    let ok_apply_cm = executor
        .execute_apply_credit_memo(&envelope(
            "ar.credit_memo.apply",
            "cm-apply-ok",
            ExecutionMode::Apply,
            apply_cm_payload,
            Some(EconomicCommitment {
                budget_id: Some("budget:ar-cm-1".into()),
                amount: Some(Money::new(dec!(50.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok cm apply");
    assert_eq!(ok_apply_cm.status, ExecutionStatus::Succeeded);
    assert_eq!(
        db.accounts_receivable().get_credit_memo(cm.id).expect("cm").unwrap().applied_amount,
        dec!(50.00)
    );

    // 5. ar.payment.apply mismatch rejects and rolls back.
    let apply_pmt_payload = ApplyPaymentToInvoices {
        payment_id: payment.id.into_uuid(),
        applications: vec![PaymentApplicationLine {
            invoice_id: invoice.id.into_uuid(),
            amount: dec!(150.00),
        }],
    };
    let bad_apply_pmt = executor
        .execute_apply_payment_to_invoices(&envelope(
            "ar.payment.apply",
            "pmt-apply-mismatch",
            ExecutionMode::Apply,
            apply_pmt_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some("budget:ar-cm-1".into()),
                amount: Some(Money::new(dec!(10.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("bad pmt apply");
    assert_eq!(bad_apply_pmt.status, ExecutionStatus::Rejected);
    assert_eq!(bad_apply_pmt.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));

    // 6. ar.payment.apply truthful commitment succeeds and debits total $250 from budget ($50 + $50 + $150).
    let ok_apply_pmt = executor
        .execute_apply_payment_to_invoices(&envelope(
            "ar.payment.apply",
            "pmt-apply-ok",
            ExecutionMode::Apply,
            apply_pmt_payload,
            Some(EconomicCommitment {
                budget_id: Some("budget:ar-cm-1".into()),
                amount: Some(Money::new(dec!(150.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok pmt apply");
    assert_eq!(ok_apply_pmt.status, ExecutionStatus::Succeeded);
    let status = executor.economic_budget_status("budget:ar-cm-1").expect("status").unwrap();
    assert_eq!(status.committed.amount.parse::<Decimal>().unwrap(), dec!(250.00));
}

#[test]
fn orders_create_enforces_money_budget_and_customer_counterparty_binding() {
    use stateset_core::{CreateQuotedOrder, OrderRepository, QuotedOrderLine};

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "order-bind@example.com".into(),
            first_name: "Order".into(),
            last_name: "Buyer".into(),
            ..Default::default()
        })
        .expect("customer");

    let customer_cp = format!("customer:{}", customer.id);
    let policy = KernelPolicy::new("finance-money-policy-1").allow(
        "orders.create",
        KernelCommandPolicy::requiring(["orders.create"])
            .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
            .for_counterparties([customer_cp.clone()])
            .with_budget(),
    );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:orders-1", dec!(300.00));

    let payload = CreateQuotedOrder {
        cart_id: None,
        coupon_code: None,
        discount_amount: None,
        customer_id: customer.id,
        currency: CurrencyCode::USD,
        notes: Some("kernel governed order".into()),
        items: vec![
            QuotedOrderLine {
                sku: "TEE-BLK-M".into(),
                name: "Black Tee".into(),
                quantity: 2,
                unit_price: dec!(35.00),
            },
            QuotedOrderLine {
                sku: "CAP-NVY-OS".into(),
                name: "Navy Cap".into(),
                quantity: 1,
                unit_price: dec!(25.00),
            },
        ],
    };

    // 1. Declaring $10 for a $95 order rejects and rolls back order creation.
    let bad = executor
        .execute_create_order(&envelope(
            "orders.create",
            "order-create-mismatch",
            ExecutionMode::Apply,
            payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some("budget:orders-1".into()),
                amount: Some(Money::new(dec!(10.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("bad order create");
    assert_eq!(bad.status, ExecutionStatus::Rejected);
    assert_eq!(bad.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.orders().list(Default::default()).expect("orders").is_empty());

    // 2. Declaring exact $95 + customer counterparty succeeds and debits budget.
    let ok = executor
        .execute_create_order(&envelope(
            "orders.create",
            "order-create-ok",
            ExecutionMode::Apply,
            payload,
            Some(EconomicCommitment {
                budget_id: Some("budget:orders-1".into()),
                amount: Some(Money::new(dec!(95.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok order create");
    assert_eq!(ok.status, ExecutionStatus::Succeeded);
    assert_eq!(db.orders().list(Default::default()).expect("orders").len(), 1);
    let status = executor.economic_budget_status("budget:orders-1").expect("status").unwrap();
    assert_eq!(status.committed.amount.parse::<Decimal>().unwrap(), dec!(95.00));
}

#[test]
fn ap_bill_approve_and_payment_run_lifecycle_enforce_money_binding() {
    use stateset_core::{
        AccountsPayableRepository, ApproveBill, BillRunTarget, BillStatus, CreateBill,
        CreateBillItem, CreatePaymentRun, CreateSupplier, PaymentMethodAP, PaymentRunStatus,
        PurchaseOrderRepository,
    };

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier {
            name: "AP Lifecycle Vendor".into(),
            ..Default::default()
        })
        .expect("supplier");
    let bill = db
        .accounts_payable()
        .create_bill(CreateBill {
            supplier_id: supplier.id,
            bill_number: Some("BILL-LIFE-001".into()),
            bill_date: Some(Utc::now()),
            due_date: Utc::now() + Duration::days(30),
            currency: Some(CurrencyCode::USD),
            items: vec![CreateBillItem {
                description: "Hosting".into(),
                quantity: dec!(1),
                unit_price: dec!(120.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("bill");

    let supplier_cp = format!("supplier:{}", supplier.id);
    let policy = KernelPolicy::new("finance-money-policy-1")
        .allow(
            "ap.bill.approve",
            KernelCommandPolicy::requiring(["ap.bill.approve"])
                .with_max_amount(Money::new(dec!(200.00), CurrencyCode::USD))
                .for_counterparties([supplier_cp.clone()])
                .with_budget(),
        )
        .allow(
            "ap.run.approve",
            KernelCommandPolicy::requiring(["ap.run.approve"])
                .with_max_amount(Money::new(dec!(200.00), CurrencyCode::USD))
                .with_budget(),
        )
        .allow(
            "ap.run.process",
            KernelCommandPolicy::requiring(["ap.run.process"])
                .with_max_amount(Money::new(dec!(200.00), CurrencyCode::USD))
                .with_budget(),
        );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:ap-life-1", dec!(500.00));

    // 1. ap.bill.approve mismatch rejects and leaves bill Draft.
    let bad_approve = executor
        .execute_approve_bill(&envelope(
            "ap.bill.approve",
            "ap-bill-approve-bad",
            ExecutionMode::Apply,
            ApproveBill { bill_id: bill.id, override_reason: None },
            Some(EconomicCommitment {
                budget_id: Some("budget:ap-life-1".into()),
                amount: Some(Money::new(dec!(10.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(supplier_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("bad approve bill");
    assert_eq!(bad_approve.status, ExecutionStatus::Rejected);
    assert_eq!(bad_approve.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert_eq!(
        db.accounts_payable().get_bill(bill.id).expect("bill").unwrap().status,
        BillStatus::Draft
    );

    // 2. ap.bill.approve truthful commitment approves bill.
    let ok_approve = executor
        .execute_approve_bill(&envelope(
            "ap.bill.approve",
            "ap-bill-approve-ok",
            ExecutionMode::Apply,
            ApproveBill { bill_id: bill.id, override_reason: None },
            Some(EconomicCommitment {
                budget_id: Some("budget:ap-life-1".into()),
                amount: Some(Money::new(dec!(120.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(supplier_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok approve bill");
    assert_eq!(ok_approve.status, ExecutionStatus::Succeeded);
    assert_eq!(
        db.accounts_payable().get_bill(bill.id).expect("bill").unwrap().status,
        BillStatus::Approved
    );

    let run = db
        .accounts_payable()
        .create_payment_run(CreatePaymentRun {
            payment_date: Utc::now(),
            payment_method: PaymentMethodAP::Ach,
            bill_ids: vec![bill.id],
            notes: None,
            created_by: Some("user:ap-clerk".into()),
        })
        .expect("payment run");

    // 3. ap.run.approve mismatch rejects and leaves run Draft.
    let bad_run_approve = executor
        .execute_approve_bill_payment_run(&envelope(
            "ap.run.approve",
            "ap-run-approve-bad",
            ExecutionMode::Apply,
            BillRunTarget { run_id: run.id },
            money_commitment("budget:ap-life-1", dec!(5.00), CurrencyCode::USD),
        ))
        .expect("bad run approve");
    assert_eq!(bad_run_approve.status, ExecutionStatus::Rejected);
    assert_eq!(bad_run_approve.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert_eq!(
        db.accounts_payable().get_payment_run(run.id).expect("run").unwrap().status,
        PaymentRunStatus::Draft
    );

    // 4. ap.run.approve truthful commitment succeeds.
    let ok_run_approve = executor
        .execute_approve_bill_payment_run(&envelope(
            "ap.run.approve",
            "ap-run-approve-ok",
            ExecutionMode::Apply,
            BillRunTarget { run_id: run.id },
            money_commitment("budget:ap-life-1", dec!(120.00), CurrencyCode::USD),
        ))
        .expect("ok run approve");
    assert_eq!(ok_run_approve.status, ExecutionStatus::Succeeded);

    // 5. ap.run.process mismatch rejects and rolls back disbursement.
    let bad_run_process = executor
        .execute_process_bill_payment_run(&envelope(
            "ap.run.process",
            "ap-run-process-bad",
            ExecutionMode::Apply,
            BillRunTarget { run_id: run.id },
            money_commitment("budget:ap-life-1", dec!(5.00), CurrencyCode::USD),
        ))
        .expect("bad run process");
    assert_eq!(bad_run_process.status, ExecutionStatus::Rejected);
    assert_eq!(bad_run_process.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert_eq!(
        db.accounts_payable().get_payment_run(run.id).expect("run").unwrap().status,
        PaymentRunStatus::Approved
    );

    // 6. ap.run.process truthful commitment completes payment run and debits total $360 ($120 x 3).
    let ok_run_process = executor
        .execute_process_bill_payment_run(&envelope(
            "ap.run.process",
            "ap-run-process-ok",
            ExecutionMode::Apply,
            BillRunTarget { run_id: run.id },
            money_commitment("budget:ap-life-1", dec!(120.00), CurrencyCode::USD),
        ))
        .expect("ok run process");
    assert_eq!(ok_run_process.status, ExecutionStatus::Succeeded);
    assert_eq!(
        db.accounts_payable().get_payment_run(run.id).expect("run").unwrap().status,
        PaymentRunStatus::Completed
    );
    let status = executor.economic_budget_status("budget:ap-life-1").expect("status").unwrap();
    assert_eq!(status.committed.amount.parse::<Decimal>().unwrap(), dec!(360.00));
}

#[test]
fn subscription_enroll_enforces_money_budget_and_customer_counterparty_binding() {
    use stateset_core::{BillingInterval, CreateSubscriptionPlan, EnrollSubscription};

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "sub-bind@example.com".into(),
            first_name: "Sub".into(),
            last_name: "Member".into(),
            ..Default::default()
        })
        .expect("customer");
    let plan = db
        .subscriptions()
        .create_plan(CreateSubscriptionPlan {
            code: Some("PRO-MONTHLY".into()),
            name: "Pro Monthly".into(),
            billing_interval: BillingInterval::Monthly,
            price: dec!(49.00),
            currency: Some(CurrencyCode::USD),
            ..Default::default()
        })
        .expect("plan");
    db.subscriptions().activate_plan(plan.id).expect("activate plan");

    let customer_cp = format!("customer:{}", customer.id);
    let policy = KernelPolicy::new("finance-money-policy-1").allow(
        "subscriptions.enroll",
        KernelCommandPolicy::requiring(["subscriptions.enroll"])
            .with_max_amount(Money::new(dec!(100.00), CurrencyCode::USD))
            .for_counterparties([customer_cp.clone()])
            .with_budget(),
    );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:sub-1", dec!(100.00));

    let payload = EnrollSubscription {
        customer_id: customer.id,
        plan_id: plan.id,
        payment_method_id: Some("pm_card_visa".into()),
        skip_trial: Some(true),
        coupon_code: None,
    };

    // 1. Declaring $5 for a $49 plan rejects and rolls back subscription creation.
    let bad = executor
        .execute_create_subscription(&envelope(
            "subscriptions.enroll",
            "sub-enroll-mismatch",
            ExecutionMode::Apply,
            payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some("budget:sub-1".into()),
                amount: Some(Money::new(dec!(5.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("bad sub enroll");
    assert_eq!(bad.status, ExecutionStatus::Rejected);
    assert_eq!(bad.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.subscriptions().list_subscriptions(Default::default()).expect("subs").is_empty());

    // 2. Declaring exact $49 + customer counterparty succeeds and debits budget.
    let ok = executor
        .execute_create_subscription(&envelope(
            "subscriptions.enroll",
            "sub-enroll-ok",
            ExecutionMode::Apply,
            payload,
            Some(EconomicCommitment {
                budget_id: Some("budget:sub-1".into()),
                amount: Some(Money::new(dec!(49.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok sub enroll");
    assert_eq!(ok.status, ExecutionStatus::Succeeded);
    assert_eq!(db.subscriptions().list_subscriptions(Default::default()).expect("subs").len(), 1);
    let status = executor.economic_budget_status("budget:sub-1").expect("status").unwrap();
    assert_eq!(status.committed.amount.parse::<Decimal>().unwrap(), dec!(49.00));
}

#[test]
fn credit_account_create_and_adjust_limit_enforce_money_and_counterparty_binding() {
    use stateset_core::{
        AdjustCustomerCreditLimit, CreateCreditAccount, CreateCustomer, CreditRepository,
        CustomerRepository,
    };

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "credit-bound@example.com".into(),
            first_name: "Grace".into(),
            last_name: "Credit".into(),
            ..Default::default()
        })
        .expect("customer");
    let customer_cp = format!("customer:{}", customer.id);

    let policy = KernelPolicy::new("finance-money-policy-1")
        .allow(
            "credit.account.create",
            KernelCommandPolicy::requiring(["credit.account.create"])
                .with_max_amount(Money::new(dec!(5000.00), CurrencyCode::USD))
                .for_counterparties([customer_cp.clone()])
                .with_budget(),
        )
        .allow(
            "credit.account.adjust_limit",
            KernelCommandPolicy::requiring(["credit.account.adjust_limit"])
                .with_max_amount(Money::new(dec!(10000.00), CurrencyCode::USD))
                .for_counterparties([customer_cp.clone()])
                .with_budget(),
        );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:credit-1", dec!(12000.00));

    let create_payload = CreateCreditAccount {
        customer_id: customer.id,
        credit_limit: dec!(2500.00),
        currency: Some(CurrencyCode::USD),
        payment_terms: Some("Net 30".into()),
        risk_rating: None,
        notes: None,
    };

    // 1. Mismatched commitment ($100 declared vs $2,500 actual) rejects and rolls back.
    let bad_create = executor
        .execute_create_credit_account(&envelope(
            "credit.account.create",
            "credit-create-mismatch",
            ExecutionMode::Apply,
            create_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some("budget:credit-1".into()),
                amount: Some(Money::new(dec!(100.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("bad credit create");
    assert_eq!(bad_create.status, ExecutionStatus::Rejected);
    assert_eq!(bad_create.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.credit().get_credit_account_by_customer(customer.id).expect("lookup").is_none());

    // 2. Exact commitment ($2,500 + customer counterparty) succeeds and debits budget.
    let ok_create = executor
        .execute_create_credit_account(&envelope(
            "credit.account.create",
            "credit-create-ok",
            ExecutionMode::Apply,
            create_payload,
            Some(EconomicCommitment {
                budget_id: Some("budget:credit-1".into()),
                amount: Some(Money::new(dec!(2500.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok credit create");
    assert_eq!(ok_create.status, ExecutionStatus::Succeeded);

    // 3. Adjust limit with exact commitment ($4,000) succeeds and debits budget.
    let ok_adjust = executor
        .execute_adjust_credit_limit(&envelope(
            "credit.account.adjust_limit",
            "credit-adjust-ok",
            ExecutionMode::Apply,
            AdjustCustomerCreditLimit {
                customer_id: customer.id,
                new_limit: dec!(4000.00),
                reason: "Annual B2B review".into(),
            },
            Some(EconomicCommitment {
                budget_id: Some("budget:credit-1".into()),
                amount: Some(Money::new(dec!(4000.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .expect("ok credit adjust");
    assert_eq!(ok_adjust.status, ExecutionStatus::Succeeded);
    let acct =
        db.credit().get_credit_account_by_customer(customer.id).expect("lookup").expect("account");
    assert_eq!(acct.credit_limit, dec!(4000.00));
    let status = executor.economic_budget_status("budget:credit-1").expect("status").unwrap();
    assert_eq!(status.committed.amount.parse::<Decimal>().unwrap(), dec!(6500.00));
}

#[test]
fn item_cost_set_and_average_enforce_observed_money_binding() {
    use stateset_core::{CostAccountingRepository, SetItemCost, UpdateAverageItemCost};

    let db = SqliteDatabase::in_memory().expect("in-memory db");
    let policy = KernelPolicy::new("finance-money-policy-1")
        .allow(
            "costs.item.set",
            KernelCommandPolicy::requiring(["costs.item.set"])
                .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
                .with_budget(),
        )
        .allow(
            "costs.item.average",
            KernelCommandPolicy::requiring(["costs.item.average"])
                .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
                .with_budget(),
        );
    let executor = db.kernel_executor(policy);
    provision_budget(&db, &executor, "budget:cost-1", dec!(500.00));

    let set_payload = SetItemCost {
        sku: "SKU-COST-1".into(),
        standard_cost: Some(dec!(45.00)),
        currency: Some(CurrencyCode::USD),
        ..Default::default()
    };

    // 1. Mismatched commitment ($5 declared vs $45 standard_cost) rejects and rolls back.
    let bad = executor
        .execute_set_item_cost(&envelope(
            "costs.item.set",
            "cost-set-mismatch",
            ExecutionMode::Apply,
            set_payload.clone(),
            money_commitment("budget:cost-1", dec!(5.00), CurrencyCode::USD),
        ))
        .expect("bad cost set");
    assert_eq!(bad.status, ExecutionStatus::Rejected);
    assert_eq!(bad.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.cost_accounting().get_item_cost("SKU-COST-1").expect("lookup").is_none());

    // 2. Exact commitment ($45) succeeds and persists item cost.
    let ok = executor
        .execute_set_item_cost(&envelope(
            "costs.item.set",
            "cost-set-ok",
            ExecutionMode::Apply,
            set_payload,
            money_commitment("budget:cost-1", dec!(45.00), CurrencyCode::USD),
        ))
        .expect("ok cost set");
    assert_eq!(ok.status, ExecutionStatus::Succeeded);

    // 3. Updating average cost with exact resulting average ($50.00 when 10 units @ $50 added to 0 stock) succeeds.
    let ok_avg = executor
        .execute_update_average_item_cost(&envelope(
            "costs.item.average",
            "cost-avg-ok",
            ExecutionMode::Apply,
            UpdateAverageItemCost {
                sku: "SKU-COST-1".into(),
                quantity: dec!(10),
                unit_cost: dec!(50.00),
            },
            money_commitment("budget:cost-1", dec!(50.00), CurrencyCode::USD),
        ))
        .expect("ok cost avg");
    assert_eq!(ok_avg.status, ExecutionStatus::Succeeded);
    let cost = db.cost_accounting().get_item_cost("SKU-COST-1").expect("lookup").expect("cost");
    assert_eq!(cost.average_cost, dec!(50.00));
}
