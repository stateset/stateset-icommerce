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
