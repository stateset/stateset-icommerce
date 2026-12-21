//! The money a document is written with is the money it reads back with, on
//! whichever backend runs this.
//!
//! PostgreSQL rounds a value to the scale of its column when it is written,
//! without an error, and refuses one that does not fit the column's
//! precision. Order, purchase order, shipment, supplier and warranty claim
//! amounts sat in `DECIMAL(12, 2)` columns, so an amount in a three-decimal
//! currency (KWD, BHD, JOD, OMR, TND) lost its last digit and an amount of
//! 10^10 or more (a routine total in IDR, VND or KRW) was refused. SQLite
//! stores the same amounts as exact text, so the two backends disagreed about
//! the documents they held.

use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use stateset_core::*;
use stateset_db::Database;
use uuid::Uuid;

fn tag() -> String {
    Uuid::new_v4().simple().to_string()[..12].to_string()
}

fn currency(code: &str) -> CurrencyCode {
    code.parse().expect("currency code")
}

fn customer(db: &dyn Database) -> CustomerId {
    db.customers()
        .create(CreateCustomer {
            email: format!("exact-money-{}@example.com", Uuid::new_v4()),
            first_name: "Exact".into(),
            last_name: "Money".into(),
            ..Default::default()
        })
        .unwrap()
        .id
}

fn order(db: &dyn Database, code: &str, unit_price: Decimal, amounts: [Decimal; 3]) -> Order {
    let [tax, shipping, discount] = amounts;
    db.orders()
        .create(CreateOrder {
            customer_id: customer(db),
            currency: Some(currency(code)),
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: format!("EM-{}", tag()),
                name: "Exact money".into(),
                quantity: 2,
                unit_price,
                ..Default::default()
            }],
            tax_amount: Some(tax),
            shipping_amount: Some(shipping),
            discount_amount: Some(discount),
            ..Default::default()
        })
        .unwrap_or_else(|e| panic!("create {code} order: {e}"))
}

/// An order keeps its tax, shipping and discount as written, so the stored
/// row still adds up to its own total.
pub(crate) fn orders(db: &dyn Database) {
    for (code, unit_price, amounts) in [
        // One Kuwaiti fils is 0.001 KWD.
        ("KWD", dec!(4.125), [dec!(1.235), dec!(0.455), dec!(0.105)]),
        // 10^10 rupiah is about 600,000 US dollars.
        ("IDR", dec!(40000000000), [dec!(12500000000), dec!(10000000000), dec!(10000000001)]),
    ] {
        let [tax, shipping, discount] = amounts;
        let created = order(db, code, unit_price, amounts);
        let stored = db.orders().get(created.id).unwrap().expect("order is stored");
        assert_eq!(stored.tax_amount, tax, "{code} tax");
        assert_eq!(stored.shipping_amount, shipping, "{code} shipping");
        assert_eq!(stored.discount_amount, discount, "{code} discount");
        assert_eq!(
            stored.total_amount,
            unit_price * dec!(2) + tax + shipping - discount,
            "{code} total is lines + tax + shipping - discount"
        );
    }
}

/// A shipment keeps its cost and its insured value as written.
pub(crate) fn shipments(db: &dyn Database) {
    let order = order(db, "KWD", dec!(4.125), [dec!(0), dec!(0), dec!(0)]);
    for (cost, insured) in [(dec!(4.555), dec!(1250.125)), (dec!(12500000000), dec!(40000000000.5))]
    {
        let created = db
            .shipments()
            .create(CreateShipment {
                order_id: order.id,
                recipient_name: "Exact Money".into(),
                shipping_address: "1 Fils Street, Kuwait City".into(),
                shipping_cost: Some(cost),
                insurance_amount: Some(insured),
                ..Default::default()
            })
            .unwrap_or_else(|e| panic!("create shipment costing {cost}: {e}"));
        let stored = db.shipments().get(created.id).unwrap().expect("shipment is stored");
        assert_eq!(stored.shipping_cost, Some(cost), "shipping cost");
        assert_eq!(stored.insurance_amount, Some(insured), "insured value");
    }
}

fn supplier(db: &dyn Database, code: &str, minimum_order: Option<Decimal>) -> Supplier {
    db.purchase_orders()
        .create_supplier(CreateSupplier {
            name: format!("Exact money {}", tag()),
            currency: Some(currency(code)),
            minimum_order,
            ..Default::default()
        })
        .unwrap_or_else(|e| panic!("create {code} supplier: {e}"))
}

/// A supplier keeps its minimum order as written.
pub(crate) fn suppliers(db: &dyn Database) {
    for (code, minimum) in [("KWD", dec!(100.125)), ("IDR", dec!(25000000000))] {
        let created = supplier(db, code, Some(minimum));
        let stored =
            db.purchase_orders().get_supplier(created.id).unwrap().expect("supplier is stored");
        assert_eq!(stored.minimum_order, Some(minimum), "{code} minimum order");
    }
}

/// A purchase order keeps every line and header amount as written, so the
/// stored lines still add up to the stored total.
pub(crate) fn purchase_orders(db: &dyn Database) {
    for (code, quantity, unit_cost, line, header) in [
        (
            "KWD",
            dec!(3),
            dec!(1.234),
            [dec!(0.123), dec!(0.011)],
            [dec!(0.455), dec!(1.005), dec!(0.105)],
        ),
        (
            "IDR",
            dec!(1000),
            dec!(12500000),
            [dec!(1375000000), dec!(125000000)],
            [dec!(10000000000), dec!(10000000001), dec!(10000000002)],
        ),
    ] {
        let [line_tax, line_discount] = line;
        let [tax, shipping, discount] = header;
        let created = db
            .purchase_orders()
            .create(CreatePurchaseOrder {
                supplier_id: supplier(db, code, None).id,
                currency: Some(currency(code)),
                tax_amount: Some(tax),
                shipping_cost: Some(shipping),
                discount_amount: Some(discount),
                items: vec![CreatePurchaseOrderItem {
                    sku: format!("EM-{}", tag()),
                    name: "Exact money".into(),
                    quantity,
                    unit_cost,
                    tax_amount: Some(line_tax),
                    discount_amount: Some(line_discount),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .unwrap_or_else(|e| panic!("create {code} purchase order: {e}"));
        let stored =
            db.purchase_orders().get(created.id).unwrap().expect("purchase order is stored");

        let line_total = quantity * unit_cost - line_discount + line_tax;
        let stored_line = &stored.items[0];
        assert_eq!(stored_line.tax_amount, line_tax, "{code} line tax");
        assert_eq!(stored_line.discount_amount, line_discount, "{code} line discount");
        assert_eq!(stored_line.line_total, line_total, "{code} line total");
        assert_eq!(stored.subtotal, line_total, "{code} subtotal is the sum of its lines");
        assert_eq!(stored.tax_amount, tax, "{code} tax");
        assert_eq!(stored.shipping_cost, shipping, "{code} shipping");
        assert_eq!(stored.discount_amount, discount, "{code} discount");
        assert_eq!(
            stored.total,
            stored.subtotal + tax + shipping - discount,
            "{code} total is subtotal + tax + shipping - discount"
        );
    }
}

/// A warranty claim keeps its repair cost and refund as written.
pub(crate) fn warranty_claims(db: &dyn Database) {
    let repo = db.warranties();
    let warranty = repo
        .create(CreateWarranty {
            customer_id: customer(db),
            sku: Some(format!("EM-{}", tag())),
            ..Default::default()
        })
        .unwrap();
    for (repair, refund) in [(dec!(10.125), dec!(5.555)), (dec!(12500000000), dec!(40000000000.5))]
    {
        let claim = repo
            .create_claim(CreateWarrantyClaim {
                warranty_id: warranty.id,
                issue_description: "Stopped working".into(),
                ..Default::default()
            })
            .unwrap();
        repo.update_claim(
            claim.id,
            UpdateWarrantyClaim {
                repair_cost: Some(repair),
                refund_amount: Some(refund),
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("record a repair costing {repair}: {e}"));
        let stored = repo.get_claim(claim.id).unwrap().expect("claim is stored");
        assert_eq!(stored.repair_cost, Some(repair), "repair cost");
        assert_eq!(stored.refund_amount, Some(refund), "refund");
    }
}

// ---------------------------------------------------------------------------
// Amounts that are ordinary in a high-denomination currency. 150,000,000
// rupiah or dong is a few thousand US dollars; a `NUMERIC(12, 4)` column
// refuses 100,000,000 and above.
// ---------------------------------------------------------------------------

/// A supplier bill of 150,000,000 dong is recorded with its totals.
pub(crate) fn large_bill(db: &dyn Database) {
    let bill = db
        .accounts_payable()
        .create_bill(CreateBill {
            supplier_id: supplier(db, "VND", None).id,
            due_date: chrono::Utc::now() + chrono::Duration::days(30),
            currency: Some(currency("VND")),
            items: vec![CreateBillItem {
                description: "Packaging line".into(),
                quantity: dec!(1),
                unit_price: dec!(150000000),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap_or_else(|e| panic!("create a 150,000,000 VND bill: {e}"));
    let stored = db.accounts_payable().get_bill(bill.id).unwrap().expect("bill is stored");
    assert_eq!(stored.subtotal, dec!(150000000));
    assert_eq!(stored.total_amount, dec!(150000000));
    assert_eq!(stored.amount_due, dec!(150000000));
}

/// A gift card of 150,000,000 rupiah is issued with its balance.
pub(crate) fn large_gift_card(db: &dyn Database) {
    let card = db
        .gift_cards()
        .create(CreateGiftCard {
            code: None,
            initial_balance: dec!(150000000),
            currency: currency("IDR"),
            recipient_email: None,
            sender_name: None,
            message: None,
            expires_at: None,
        })
        .unwrap_or_else(|e| panic!("issue a 150,000,000 IDR gift card: {e}"));
    let stored = db.gift_cards().get(card.id).unwrap().expect("gift card is stored");
    assert_eq!(stored.initial_balance, dec!(150000000));
    assert_eq!(stored.current_balance, dec!(150000000));
}

/// A subscription plan priced at 150,000,000 rupiah a cycle keeps its price.
pub(crate) fn large_subscription_plan(db: &dyn Database) {
    let plan = db
        .subscriptions()
        .create_plan(CreateSubscriptionPlan {
            name: format!("Enterprise {}", tag()),
            price: dec!(150000000),
            setup_fee: Some(dec!(250000000)),
            currency: Some(currency("IDR")),
            ..Default::default()
        })
        .unwrap_or_else(|e| panic!("create a 150,000,000 IDR plan: {e}"));
    let stored = db.subscriptions().get_plan(plan.id).unwrap().expect("plan is stored");
    assert_eq!(stored.price, dec!(150000000));
    assert_eq!(stored.setup_fee, Some(dec!(250000000)));
}

/// Receiving 1,000 units at 150,000 rupiah each records a cost layer worth
/// 150,000,000.
pub(crate) fn large_cost_layer(db: &dyn Database) {
    let layer = db
        .cost_accounting()
        .create_cost_layer(CreateCostLayer {
            sku: format!("EM-{}", tag()),
            quantity: dec!(1000),
            unit_cost: dec!(150000),
            source_type: CostLayerSource::Purchase,
            source_id: None,
            lot_id: None,
            location_id: None,
        })
        .unwrap_or_else(|e| panic!("record a 150,000,000 IDR cost layer: {e}"));
    assert_eq!(layer.unit_cost, dec!(150000));
    assert_eq!(layer.total_cost, dec!(150000000));
}
