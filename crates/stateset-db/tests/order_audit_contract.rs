//! Transactional mutation-evidence contract for Orders across SQLite and PostgreSQL.
//!
//! Verifies that order creation, line addition, line removal, and deletion emit
//! required PII-free `kernel_outbox` domain facts in the same transaction as the
//! business write, and roll back completely if the fact insert fails or is
//! silently suppressed by a database trigger (`RAISE(IGNORE)`).
#![cfg(feature = "sqlite")]

use rust_decimal_macros::dec;
use serde_json::Value;
use stateset_core::{
    Address, CreateCustomer, CreateOrder, CreateOrderItem, CustomerRepository, OrderRepository,
    ProductId, RemoveOrderItem,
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

fn load_order_facts(db: &SqliteDatabase, order_id: &str) -> Vec<OutboxFact> {
    let conn = db.conn().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT event_type, aggregate_type, aggregate_id, payload, tier, principal_type, principal_id
             FROM kernel_outbox
             WHERE aggregate_type = 'order' AND aggregate_id = ?1
             ORDER BY created_at, id",
        )
        .unwrap();
    stmt.query_map([order_id], |row| {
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
            "DROP TRIGGER IF EXISTS block_order_fact;
             CREATE TRIGGER block_order_fact BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = '{event_type}'
             BEGIN SELECT {refusal}; END;"
        ))
        .unwrap();
}

fn remove_outbox_blocker(db: &SqliteDatabase) {
    db.conn().unwrap().execute_batch("DROP TRIGGER IF EXISTS block_order_fact").unwrap();
}

#[test]
fn sqlite_order_lifecycle_emits_required_facts_and_rolls_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "orders-audit@example.com".into(),
            first_name: "Ada".into(),
            last_name: "Lovelace".into(),
            ..Default::default()
        })
        .unwrap();

    let make_order_input = || CreateOrder {
        customer_id: customer.id,
        items: vec![CreateOrderItem {
            product_id: ProductId::new(),
            variant_id: None,
            sku: "AUDIT-SKU-1".into(),
            name: "Audit Widget".into(),
            quantity: 2,
            unit_price: dec!(25.00),
            discount: None,
            tax_amount: None,
        }],
        shipping_address: Some(Address {
            line1: "123 Secret Street".into(),
            line2: None,
            city: "Austin".into(),
            state: Some("TX".into()),
            postal_code: "78701".into(),
            country: "US".into(),
        }),
        notes: Some("Private VIP note".into()),
        ..Default::default()
    };

    // 1. Both explicit error and silent RAISE(IGNORE) roll back order creation completely.
    for silently in [false, true] {
        install_outbox_blocker(&db, "order.created", silently);
        let err = db.orders().create(make_order_input()).unwrap_err();
        assert!(
            !err.to_string().is_empty(),
            "order creation must fail when fact insert is blocked (silently={silently})"
        );
        assert_eq!(db.orders().count(Default::default()).unwrap(), 0);
        remove_outbox_blocker(&db);
    }

    // 2. Clean create succeeds and emits PII-free `order.created` with tier = recorded.
    let order = db.orders().create(make_order_input()).unwrap();
    let order_id_str = order.id.to_string();
    let facts = load_order_facts(&db, &order_id_str);
    assert_eq!(facts.len(), 1);
    let created = &facts[0];
    assert_eq!(created.event_type, "order.created");
    assert_eq!(created.aggregate_type, "order");
    assert_eq!(created.aggregate_id, order_id_str);
    assert_eq!(created.tier, "recorded");
    assert_eq!(created.principal_type, None);
    assert_eq!(created.principal_id, None);
    assert_eq!(created.payload["order_id"], order_id_str);
    assert_eq!(created.payload["customer_id"], customer.id.to_string());
    assert_eq!(created.payload["total_amount"], "50.00");
    assert_eq!(created.payload["item_count"], 1);
    let serialized = created.payload.to_string();
    assert!(!serialized.contains("Secret Street"), "address PII must not leak into fact payload");
    assert!(!serialized.contains("Private VIP note"), "notes PII must not leak into fact payload");

    // 3. `add_item` rolls back when `orders.item_added.v1` is blocked, then succeeds cleanly.
    install_outbox_blocker(&db, "orders.item_added.v1", true);
    let add_input = CreateOrderItem {
        product_id: ProductId::new(),
        variant_id: None,
        sku: "AUDIT-SKU-2".into(),
        name: "Second Widget".into(),
        quantity: 1,
        unit_price: dec!(15.50),
        discount: None,
        tax_amount: None,
    };
    assert!(db.orders().add_item(order.id, add_input.clone()).is_err());
    assert_eq!(db.orders().get(order.id).unwrap().unwrap().items.len(), 1);
    remove_outbox_blocker(&db);

    let added = db.orders().add_item(order.id, add_input).unwrap();
    let facts = load_order_facts(&db, &order_id_str);
    assert!(facts.iter().any(|f| f.event_type == "orders.item_added.v1"
        && f.payload["order_item_id"] == added.id.to_string()
        && f.payload["total_amount"] == "65.50"));

    // 4. `remove_item_with` rolls back when `orders.item_removed.v1` is blocked, then succeeds.
    install_outbox_blocker(&db, "orders.item_removed.v1", true);
    assert!(db.orders().remove_item_with(order.id, added.id, RemoveOrderItem::default()).is_err());
    assert_eq!(db.orders().get(order.id).unwrap().unwrap().items.len(), 2);
    remove_outbox_blocker(&db);

    db.orders().remove_item_with(order.id, added.id, RemoveOrderItem::default()).unwrap();
    let facts = load_order_facts(&db, &order_id_str);
    assert!(facts.iter().any(|f| f.event_type == "orders.item_removed.v1"
        && f.payload["order_item_id"] == added.id.to_string()
        && f.payload["total_amount"] == "50.00"));

    // 5. Silent suppression of DELETE FROM orders itself refuses delete and emits no fact.
    db.conn()
        .unwrap()
        .execute_batch(&format!(
            "CREATE TRIGGER suppress_order_delete BEFORE DELETE ON orders
             WHEN OLD.id = '{order_id_str}'
             BEGIN SELECT RAISE(IGNORE); END;"
        ))
        .unwrap();
    assert!(db.orders().delete(order.id).is_err());
    assert!(db.orders().get(order.id).unwrap().is_some());
    assert!(!load_order_facts(&db, &order_id_str).iter().any(|f| f.event_type == "order.deleted"));
    db.conn().unwrap().execute_batch("DROP TRIGGER suppress_order_delete").unwrap();

    // 6. Blocking `order.deleted` fact rolls back the deletion of both order and items.
    for silently in [false, true] {
        install_outbox_blocker(&db, "order.deleted", silently);
        assert!(db.orders().delete(order.id).is_err());
        let intact = db.orders().get(order.id).unwrap().unwrap();
        assert_eq!(intact.items.len(), 1);
        remove_outbox_blocker(&db);
    }

    // 7. Clean delete succeeds and emits exactly one `order.deleted` fact.
    db.orders().delete(order.id).unwrap();
    assert!(db.orders().get(order.id).unwrap().is_none());
    let deleted_facts: Vec<_> = load_order_facts(&db, &order_id_str)
        .into_iter()
        .filter(|f| f.event_type == "order.deleted")
        .collect();
    assert_eq!(deleted_facts.len(), 1);
    assert_eq!(deleted_facts[0].tier, "recorded");
    assert_eq!(deleted_facts[0].payload["previous_status"], "pending");
    assert_eq!(deleted_facts[0].payload["removed_item_count"], 1);

    // Deleting a non-existent order is a no-op and emits no extra fact.
    db.orders().delete(order.id).unwrap();
    let deleted_facts_after: Vec<_> = load_order_facts(&db, &order_id_str)
        .into_iter()
        .filter(|f| f.event_type == "order.deleted")
        .collect();
    assert_eq!(deleted_facts_after.len(), 1);
}
