#![cfg(feature = "sqlite")]
//! Regression tests for Workstream 2 database correctness fixes:
//! - SQLite exact numeric ordering of `get_top_products` / `get_top_customers`
//! - Multi-location `get_demand_forecast` without Cartesian inflation
//! - `get_product_performance` prior-period growth, `get_customer_metrics` &
//!   `get_return_metrics` excluding cancelled/rejected records
//! - Full x402 cart checkout completion, DAI overflow rejection, real
//!   `valid_until`/`nonce`, and post-settlement cart mutation refusal
//! - Real credit aging buckets and customer `days_past_due`
//! - Exact decimal `PurchaseOrderFilter` `min_total`/`max_total`
//! - `AccountsPayableRepository::update_bill` status guard on paid/cancelled bills

use chrono::{Duration, Utc};
use rust_decimal_macros::dec;
use stateset_core::*;
use stateset_db::SqliteDatabase;
use uuid::Uuid;

fn make_customer(db: &SqliteDatabase, label: &str) -> CustomerId {
    db.customers()
        .create(CreateCustomer {
            email: format!("{label}-{}@example.com", Uuid::new_v4()),
            first_name: label.into(),
            last_name: "Test".into(),
            ..Default::default()
        })
        .expect("create customer")
        .id
}

#[test]
fn top_products_and_top_customers_sort_numerically_not_lexicographically() {
    let db = SqliteDatabase::in_memory().expect("sqlite");
    let revenues = [
        ("SKU-9", dec!(9.00)),
        ("SKU-20", dec!(20.00)),
        ("SKU-100", dec!(100.00)),
        ("SKU-1000", dec!(1000.00)),
        ("SKU-25000", dec!(25000.00)),
    ];

    for (sku, price) in revenues {
        let cust = make_customer(&db, sku);
        db.orders()
            .create(CreateOrder {
                customer_id: cust,
                items: vec![CreateOrderItem {
                    product_id: ProductId::new(),
                    sku: sku.into(),
                    name: sku.into(),
                    quantity: 1,
                    unit_price: price,
                    ..Default::default()
                }],
                ..Default::default()
            })
            .expect("create order");
    }

    let top_products = db
        .analytics()
        .get_top_products(AnalyticsQuery {
            period: Some(TimePeriod::Last30Days),
            limit: Some(2),
            ..Default::default()
        })
        .expect("top products");
    assert_eq!(top_products.len(), 2);
    assert_eq!(top_products[0].sku, "SKU-25000");
    assert_eq!(top_products[0].revenue, dec!(25000.00));
    assert_eq!(top_products[1].sku, "SKU-1000");
    assert_eq!(top_products[1].revenue, dec!(1000.00));

    let top_customers = db
        .analytics()
        .get_top_customers(AnalyticsQuery {
            period: Some(TimePeriod::Last30Days),
            limit: Some(2),
            ..Default::default()
        })
        .expect("top customers");
    assert_eq!(top_customers.len(), 2);
    assert_eq!(top_customers[0].total_spent, dec!(25000.00));
    assert_eq!(top_customers[1].total_spent, dec!(1000.00));
}

#[test]
fn demand_forecast_does_not_multiply_across_multiple_locations() {
    let db = SqliteDatabase::in_memory().expect("sqlite");
    let item = db
        .inventory()
        .create_item(CreateInventoryItem {
            sku: "MULTI-LOC-SKU".into(),
            name: "Multi-location Widget".into(),
            initial_quantity: Some(dec!(10)),
            location_id: Some(1),
            ..Default::default()
        })
        .expect("create item");

    // Stock two more locations: total available = 10 + 15 + 20 = 45
    let conn = db.conn().expect("conn");
    let now = Utc::now().to_rfc3339();
    for loc_id in [2_i64, 3_i64] {
        conn.execute(
            "INSERT OR IGNORE INTO inventory_locations (id, name, code) VALUES (?1, ?2, ?3)",
            rusqlite::params![loc_id, format!("Loc {loc_id}"), format!("LOC-{loc_id}")],
        )
        .expect("insert location");
    }
    conn.execute(
        "INSERT INTO inventory_balances (item_id, location_id, quantity_on_hand, quantity_allocated, quantity_available, version, updated_at) VALUES (?1, 2, '15', '0', '15', 1, ?2)",
        rusqlite::params![item.id, &now],
    )
    .expect("loc 2");
    conn.execute(
        "INSERT INTO inventory_balances (item_id, location_id, quantity_on_hand, quantity_allocated, quantity_available, version, updated_at) VALUES (?1, 3, '20', '0', '20', 1, ?2)",
        rusqlite::params![item.id, &now],
    )
    .expect("loc 3");

    // Two sale transactions totaling 30 units over 30 days -> exact avg_daily = 1
    conn.execute(
        "INSERT INTO inventory_transactions (item_id, location_id, transaction_type, quantity, created_at) VALUES (?1, 1, 'sale', '-12', ?2)",
        rusqlite::params![item.id, &now],
    )
    .expect("sale 1");
    conn.execute(
        "INSERT INTO inventory_transactions (item_id, location_id, transaction_type, quantity, created_at) VALUES (?1, 2, 'sale', '-18', ?2)",
        rusqlite::params![item.id, &now],
    )
    .expect("sale 2");
    drop(conn);

    let forecasts = db
        .analytics()
        .get_demand_forecast(Some(vec!["MULTI-LOC-SKU".into()]), 10)
        .expect("forecast");
    assert_eq!(forecasts.len(), 1);
    assert_eq!(forecasts[0].current_stock, dec!(45));
    assert_eq!(forecasts[0].average_daily_demand, dec!(1));
    assert_eq!(forecasts[0].forecasted_demand, dec!(10));
    assert_eq!(forecasts[0].days_until_stockout, Some(45));
}

#[test]
fn product_performance_reports_previous_period_and_metrics_exclude_cancelled() {
    let db = SqliteDatabase::in_memory().expect("sqlite");
    let cust = make_customer(&db, "perf");

    // Previous 30-day window order (40 days ago): 2 units @ 50 = 100
    let prev_order = db
        .orders()
        .create(CreateOrder {
            customer_id: cust,
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: "GROW-SKU".into(),
                name: "Growth Widget".into(),
                quantity: 2,
                unit_price: dec!(50.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("prev order");
    let prev_time = (Utc::now() - Duration::days(40)).to_rfc3339();
    db.conn()
        .expect("conn")
        .execute(
            "UPDATE orders SET created_at = ?1, order_date = ?1 WHERE id = ?2",
            [&prev_time, &prev_order.id.to_string()],
        )
        .expect("backdate");

    // Current period order: 4 units @ 50 = 200 (100% growth)
    db.orders()
        .create(CreateOrder {
            customer_id: cust,
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: "GROW-SKU".into(),
                name: "Growth Widget".into(),
                quantity: 4,
                unit_price: dec!(50.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("curr order");

    // Cancelled orders for a second customer should not count them as returning
    let cancel_cust = make_customer(&db, "cancel");
    for _ in 0..2 {
        let ord = db
            .orders()
            .create(CreateOrder {
                customer_id: cancel_cust,
                items: vec![CreateOrderItem {
                    product_id: ProductId::new(),
                    sku: "CANCEL-SKU".into(),
                    name: "Cancelled".into(),
                    quantity: 1,
                    unit_price: dec!(10.00),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .expect("cancel order");
        db.orders()
            .update(
                ord.id,
                UpdateOrder { status: Some(OrderStatus::Cancelled), ..Default::default() },
            )
            .expect("cancel");
    }

    let perf = db
        .analytics()
        .get_product_performance(AnalyticsQuery {
            period: Some(TimePeriod::Last30Days),
            ..Default::default()
        })
        .expect("product performance");
    let row = perf.iter().find(|p| p.sku == "GROW-SKU").expect("GROW-SKU present");
    assert_eq!(row.units_sold, 4);
    assert_eq!(row.previous_units_sold, 2);
    assert_eq!(row.revenue, dec!(200.00));
    assert_eq!(row.previous_revenue, dec!(100.00));
    assert_eq!(row.units_growth_percent, dec!(100));
    assert_eq!(row.revenue_growth_percent, dec!(100));

    let cm = db
        .analytics()
        .get_customer_metrics(AnalyticsQuery {
            period: Some(TimePeriod::Last30Days),
            ..Default::default()
        })
        .expect("customer metrics");
    // Only `cust` (2 non-cancelled orders) is returning; `cancel_cust` is excluded
    assert_eq!(cm.returning_customers, 1);
    assert_eq!(cm.average_orders_per_customer, dec!(2));
}

#[test]
fn x402_cart_checkout_links_intent_reconciles_settlement_and_rejects_overflow() {
    let db = SqliteDatabase::in_memory().expect("sqlite");
    let cust = make_customer(&db, "x402");
    let payee = "0x1111111111111111111111111111111111111111";
    let payer = "0x2222222222222222222222222222222222222222";

    // 1. DAI overflow (> u64::MAX at 18 decimals) refuses instead of returning amount = 0
    let dai_cart = db
        .carts()
        .create(CreateCart {
            customer_id: Some(cust),
            customer_email: Some("x402@example.com".into()),
            shipping_address: Some(CartAddress {
                first_name: "Ada".into(),
                last_name: "L".into(),
                company: None,
                line1: "1 Main St".into(),
                line2: None,
                city: "SF".into(),
                state: Some("CA".into()),
                postal_code: "94105".into(),
                country: "US".into(),
                phone: None,
                email: None,
            }),
            items: Some(vec![AddCartItem {
                sku: "DAI-BIG".into(),
                name: "Big DAI".into(),
                quantity: 1,
                unit_price: dec!(25.00),
                ..Default::default()
            }]),
            ..Default::default()
        })
        .expect("dai cart");
    db.carts()
        .set_x402_payment(
            dai_cart.id,
            SetCartX402Payment {
                payer_address: payer.into(),
                network: X402Network::Ethereum,
                asset: X402Asset::Dai,
            },
        )
        .expect("set x402 dai");
    assert!(matches!(
        db.carts().complete_with_x402(dai_cart.id, payee),
        Err(CommerceError::ValidationError(_))
    ));

    // 2. Normal USDC flow: PaymentRequired -> IntentCreated (real valid_until & nonce) -> Settled -> Completed
    let cart = db
        .carts()
        .create(CreateCart {
            customer_id: Some(cust),
            customer_email: Some("x402@example.com".into()),
            shipping_address: Some(CartAddress {
                first_name: "Ada".into(),
                last_name: "L".into(),
                company: None,
                line1: "1 Main St".into(),
                line2: None,
                city: "SF".into(),
                state: Some("CA".into()),
                postal_code: "94105".into(),
                country: "US".into(),
                phone: None,
                email: None,
            }),
            items: Some(vec![AddCartItem {
                sku: "USDC-ITEM".into(),
                name: "Widget".into(),
                quantity: 1,
                unit_price: dec!(10.00),
                ..Default::default()
            }]),
            ..Default::default()
        })
        .expect("usdc cart");
    db.carts()
        .set_x402_payment(
            cart.id,
            SetCartX402Payment {
                payer_address: payer.into(),
                network: X402Network::SetChain,
                asset: X402Asset::Usdc,
            },
        )
        .expect("set x402 usdc");

    let req = db.carts().complete_with_x402(cart.id, payee).expect("payment required");
    assert!(matches!(req, X402CheckoutResult::PaymentRequired(ref d) if d.amount == 10_000_000));

    let intent = db
        .x402_payment_intents()
        .create(CreateX402PaymentIntent {
            payer_address: payer.into(),
            payee_address: payee.into(),
            amount: 10_000_000,
            asset: X402Asset::Usdc,
            network: X402Network::SetChain,
            cart_id: Some(cart.id.into_uuid()),
            ..Default::default()
        })
        .expect("create linked intent");

    let created_res = db.carts().complete_with_x402(cart.id, payee).expect("intent created");
    match created_res {
        X402CheckoutResult::IntentCreated(data) => {
            assert_eq!(data.intent_id, intent.id);
            assert_eq!(data.valid_until, intent.valid_until);
            assert!(data.valid_until > 0);
            assert_eq!(data.nonce, intent.nonce);
        }
        other => panic!("expected IntentCreated, got {other:?}"),
    }

    // Mark settled directly and verify cart-mutation protection before finalizing
    db.conn()
        .expect("conn")
        .execute(
            "UPDATE x402_payment_intents SET status = 'settled' WHERE id = ?",
            [intent.id.to_string()],
        )
        .expect("mark settled");

    // Mutate cart total after settlement -> must refuse with Conflict!
    let extra = db
        .carts()
        .add_item(
            cart.id,
            AddCartItem {
                sku: "SNEAKY".into(),
                name: "Extra".into(),
                quantity: 1,
                unit_price: dec!(5.00),
                ..Default::default()
            },
        )
        .expect("add sneaky item");
    assert!(matches!(
        db.carts().complete_with_x402(cart.id, payee),
        Err(CommerceError::Conflict(_))
    ));

    // Remove sneaky item so cart matches settled intent again -> completes cleanly!
    db.carts().remove_item(extra.id).expect("remove sneaky");
    let completed = db.carts().complete_with_x402(cart.id, payee).expect("completed");
    assert!(
        matches!(completed, X402CheckoutResult::Completed(ref c) if c.total_charged == dec!(10.00))
    );
}

#[test]
fn credit_aging_and_summary_reflect_overdue_invoices() {
    let db = SqliteDatabase::in_memory().expect("sqlite");
    let cust = make_customer(&db, "credit");

    db.credit()
        .create_credit_account(CreateCreditAccount {
            customer_id: cust,
            credit_limit: dec!(10000),
            ..Default::default()
        })
        .expect("credit account");

    let now = Utc::now();
    let specs = [
        (now - Duration::days(15), dec!(100.00)),
        (now - Duration::days(45), dec!(200.00)),
        (now - Duration::days(75), dec!(300.00)),
        (now - Duration::days(120), dec!(400.00)),
    ];
    for (idx, (due_date, amt)) in specs.into_iter().enumerate() {
        let inv = db
            .invoices()
            .create(CreateInvoice {
                customer_id: cust,
                due_date: Some(due_date),
                items: vec![CreateInvoiceItem {
                    description: format!("Line {idx}"),
                    quantity: dec!(1),
                    unit_price: amt,
                    ..Default::default()
                }],
                ..Default::default()
            })
            .expect("create invoice");
        db.invoices().send(inv.id).expect("send invoice");
    }

    let summary = db.credit().get_customer_summary(cust).expect("summary").expect("exists");
    assert!(summary.oldest_due_date.is_some());
    assert!(summary.days_past_due >= 119);

    let report = db.credit().get_aging_report().expect("aging report");
    let (_, bucket) = report.into_iter().find(|(id, _)| *id == cust).expect("customer in report");
    assert_eq!(bucket.days_1_30, dec!(100.00));
    assert_eq!(bucket.days_31_60, dec!(200.00));
    assert_eq!(bucket.days_61_90, dec!(300.00));
    assert_eq!(bucket.days_over_90, dec!(400.00));
    assert_eq!(bucket.total, dec!(1000.00));
}

#[test]
fn purchase_order_filter_uses_exact_decimals_and_ap_update_bill_guards_terminal_status() {
    let db = SqliteDatabase::in_memory().expect("sqlite");
    let supplier = db
        .purchase_orders()
        .create_supplier(CreateSupplier { name: "Acme".into(), ..Default::default() })
        .expect("supplier");

    // Two totals above 2^53 where f64 collapses them to the same IEEE-754 double
    let lo = dec!(9007199254740992.00);
    let hi = dec!(9007199254740993.00);
    for total in [lo, hi] {
        db.purchase_orders()
            .create(CreatePurchaseOrder {
                supplier_id: supplier.id,
                items: vec![CreatePurchaseOrderItem {
                    sku: "BIG-SKU".into(),
                    name: "Big".into(),
                    quantity: dec!(1),
                    unit_cost: total,
                    ..Default::default()
                }],
                ..Default::default()
            })
            .expect("create po");
    }

    let filter = PurchaseOrderFilter { min_total: Some(hi), ..Default::default() };
    let listed = db.purchase_orders().list(filter.clone()).expect("list po");
    let counted = db.purchase_orders().count(filter).expect("count po");
    assert_eq!(listed.len(), 1);
    assert_eq!(counted, 1);
    assert_eq!(listed[0].total, hi);

    // AP bill update guard on Cancelled bill
    let bill = db
        .accounts_payable()
        .create_bill(CreateBill {
            supplier_id: supplier.id,
            due_date: Utc::now() + Duration::days(30),
            items: vec![CreateBillItem {
                description: "Widget".into(),
                quantity: dec!(1),
                unit_price: dec!(50.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .expect("bill");
    db.accounts_payable().cancel_bill(bill.id).expect("cancel bill");
    assert!(matches!(
        db.accounts_payable()
            .update_bill(bill.id, UpdateBill { memo: Some("tamper".into()), ..Default::default() }),
        Err(CommerceError::Conflict(_))
    ));
}
