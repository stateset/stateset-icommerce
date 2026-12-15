#![cfg(feature = "postgres")]
//! Kernel executor economic money-binding & counterparty proofs (PostgreSQL).
//!
//! Mirrors `sqlite_kernel_finance_money_binding.rs` against a live PostgreSQL
//! database so `scripts/ci/run_postgres_parity_matrix.sh` auto-discovers and
//! proves SQLite/Postgres parity for ERP finance money & counterparty bindings.
//!
//! Requires `POSTGRES_URL` / `DATABASE_URL`; skipped otherwise.

use chrono::{Duration, Utc};
use rust_decimal_macros::dec;
use stateset_core::{
    CommandEnvelope, CreateBill, CreateBillItem, CreateGiftCard, CreateSupplier, CurrencyCode,
    EconomicBudget, EconomicCommitment, ExecutionMode, ExecutionStatus, KernelCommandPolicy,
    KernelPolicy, KernelPrincipal, Money, PrincipalKind,
};
use stateset_db::PostgresDatabase;
use uuid::Uuid;

fn postgres_url() -> Option<String> {
    stateset_test_utils::postgres_url()
}

async fn connect() -> Option<PostgresDatabase> {
    let url = postgres_url()?;
    Some(PostgresDatabase::connect(&url).await.expect("connect to postgres and run migrations"))
}

macro_rules! require_db {
    () => {
        match connect().await {
            Some(db) => db,
            None => {
                eprintln!("POSTGRES_URL or DATABASE_URL not set; skipping");
                return;
            }
        }
    };
}

fn principal(capability: &str) -> KernelPrincipal {
    KernelPrincipal {
        id: "agent:pg-finance-bot".into(),
        kind: PrincipalKind::Agent,
        tenant_id: Some("tenant:pg-1".into()),
        delegated_by: Some("user:cfo".into()),
        capabilities: vec![capability.into()],
    }
}

fn envelope<C>(
    command_type: &str,
    key: String,
    mode: ExecutionMode,
    payload: C,
    commitment: Option<EconomicCommitment>,
) -> CommandEnvelope<C> {
    let mut cmd = CommandEnvelope::preview(command_type, key, principal(command_type), payload);
    cmd.store_id = Some("store:pg-1".into());
    cmd.policy_version = Some("pg-finance-money-policy-1".into());
    cmd.mode = mode;
    cmd.commitment = commitment;
    cmd
}

#[tokio::test]
async fn pg_gift_card_and_ap_bill_enforce_money_budget_and_counterparty_binding() {
    let db = require_db!();
    let suffix = Uuid::new_v4();

    let approved_supplier = db
        .purchase_orders()
        .create_supplier_async(CreateSupplier {
            name: format!("PG Approved Vendor {suffix}"),
            ..Default::default()
        })
        .await
        .expect("approved supplier");
    let unapproved_supplier = db
        .purchase_orders()
        .create_supplier_async(CreateSupplier {
            name: format!("PG Shadow Vendor {suffix}"),
            ..Default::default()
        })
        .await
        .expect("unapproved supplier");

    let approved_cp = format!("supplier:{}", approved_supplier.id);
    let policy = KernelPolicy::new("pg-finance-money-policy-1")
        .allow(
            "gift_cards.create",
            KernelCommandPolicy::requiring(["gift_cards.create"])
                .with_max_amount(Money::new(dec!(200.00), CurrencyCode::USD))
                .with_budget(),
        )
        .allow(
            "ap.bill.create",
            KernelCommandPolicy::requiring(["ap.bill.create"])
                .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
                .with_budget()
                .for_counterparties([approved_cp.as_str()]),
        );

    let executor = db.kernel_executor(policy);
    let budget_id = format!("budget:pg-fin-{suffix}");
    let now = Utc::now();
    let budget = EconomicBudget::new(
        &budget_id,
        "agent:pg-finance-bot",
        Money::new(dec!(150.00), CurrencyCode::USD),
        now - Duration::minutes(1),
        now + Duration::days(1),
    )
    .for_scope("tenant:pg-1", "store:pg-1");
    executor.provision_economic_budget(&budget).await.expect("provision budget");

    // 1. Gift card mismatch must reject and roll back savepoint.
    let gc_code = format!("PG-GC-{suffix}");
    let gc_payload = CreateGiftCard {
        code: Some(gc_code.clone()),
        initial_balance: dec!(60.00),
        currency: CurrencyCode::USD,
        recipient_email: None,
        sender_name: None,
        message: None,
        expires_at: None,
    };
    let gc_mismatch = executor
        .execute_create_gift_card_async(&envelope(
            "gift_cards.create",
            format!("pg-gc-mismatch-{suffix}"),
            ExecutionMode::Apply,
            gc_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(10.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: None,
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("gc mismatch");
    assert_eq!(gc_mismatch.status, ExecutionStatus::Rejected);
    assert_eq!(gc_mismatch.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));
    assert!(db.gift_cards().get_by_code_async(&gc_code).await.expect("get").is_none());

    // 2. AP bill targeting unapproved supplier while declaring approved supplier must reject and roll back.
    let bad_bill = CreateBill {
        supplier_id: unapproved_supplier.id,
        due_date: now + Duration::days(30),
        currency: Some(CurrencyCode::USD),
        items: vec![CreateBillItem {
            description: "Shadow item".into(),
            quantity: dec!(1),
            unit_price: dec!(50.00),
            ..Default::default()
        }],
        ..Default::default()
    };
    let spoofed = executor
        .execute_create_bill_async(&envelope(
            "ap.bill.create",
            format!("pg-bill-spoof-{suffix}"),
            ExecutionMode::Apply,
            bad_bill,
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(50.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(approved_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("bill spoof");
    assert_eq!(spoofed.status, ExecutionStatus::Rejected);
    assert_eq!(spoofed.error_code.as_deref(), Some("kernel.commitment_counterparty_mismatch"));

    // 3. Approved AP bill ($100) succeeds and debits budget ($50 remaining).
    let good_bill = CreateBill {
        supplier_id: approved_supplier.id,
        due_date: now + Duration::days(30),
        currency: Some(CurrencyCode::USD),
        items: vec![CreateBillItem {
            description: "Approved item".into(),
            quantity: dec!(2),
            unit_price: dec!(50.00),
            ..Default::default()
        }],
        ..Default::default()
    };
    let bill_ok = executor
        .execute_create_bill_async(&envelope(
            "ap.bill.create",
            format!("pg-bill-ok-{suffix}"),
            ExecutionMode::Apply,
            good_bill,
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(100.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(approved_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("bill ok");
    assert_eq!(bill_ok.status, ExecutionStatus::Succeeded);
    let created_bill = bill_ok.result.expect("bill result");
    assert!(db.accounts_payable().get_bill_async(created_bill.id).await.expect("get").is_some());

    // 4. Subsequent $60 gift card exceeds remaining $50 budget and must roll back.
    let gc_over = executor
        .execute_create_gift_card_async(&envelope(
            "gift_cards.create",
            format!("pg-gc-over-{suffix}"),
            ExecutionMode::Apply,
            gc_payload,
            Some(EconomicCommitment {
                budget_id: Some(budget_id),
                amount: Some(Money::new(dec!(60.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: None,
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("gc over budget");
    assert_eq!(gc_over.status, ExecutionStatus::Rejected);
    assert_eq!(gc_over.error_code.as_deref(), Some("kernel.budget_exceeded"));
    assert!(db.gift_cards().get_by_code_async(&gc_code).await.expect("get").is_none());
}

#[tokio::test]
async fn pg_payment_obligation_and_transfer_quantity_binding_parity() {
    use stateset_core::{
        CreateLocation, CreatePaymentObligation, CreateProduct, CreateProductVariant,
        CreateTransferOrder, CreateTransferOrderItem, CreateWarehouse, PayObligation, WarehouseId,
        WarehouseType,
    };

    let Some(url) = std::env::var("DATABASE_URL").ok() else {
        return;
    };
    let db = PostgresDatabase::connect(&url).await.expect("connect postgres");

    let suffix = Uuid::new_v4();
    let supplier = db
        .purchase_orders()
        .create_supplier_async(CreateSupplier {
            name: format!("PG Obligation Vendor {suffix}"),
            ..Default::default()
        })
        .await
        .expect("supplier");
    let supplier_cp = format!("supplier:{}", supplier.id);

    let policy = KernelPolicy::new("pg-finance-money-policy-1")
        .allow(
            "payment_obligations.create",
            KernelCommandPolicy::requiring(["payment_obligations.create"])
                .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
                .for_counterparties([supplier_cp.clone()])
                .with_budget(),
        )
        .allow(
            "payment_obligations.record_payment",
            KernelCommandPolicy::requiring(["payment_obligations.record_payment"])
                .with_max_amount(Money::new(dec!(500.00), CurrencyCode::USD))
                .for_counterparties([supplier_cp.clone()])
                .with_budget(),
        )
        .allow(
            "transfers.create",
            KernelCommandPolicy::requiring(["transfers.create"]).with_max_quantity(dec!(10)),
        );
    let executor = db.kernel_executor(policy);

    let now = Utc::now();
    let budget_id = format!("budget:pg-obl-{suffix}");
    let budget = EconomicBudget::new(
        budget_id.clone(),
        "agent:pg-finance-bot",
        Money::new(dec!(300.00), CurrencyCode::USD),
        now - Duration::minutes(1),
        now + Duration::days(1),
    )
    .for_scope("tenant:pg-1", "store:pg-1");
    executor.provision_economic_budget(&budget).await.expect("provision budget");

    let obl_payload = CreatePaymentObligation {
        supplier_id: supplier.id,
        purchase_order_id: None,
        amount: dec!(120.00),
        currency: Some(CurrencyCode::USD),
        due_date: (now + Duration::days(30)).date_naive(),
        notes: None,
    };

    let mismatch = executor
        .execute_create_payment_obligation_async(&envelope(
            "payment_obligations.create",
            format!("pg-obl-mismatch-{suffix}"),
            ExecutionMode::Apply,
            obl_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(10.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(supplier_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("mismatch obl");
    assert_eq!(mismatch.status, ExecutionStatus::Rejected);
    assert_eq!(mismatch.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));

    let created = executor
        .execute_create_payment_obligation_async(&envelope(
            "payment_obligations.create",
            format!("pg-obl-ok-{suffix}"),
            ExecutionMode::Apply,
            obl_payload,
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(120.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(supplier_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("create obl");
    assert_eq!(created.status, ExecutionStatus::Succeeded);
    let obl = created.result.expect("obl result");

    let paid = executor
        .execute_record_payment_obligation_payment_async(&envelope(
            "payment_obligations.record_payment",
            format!("pg-obl-pay-{suffix}"),
            ExecutionMode::Apply,
            PayObligation { id: obl.id, amount: dec!(80.00) },
            Some(EconomicCommitment {
                budget_id: Some(budget_id),
                amount: Some(Money::new(dec!(80.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(supplier_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("pay obl");
    assert_eq!(paid.status, ExecutionStatus::Succeeded);

    // Quantity binding parity on transfers.create.
    let sku = format!("PG-SKU-{suffix}");
    let product = db
        .products()
        .create_async(CreateProduct {
            name: format!("PG Transfer Widget {suffix}"),
            variants: Some(vec![CreateProductVariant {
                sku: sku.clone(),
                price: dec!(10.00),
                ..Default::default()
            }]),
            ..Default::default()
        })
        .await
        .expect("product");
    let wh = db
        .warehouse()
        .create_warehouse_async(CreateWarehouse {
            code: format!("PG-WH-{}", &suffix.to_string()[..8]),
            name: "PG Main Warehouse".into(),
            warehouse_type: WarehouseType::Distribution,
            ..Default::default()
        })
        .await
        .expect("warehouse");
    let loc_src = db
        .warehouse()
        .create_location_async(CreateLocation {
            warehouse_id: wh.id,
            code: Some(format!("SRC-{}", &suffix.to_string()[..8])),
            ..Default::default()
        })
        .await
        .expect("src loc");
    let loc_dst = db
        .warehouse()
        .create_location_async(CreateLocation {
            warehouse_id: wh.id,
            code: Some(format!("DST-{}", &suffix.to_string()[..8])),
            is_receivable: Some(true),
            ..Default::default()
        })
        .await
        .expect("dst loc");

    let transfer_payload = CreateTransferOrder {
        source_warehouse_id: WarehouseId::new(),
        destination_warehouse_id: WarehouseId::new(),
        source_location_id: loc_src.id,
        destination_location_id: loc_dst.id,
        items: vec![CreateTransferOrderItem {
            sku,
            product_id: product.id,
            lot_id: None,
            quantity: dec!(6),
        }],
        expected_at: None,
        notes: None,
    };

    let qty_bad = executor
        .execute_create_transfer_order_async(&envelope(
            "transfers.create",
            format!("pg-transfer-bad-{suffix}"),
            ExecutionMode::Apply,
            transfer_payload.clone(),
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("1".into()),
                evidence: vec![],
            }),
        ))
        .await
        .expect("bad qty transfer");
    assert_eq!(qty_bad.status, ExecutionStatus::Rejected);
    assert_eq!(qty_bad.error_code.as_deref(), Some("kernel.commitment_quantity_mismatch"));

    let qty_ok = executor
        .execute_create_transfer_order_async(&envelope(
            "transfers.create",
            format!("pg-transfer-ok-{suffix}"),
            ExecutionMode::Apply,
            transfer_payload,
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("6".into()),
                evidence: vec![],
            }),
        ))
        .await
        .expect("ok qty transfer");
    assert_eq!(qty_ok.status, ExecutionStatus::Succeeded);
}

#[tokio::test]
async fn pg_inventory_adjust_and_ar_credit_memo_binding_parity() {
    use stateset_core::{
        AdjustInventory, ApplyCreditMemo, CreateCreditMemo, CreateCustomer, CreateInventoryItem,
        CreateInvoice, CreateInvoiceItem, CreditMemoReason,
    };

    let db = require_db!();
    let suffix = Uuid::new_v4();
    let sku = format!("PG-ADJ-{}", &suffix.to_string()[..8]);

    db.inventory()
        .create_item_async(CreateInventoryItem {
            sku: sku.clone(),
            name: "PG Quantity Bound Widget".into(),
            initial_quantity: Some(dec!(100)),
            ..Default::default()
        })
        .await
        .expect("pg inventory item");

    let customer = db
        .customers()
        .create_async(CreateCustomer {
            email: format!("pg-ar-cm-{suffix}@example.com"),
            first_name: "Pg".into(),
            last_name: "Credit".into(),
            ..Default::default()
        })
        .await
        .expect("pg customer");
    let invoice = db
        .invoices()
        .create_async(CreateInvoice {
            customer_id: customer.id,
            currency: Some(CurrencyCode::USD),
            items: vec![CreateInvoiceItem {
                description: "PG Consulting".into(),
                quantity: dec!(1),
                unit_price: dec!(200.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .await
        .expect("pg invoice");
    db.invoices().send_async(invoice.id.into()).await.expect("send pg invoice");

    let customer_cp = format!("customer:{}", customer.id);
    let budget_id = format!("budget:pg-ar-cm-{suffix}");
    let policy = KernelPolicy::new("pg-finance-money-policy-1")
        .allow(
            "inventory.adjust",
            KernelCommandPolicy::requiring(["inventory.adjust"]).with_max_quantity(dec!(50)),
        )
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
        );
    let executor = db.kernel_executor(policy);
    let now = Utc::now();
    let budget = EconomicBudget::new(
        &budget_id,
        "agent:pg-finance-bot",
        Money::new(dec!(300.00), CurrencyCode::USD),
        now - Duration::minutes(1),
        now + Duration::days(1),
    )
    .for_scope("tenant:pg-1", "store:pg-1");
    executor.provision_economic_budget(&budget).await.expect("provision pg budget");

    // 1. inventory.adjust mismatch rolls back stock on Postgres.
    let adj_payload = AdjustInventory {
        sku: sku.clone(),
        location_id: None,
        quantity: dec!(-12),
        reason: "pg shrinkage".into(),
        reference_type: None,
        reference_id: None,
    };
    let adj_bad = executor
        .execute_adjust_inventory_async(&envelope(
            "inventory.adjust",
            format!("pg-adj-bad-{suffix}"),
            ExecutionMode::Apply,
            adj_payload.clone(),
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("1".into()),
                evidence: vec![],
            }),
        ))
        .await
        .expect("bad pg adjust");
    assert_eq!(adj_bad.status, ExecutionStatus::Rejected);
    assert_eq!(adj_bad.error_code.as_deref(), Some("kernel.commitment_quantity_mismatch"));
    assert_eq!(
        db.inventory().get_stock_async(&sku).await.expect("stock").unwrap().total_on_hand,
        dec!(100)
    );

    let adj_ok = executor
        .execute_adjust_inventory_async(&envelope(
            "inventory.adjust",
            format!("pg-adj-ok-{suffix}"),
            ExecutionMode::Apply,
            adj_payload,
            Some(EconomicCommitment {
                budget_id: None,
                amount: None,
                asset_amount: None,
                counterparty_id: None,
                quantity: Some("12".into()),
                evidence: vec![],
            }),
        ))
        .await
        .expect("ok pg adjust");
    assert_eq!(adj_ok.status, ExecutionStatus::Succeeded);
    assert_eq!(
        db.inventory().get_stock_async(&sku).await.expect("stock").unwrap().total_on_hand,
        dec!(88)
    );

    // 2. ar.credit_memo.create mismatch rolls back, truthful commitment succeeds.
    let cm_payload = CreateCreditMemo {
        customer_id: customer.id.into_uuid(),
        original_invoice_id: Some(invoice.id.into_uuid()),
        reason: CreditMemoReason::PricingError,
        amount: dec!(40.00),
        notes: Some("pg credit".into()),
    };
    let cm_bad = executor
        .execute_create_credit_memo_async(&envelope(
            "ar.credit_memo.create",
            format!("pg-cm-bad-{suffix}"),
            ExecutionMode::Apply,
            cm_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(5.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("bad pg cm");
    assert_eq!(cm_bad.status, ExecutionStatus::Rejected);
    assert_eq!(cm_bad.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));

    let cm_ok = executor
        .execute_create_credit_memo_async(&envelope(
            "ar.credit_memo.create",
            format!("pg-cm-ok-{suffix}"),
            ExecutionMode::Apply,
            cm_payload,
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(40.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("ok pg cm");
    assert_eq!(cm_ok.status, ExecutionStatus::Succeeded);
    let cm = cm_ok.result.expect("pg credit memo");

    // 3. ar.credit_memo.apply truthful commitment succeeds.
    let apply_ok = executor
        .execute_apply_credit_memo_async(&envelope(
            "ar.credit_memo.apply",
            format!("pg-cm-apply-ok-{suffix}"),
            ExecutionMode::Apply,
            ApplyCreditMemo {
                credit_memo_id: cm.id,
                invoice_id: invoice.id.into_uuid(),
                amount: dec!(40.00),
            },
            Some(EconomicCommitment {
                budget_id: Some(budget_id),
                amount: Some(Money::new(dec!(40.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("ok pg cm apply");
    assert_eq!(apply_ok.status, ExecutionStatus::Succeeded);
}

#[tokio::test]
async fn pg_export_verifiable_sha384_state_proof_offline_parity() {
    use stateset_db::kernel::{
        STATE_PROOF_HASH_ALGORITHM, STATE_PROOF_SCHEMA_VERSION, verify_state_proof_offline,
    };

    let db = require_db!();
    let proof = db
        .export_verifiable_state_proof_async(Some("store:pg-parity"))
        .await
        .expect("pg verifiable state proof");
    assert_eq!(proof.schema_version, STATE_PROOF_SCHEMA_VERSION);
    assert_eq!(proof.hash_algorithm, STATE_PROOF_HASH_ALGORITHM);
    assert_eq!(proof.leaves.len(), 4);
    assert_eq!(proof.merkle_root_sha384.len(), 96);

    let verified = verify_state_proof_offline(&proof);
    assert!(verified.valid, "pg state proof failed offline verify: {:?}", verified.errors);
}

#[tokio::test]
async fn pg_credit_account_and_item_cost_enforce_money_and_counterparty_binding() {
    use stateset_core::{
        AdjustCustomerCreditLimit, CreateCreditAccount, CreateCustomer, SetItemCost,
        UpdateAverageItemCost,
    };

    let db = require_db!();
    let suffix = Uuid::new_v4();
    let now = Utc::now();

    let customer = db
        .customers()
        .create_async(CreateCustomer {
            email: format!("pg-credit-{suffix}@example.com"),
            first_name: "Grace".into(),
            last_name: "Postgres".into(),
            ..Default::default()
        })
        .await
        .expect("pg customer");
    let customer_cp = format!("customer:{}", customer.id);

    let policy = KernelPolicy::new("pg-finance-money-policy-1")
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
        )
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
    let budget_id = format!("budget:pg-credit-cost-{suffix}");
    let budget = EconomicBudget::new(
        budget_id.clone(),
        "agent:pg-finance-bot",
        Money::new(dec!(20000.00), CurrencyCode::USD),
        now - Duration::minutes(1),
        now + Duration::days(1),
    )
    .for_scope("tenant:pg-1", "store:pg-1");
    executor.provision_economic_budget(&budget).await.expect("provision budget");

    // 1. credit.account.create mismatch rejects & rolls back
    let create_payload = CreateCreditAccount {
        customer_id: customer.id,
        credit_limit: dec!(2500.00),
        currency: Some(CurrencyCode::USD),
        payment_terms: Some("Net 30".into()),
        risk_rating: None,
        notes: None,
    };
    let bad_credit = executor
        .execute_create_credit_account_async(&envelope(
            "credit.account.create",
            format!("pg-credit-mismatch-{suffix}"),
            ExecutionMode::Apply,
            create_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(100.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("bad pg credit");
    assert_eq!(bad_credit.status, ExecutionStatus::Rejected);
    assert_eq!(bad_credit.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));

    // 2. credit.account.create exact match succeeds
    let ok_credit = executor
        .execute_create_credit_account_async(&envelope(
            "credit.account.create",
            format!("pg-credit-ok-{suffix}"),
            ExecutionMode::Apply,
            create_payload,
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(2500.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp.clone()),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("ok pg credit");
    assert_eq!(ok_credit.status, ExecutionStatus::Succeeded);

    // 3. credit.account.adjust_limit exact match succeeds
    let ok_adjust = executor
        .execute_adjust_credit_limit_async(&envelope(
            "credit.account.adjust_limit",
            format!("pg-credit-adjust-ok-{suffix}"),
            ExecutionMode::Apply,
            AdjustCustomerCreditLimit {
                customer_id: customer.id,
                new_limit: dec!(4000.00),
                reason: "PG B2B credit review".into(),
            },
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(4000.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: Some(customer_cp),
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("ok pg credit adjust");
    assert_eq!(ok_adjust.status, ExecutionStatus::Succeeded);

    // 4. costs.item.set mismatch rejects, exact succeeds, costs.item.average succeeds
    let sku = format!("PG-COST-{suffix}");
    let set_payload = SetItemCost {
        sku: sku.clone(),
        standard_cost: Some(dec!(45.00)),
        currency: Some(CurrencyCode::USD),
        ..Default::default()
    };
    let bad_cost = executor
        .execute_set_item_cost_async(&envelope(
            "costs.item.set",
            format!("pg-cost-mismatch-{suffix}"),
            ExecutionMode::Apply,
            set_payload.clone(),
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(5.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: None,
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("bad pg cost");
    assert_eq!(bad_cost.status, ExecutionStatus::Rejected);
    assert_eq!(bad_cost.error_code.as_deref(), Some("kernel.commitment_amount_mismatch"));

    let ok_cost = executor
        .execute_set_item_cost_async(&envelope(
            "costs.item.set",
            format!("pg-cost-ok-{suffix}"),
            ExecutionMode::Apply,
            set_payload,
            Some(EconomicCommitment {
                budget_id: Some(budget_id.clone()),
                amount: Some(Money::new(dec!(45.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: None,
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("ok pg cost");
    assert_eq!(ok_cost.status, ExecutionStatus::Succeeded);

    let ok_avg = executor
        .execute_update_average_item_cost_async(&envelope(
            "costs.item.average",
            format!("pg-cost-avg-ok-{suffix}"),
            ExecutionMode::Apply,
            UpdateAverageItemCost { sku, quantity: dec!(10), unit_cost: dec!(50.00) },
            Some(EconomicCommitment {
                budget_id: Some(budget_id),
                amount: Some(Money::new(dec!(50.00), CurrencyCode::USD).to_wire()),
                asset_amount: None,
                counterparty_id: None,
                quantity: None,
                evidence: vec![],
            }),
        ))
        .await
        .expect("ok pg cost avg");
    assert_eq!(ok_avg.status, ExecutionStatus::Succeeded);
}
