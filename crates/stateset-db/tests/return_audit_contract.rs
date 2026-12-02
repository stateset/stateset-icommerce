//! Transactional mutation-evidence contract for Returns across SQLite and PostgreSQL.
//!
//! Verifies that return item disposition and return deletion emit required
//! PII-free `kernel_outbox` domain facts (`return_item.dispositioned`,
//! `return.deleted`) in the same transaction as the business write, and roll
//! back completely if the fact insert fails or is silently suppressed by a
//! database trigger (`RAISE(IGNORE)`), or if the return mutation itself is
//! silently suppressed.
#![cfg(feature = "sqlite")]

use rust_decimal_macros::dec;
use serde_json::Value;
use stateset_core::{
    CreateCustomer, CreateOrder, CreateOrderItem, CreateReturn, CreateReturnItem,
    CustomerRepository, OrderRepository, OrderStatus, ProductId, ReturnDisposition, ReturnReason,
    ReturnRepository, ReturnStatus, SetReturnDisposition, ShipOrder, UpdateOrder, UpdateReturn,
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

fn load_return_facts(db: &SqliteDatabase, return_id: &str) -> Vec<OutboxFact> {
    let conn = db.conn().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT event_type, aggregate_type, aggregate_id, payload, tier, principal_type, principal_id
             FROM kernel_outbox
             WHERE aggregate_type = 'return' AND aggregate_id = ?1
             ORDER BY created_at, id",
        )
        .unwrap();
    stmt.query_map([return_id], |row| {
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
            "DROP TRIGGER IF EXISTS block_return_fact;
             CREATE TRIGGER block_return_fact BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = '{event_type}'
             BEGIN SELECT {refusal}; END;"
        ))
        .unwrap();
}

fn remove_outbox_blocker(db: &SqliteDatabase) {
    db.conn().unwrap().execute_batch("DROP TRIGGER IF EXISTS block_return_fact").unwrap();
}

fn create_shipped_order(db: &SqliteDatabase) -> (stateset_core::Order, stateset_core::OrderItem) {
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: format!("returns-audit-{}@example.com", uuid::Uuid::new_v4()),
            first_name: "Grace".into(),
            last_name: "Hopper".into(),
            ..Default::default()
        })
        .unwrap();
    let order = db
        .orders()
        .create(CreateOrder {
            customer_id: customer.id,
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                variant_id: None,
                sku: "RET-AUDIT-SKU".into(),
                name: "Returnable Widget".into(),
                quantity: 2,
                unit_price: dec!(30.00),
                discount: None,
                tax_amount: None,
            }],
            ..Default::default()
        })
        .unwrap();
    db.orders()
        .update(
            order.id,
            UpdateOrder { status: Some(OrderStatus::Confirmed), ..Default::default() },
        )
        .unwrap();
    db.orders()
        .update(
            order.id,
            UpdateOrder { status: Some(OrderStatus::Processing), ..Default::default() },
        )
        .unwrap();
    let shipped = db
        .orders()
        .ship(
            order.id,
            ShipOrder { tracking_number: Some("TRACK-RET-AUDIT".into()), ..Default::default() },
        )
        .unwrap();
    let item = shipped.items[0].clone();
    (shipped, item)
}

#[test]
fn sqlite_return_delete_and_disposition_emit_required_facts_and_roll_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();
    let (order, order_item) = create_shipped_order(&db);

    // Part A: Return deletion contract
    let deletable = db
        .returns()
        .create(CreateReturn {
            order_id: order.id,
            reason: ReturnReason::Damaged,
            reason_details: Some("Private customer complaint details".into()),
            notes: Some("Internal sensitive note".into()),
            items: vec![CreateReturnItem {
                order_item_id: order_item.id,
                quantity: 1,
                condition: None,
            }],
            idempotency_key: None,
        })
        .unwrap();
    let deletable_id_str = deletable.id.to_string();

    // 1. Silent suppression of DELETE FROM returns refuses delete and emits no fact.
    db.conn()
        .unwrap()
        .execute_batch(&format!(
            "CREATE TRIGGER suppress_return_delete BEFORE DELETE ON returns
             WHEN OLD.id = '{deletable_id_str}'
             BEGIN SELECT RAISE(IGNORE); END;"
        ))
        .unwrap();
    assert!(db.returns().delete_batch_atomic(vec![deletable.id]).is_err());
    assert!(db.returns().get(deletable.id).unwrap().is_some());
    assert!(
        !load_return_facts(&db, &deletable_id_str).iter().any(|f| f.event_type == "return.deleted")
    );
    db.conn().unwrap().execute_batch("DROP TRIGGER suppress_return_delete").unwrap();

    // 2. Blocking `return.deleted` fact (explicit error and silent RAISE(IGNORE)) rolls back delete.
    for silently in [false, true] {
        install_outbox_blocker(&db, "return.deleted", silently);
        assert!(db.returns().delete_batch_atomic(vec![deletable.id]).is_err());
        let intact = db.returns().get(deletable.id).unwrap().unwrap();
        assert_eq!(intact.items.len(), 1);
        remove_outbox_blocker(&db);
    }

    // 3. Clean delete commits and emits one PII-free `return.deleted` fact with tier = recorded.
    db.returns().delete_batch_atomic(vec![deletable.id]).unwrap();
    assert!(db.returns().get(deletable.id).unwrap().is_none());
    let deleted_facts: Vec<_> = load_return_facts(&db, &deletable_id_str)
        .into_iter()
        .filter(|f| f.event_type == "return.deleted")
        .collect();
    assert_eq!(deleted_facts.len(), 1);
    assert_eq!(deleted_facts[0].aggregate_type, "return");
    assert_eq!(deleted_facts[0].aggregate_id, deletable_id_str);
    assert_eq!(deleted_facts[0].tier, "recorded");
    assert_eq!(deleted_facts[0].principal_type, None);
    assert_eq!(deleted_facts[0].principal_id, None);
    assert_eq!(deleted_facts[0].payload["return_id"], deletable_id_str);
    assert_eq!(deleted_facts[0].payload["order_id"], order.id.to_string());
    assert_eq!(deleted_facts[0].payload["previous_status"], "requested");
    assert_eq!(deleted_facts[0].payload["removed_item_count"], 1);
    let serialized = deleted_facts[0].payload.to_string();
    assert!(!serialized.contains("Private customer complaint"));
    assert!(!serialized.contains("Internal sensitive note"));

    // Deleting an already-deleted return is a no-op and emits no duplicate fact.
    db.returns().delete_batch_atomic(vec![deletable.id]).unwrap();
    assert_eq!(
        load_return_facts(&db, &deletable_id_str)
            .into_iter()
            .filter(|f| f.event_type == "return.deleted")
            .count(),
        1
    );

    // Part B: Return item disposition contract
    let ret = db
        .returns()
        .create(CreateReturn {
            order_id: order.id,
            reason: ReturnReason::Defective,
            reason_details: None,
            notes: None,
            items: vec![CreateReturnItem {
                order_item_id: order_item.id,
                quantity: 1,
                condition: None,
            }],
            idempotency_key: None,
        })
        .unwrap();
    let ret_id_str = ret.id.to_string();
    let ret_item_id = ret.items[0].id;
    db.returns().approve(ret.id).unwrap();
    db.returns()
        .update(
            ret.id,
            UpdateReturn { status: Some(ReturnStatus::InTransit), ..Default::default() },
        )
        .unwrap();
    db.returns()
        .update(ret.id, UpdateReturn { status: Some(ReturnStatus::Received), ..Default::default() })
        .unwrap();

    let disposition_input = || SetReturnDisposition {
        disposition: ReturnDisposition::Scrap,
        warehouse_id: Some(1),
        bin_id: None,
        lot_id: None,
        serial_ids: vec![],
        disposition_by: Some("inspector@private.example".into()),
    };

    // 4. Silent suppression of UPDATE return_items refuses disposition and emits no fact.
    db.conn()
        .unwrap()
        .execute_batch(&format!(
            "CREATE TRIGGER suppress_return_item_update BEFORE UPDATE ON return_items
             WHEN OLD.id = '{ret_item_id}'
             BEGIN SELECT RAISE(IGNORE); END;"
        ))
        .unwrap();
    assert!(db.returns().set_item_disposition(ret.id, ret_item_id, disposition_input()).is_err());
    assert!(db.returns().get(ret.id).unwrap().unwrap().items[0].disposition.is_none());
    assert!(
        !load_return_facts(&db, &ret_id_str)
            .iter()
            .any(|f| f.event_type == "return_item.dispositioned")
    );
    db.conn().unwrap().execute_batch("DROP TRIGGER suppress_return_item_update").unwrap();

    // 5. Blocking `return_item.dispositioned` (explicit error & silent RAISE(IGNORE)) rolls back.
    for silently in [false, true] {
        install_outbox_blocker(&db, "return_item.dispositioned", silently);
        assert!(
            db.returns().set_item_disposition(ret.id, ret_item_id, disposition_input()).is_err()
        );
        assert!(db.returns().get(ret.id).unwrap().unwrap().items[0].disposition.is_none());
        remove_outbox_blocker(&db);
    }

    // 6. Clean disposition commits and emits one PII-free `return_item.dispositioned` fact.
    let updated_item =
        db.returns().set_item_disposition(ret.id, ret_item_id, disposition_input()).unwrap();
    assert_eq!(updated_item.disposition, Some(ReturnDisposition::Scrap));
    let disp_facts: Vec<_> = load_return_facts(&db, &ret_id_str)
        .into_iter()
        .filter(|f| f.event_type == "return_item.dispositioned")
        .collect();
    assert_eq!(disp_facts.len(), 1);
    assert_eq!(disp_facts[0].aggregate_type, "return");
    assert_eq!(disp_facts[0].aggregate_id, ret_id_str);
    assert_eq!(disp_facts[0].tier, "recorded");
    assert_eq!(disp_facts[0].payload["return_id"], ret_id_str);
    assert_eq!(disp_facts[0].payload["return_item_id"], ret_item_id.to_string());
    assert_eq!(disp_facts[0].payload["sku"], "RET-AUDIT-SKU");
    assert_eq!(disp_facts[0].payload["quantity"], 1);
    assert_eq!(disp_facts[0].payload["disposition"], "scrap");
    assert_eq!(disp_facts[0].payload["serial_count"], 0);
    assert!(!disp_facts[0].payload.to_string().contains("inspector@private.example"));
}
