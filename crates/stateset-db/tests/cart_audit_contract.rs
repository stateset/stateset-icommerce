//! Transactional mutation-evidence contracts for Carts & Checkout.
//!
//! Verifies that every cart write path emits PII-free `kernel_outbox` facts
//! (`tier = recorded`) inside the same transaction as the business mutation,
//! never leaks customer PII or payment tokens into outbox payloads, and rolls
//! back cleanly under both explicit abort errors and silent `RAISE(IGNORE)`
//! trigger suppression.
#![cfg(feature = "sqlite")]

use rust_decimal_macros::dec;
use serde_json::Value;
use stateset_core::{
    AddCartItem, CartAddress, CartRepository, CartStatus, CreateCart, CreateCouponCode,
    CreateCustomer, CreatePromotion, CurrencyCode, CustomerRepository, PromotionTarget,
    PromotionTrigger, PromotionType, SetCartPayment, SetCartShipping, SetCartX402Payment,
    UpdateCart, UpdateCartItem, X402Asset, X402Network,
};
use stateset_db::SqliteDatabase;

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
            "DROP TRIGGER IF EXISTS block_cart_fact;
             CREATE TRIGGER block_cart_fact BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = '{event_type}'
             BEGIN SELECT {refusal}; END;"
        ))
        .unwrap();
}

fn remove_outbox_blocker(db: &SqliteDatabase) {
    db.conn().unwrap().execute_batch("DROP TRIGGER IF EXISTS block_cart_fact").unwrap();
}

fn sample_address() -> CartAddress {
    CartAddress {
        first_name: "Ada".into(),
        last_name: "Lovelace".into(),
        company: Some("Analytical Engines Ltd".into()),
        line1: "42 Secret Street".into(),
        line2: None,
        city: "London".into(),
        state: Some("LN".into()),
        postal_code: "SW1A 1AA".into(),
        country: "GB".into(),
        phone: Some("+44-555-0199".into()),
        email: Some("ada-addr@example.com".into()),
    }
}

#[test]
fn sqlite_cart_full_lifecycle_emits_pii_free_facts_and_rolls_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "cart-owner@example.com".into(),
            first_name: "Ada".into(),
            last_name: "Lovelace".into(),
            ..Default::default()
        })
        .unwrap();

    let promo = db
        .promotions()
        .create(CreatePromotion {
            name: "Cart 10% Off".into(),
            promotion_type: PromotionType::PercentageOff,
            trigger: PromotionTrigger::CouponCode,
            target: PromotionTarget::Order,
            percentage_off: Some(dec!(0.10)),
            ..Default::default()
        })
        .unwrap();
    db.promotions().activate(promo.id).unwrap();
    db.promotions()
        .create_coupon(CreateCouponCode {
            promotion_id: promo.id,
            code: "CART10".into(),
            usage_limit: None,
            per_customer_limit: None,
            starts_at: None,
            ends_at: None,
            metadata: None,
        })
        .unwrap();

    // 1. Create blocked (ABORT and silent RAISE(IGNORE)) -> rollback leaves no cart rows
    for silently in [false, true] {
        install_outbox_blocker(&db, "carts.created.v1", silently);
        let err = db.carts().create(CreateCart {
            customer_id: Some(customer.id),
            customer_email: Some("secret-cart@example.com".into()),
            customer_name: Some("Secret Shopper".into()),
            currency: Some(CurrencyCode::USD),
            notes: Some("Private gift note".into()),
            ..Default::default()
        });
        assert!(err.is_err(), "cart create must fail when outbox refuses (silently={silently})");
        remove_outbox_blocker(&db);
        assert!(db.carts().for_customer(customer.id).unwrap().is_empty());
    }

    // 2. Create cart cleanly
    let cart = db
        .carts()
        .create(CreateCart {
            customer_id: Some(customer.id),
            customer_email: Some("secret-cart@example.com".into()),
            customer_name: Some("Secret Shopper".into()),
            currency: Some(CurrencyCode::USD),
            notes: Some("Private gift note".into()),
            ..Default::default()
        })
        .unwrap();

    // 3. Add, update, remove, clear items
    let item = db
        .carts()
        .add_item(
            cart.id,
            AddCartItem {
                sku: "WIDGET-001".into(),
                name: "Widget".into(),
                quantity: 2,
                unit_price: dec!(25.00),
                ..Default::default()
            },
        )
        .unwrap();

    // Update item rollback test
    install_outbox_blocker(&db, "cart.item_updated", false);
    assert!(
        db.carts()
            .update_item(item.id, UpdateCartItem { quantity: Some(5), ..Default::default() })
            .is_err()
    );
    remove_outbox_blocker(&db);
    assert_eq!(db.carts().get_item(item.id).unwrap().unwrap().quantity, 2);

    db.carts()
        .update_item(item.id, UpdateCartItem { quantity: Some(3), ..Default::default() })
        .unwrap();

    let item2 = db
        .carts()
        .add_item(
            cart.id,
            AddCartItem {
                sku: "GADGET-002".into(),
                name: "Gadget".into(),
                quantity: 1,
                unit_price: dec!(10.00),
                ..Default::default()
            },
        )
        .unwrap();
    db.carts().remove_item(item2.id).unwrap();

    // 4. Update, addresses, shipping, payment (token must NEVER leak!), x402, discount, tax, inventory, status
    db.carts()
        .update(
            cart.id,
            UpdateCart {
                customer_email: Some("updated-secret@example.com".into()),
                notes: Some("Another private note".into()),
                ..Default::default()
            },
        )
        .unwrap();
    db.carts().set_shipping_address(cart.id, sample_address()).unwrap();
    db.carts().set_billing_address(cart.id, sample_address()).unwrap();
    db.carts()
        .set_shipping(
            cart.id,
            SetCartShipping {
                shipping_address: sample_address(),
                shipping_method: Some("express".into()),
                shipping_carrier: Some("UPS".into()),
                shipping_amount: Some(dec!(9.99)),
            },
        )
        .unwrap();
    db.carts()
        .set_payment(
            cart.id,
            SetCartPayment {
                payment_method: "card".into(),
                payment_token: Some("tok_super_secret_cart_token".into()),
                billing_address: None,
            },
        )
        .unwrap();
    db.carts()
        .set_x402_payment(
            cart.id,
            SetCartX402Payment {
                payer_address: "0xdeadbeefcafebabe".into(),
                network: X402Network::SetChain,
                asset: X402Asset::Usdc,
            },
        )
        .unwrap();
    db.carts().apply_discount(cart.id, "CART10").unwrap();
    db.carts().remove_discount(cart.id).unwrap();
    db.carts().set_tax(cart.id, dec!(6.00)).unwrap();
    db.carts().recalculate(cart.id).unwrap();
    db.carts().reserve_inventory(cart.id).unwrap();
    db.carts().release_inventory(cart.id).unwrap();
    db.carts().mark_ready_for_payment(cart.id).unwrap();
    db.carts().begin_checkout(cart.id).unwrap();
    db.carts().cancel(cart.id).unwrap();

    // Verify all emitted facts for this cart
    let facts = load_facts(&db, "cart", &cart.id.to_string());
    let event_types: Vec<&str> = facts.iter().map(|f| f.event_type.as_str()).collect();
    assert_eq!(
        event_types,
        vec![
            "carts.created.v1",
            "carts.item_added.v1",
            "cart.item_updated",
            "carts.item_added.v1",
            "cart.item_removed",
            "cart.updated",
            "carts.shipping_address_set.v1",
            "cart.billing_address_set",
            "cart.shipping_set",
            "carts.payment_method_set.v1",
            "cart.x402_payment_set",
            "carts.coupon_applied.v1",
            "cart.discount_removed",
            "cart.tax_set",
            "cart.recalculated",
            "cart.inventory_reserved",
            "cart.inventory_released",
            "cart.status_changed",
            "cart.status_changed",
            "cart.status_changed",
        ]
    );
    for fact in &facts {
        assert_eq!(fact.tier, "recorded");
        let serialized = fact.payload.to_string();
        assert!(!serialized.contains("secret-cart@example.com"), "email leaked: {serialized}");
        assert!(!serialized.contains("updated-secret@example.com"), "email leaked: {serialized}");
        assert!(!serialized.contains("Secret Shopper"), "name leaked: {serialized}");
        assert!(!serialized.contains("Private gift note"), "notes leaked: {serialized}");
        assert!(!serialized.contains("42 Secret Street"), "address line1 leaked: {serialized}");
        assert!(!serialized.contains("tok_super_secret_cart_token"), "token leaked: {serialized}");
        assert!(!serialized.contains("0xdeadbeefcafebabe"), "payer address leaked: {serialized}");
    }

    // 5. Clear items, abandon, expire, get_expired, delete & atomic batch operations
    let batch_carts = db
        .carts()
        .create_batch_atomic(vec![
            CreateCart {
                customer_id: Some(customer.id),
                currency: Some(CurrencyCode::USD),
                expires_in_minutes: Some(-10),
                ..Default::default()
            },
            CreateCart {
                customer_id: Some(customer.id),
                currency: Some(CurrencyCode::USD),
                ..Default::default()
            },
        ])
        .unwrap();
    assert_eq!(batch_carts.len(), 2);

    // get_expired transitions the expired cart and emits cart.status_changed
    let expired = db.carts().get_expired().unwrap();
    assert!(expired.iter().any(|c| c.id == batch_carts[0].id && c.status == CartStatus::Expired));
    let expired_facts = load_facts(&db, "cart", &batch_carts[0].id.to_string());
    assert_eq!(
        expired_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["carts.created.v1", "cart.status_changed"]
    );

    // clear_items + abandon + update_batch_atomic + delete_batch_atomic
    db.carts()
        .add_item(
            batch_carts[1].id,
            AddCartItem {
                sku: "BATCH-SKU".into(),
                name: "Batch Item".into(),
                quantity: 1,
                unit_price: dec!(15.00),
                ..Default::default()
            },
        )
        .unwrap();
    db.carts().clear_items(batch_carts[1].id).unwrap();
    db.carts()
        .update_batch_atomic(vec![(
            batch_carts[1].id,
            UpdateCart { notes: Some("Batch note".into()), ..Default::default() },
        )])
        .unwrap();
    db.carts().abandon(batch_carts[1].id).unwrap();

    // Atomic delete rollback test
    install_outbox_blocker(&db, "cart.deleted", true);
    assert!(db.carts().delete_batch_atomic(vec![batch_carts[0].id, batch_carts[1].id]).is_err());
    remove_outbox_blocker(&db);
    assert!(db.carts().get(batch_carts[0].id).unwrap().is_some());
    assert!(db.carts().get(batch_carts[1].id).unwrap().is_some());

    db.carts().delete_batch_atomic(vec![batch_carts[0].id, batch_carts[1].id]).unwrap();
    assert!(db.carts().get(batch_carts[0].id).unwrap().is_none());
    assert!(db.carts().get(batch_carts[1].id).unwrap().is_none());

    let b1_facts = load_facts(&db, "cart", &batch_carts[1].id.to_string());
    assert_eq!(
        b1_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec![
            "carts.created.v1",
            "carts.item_added.v1",
            "cart.items_cleared",
            "cart.updated",
            "cart.status_changed",
            "cart.deleted",
        ]
    );
}
