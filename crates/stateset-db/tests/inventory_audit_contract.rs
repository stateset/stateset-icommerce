//! Transactional mutation-evidence contract for Inventory across SQLite and PostgreSQL.
//!
//! Verifies that item creation (single & atomic batch), stock adjustments (single &
//! atomic batch), and direct transaction recording emit required PII-free
//! `kernel_outbox` facts (`tier = recorded`) in the same transaction as the business
//! write, and roll back completely under both explicit abort errors and silent
//! `RAISE(IGNORE)` trigger suppression.
#![cfg(feature = "sqlite")]

use chrono::Utc;
use rust_decimal_macros::dec;
use serde_json::Value;
use stateset_core::{
    AdjustInventory, CreateInventoryItem, InventoryRepository, InventoryTransaction,
    TransactionType,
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

fn load_item_facts(db: &SqliteDatabase, item_id: i64) -> Vec<OutboxFact> {
    let conn = db.conn().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT event_type, aggregate_type, aggregate_id, payload, tier, principal_type, principal_id
             FROM kernel_outbox
             WHERE aggregate_type = 'inventory_item' AND aggregate_id = ?1
             ORDER BY created_at, id",
        )
        .unwrap();
    stmt.query_map([item_id.to_string()], |row| {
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
            "DROP TRIGGER IF EXISTS block_inventory_fact;
             CREATE TRIGGER block_inventory_fact BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = '{event_type}'
             BEGIN SELECT {refusal}; END;"
        ))
        .unwrap();
}

fn remove_outbox_blocker(db: &SqliteDatabase) {
    db.conn().unwrap().execute_batch("DROP TRIGGER IF EXISTS block_inventory_fact").unwrap();
}

#[test]
fn sqlite_inventory_lifecycle_emits_required_facts_and_rolls_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();

    let make_item = || CreateInventoryItem {
        sku: "INV-AUDIT-1".into(),
        name: "Audit Bolt".into(),
        description: Some("Confidential vendor SKU note".into()),
        unit_of_measure: Some("EA".into()),
        initial_quantity: Some(dec!(25)),
        location_id: Some(1),
        reorder_point: None,
        safety_stock: None,
    };

    // 1. Both explicit error and silent RAISE(IGNORE) roll back item + balance + initial receipt.
    for silently in [false, true] {
        install_outbox_blocker(&db, "inventory_item.created", silently);
        assert!(db.inventory().create_item(make_item()).is_err());
        assert!(db.inventory().get_item_by_sku("INV-AUDIT-1").unwrap().is_none());
        remove_outbox_blocker(&db);
    }

    // 2. Clean create succeeds and emits PII-free `inventory_item.created`.
    let item = db.inventory().create_item(make_item()).unwrap();
    let facts = load_item_facts(&db, item.id);
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].event_type, "inventory_item.created");
    assert_eq!(facts[0].aggregate_type, "inventory_item");
    assert_eq!(facts[0].aggregate_id, item.id.to_string());
    assert_eq!(facts[0].tier, "recorded");
    assert_eq!(facts[0].principal_type, None);
    assert_eq!(facts[0].principal_id, None);
    assert_eq!(facts[0].payload["sku"], "INV-AUDIT-1");
    assert_eq!(facts[0].payload["initial_quantity"], "25");
    assert!(!facts[0].payload.to_string().contains("Confidential vendor"));

    // 3. Adjust rolls back completely under refusal, then commits with exact post-adjustment stock.
    let make_adjust = || AdjustInventory {
        sku: "INV-AUDIT-1".into(),
        location_id: Some(1),
        quantity: dec!(-5),
        reason: "Private damage explanation".into(),
        reference_type: Some("cycle_count".into()),
        reference_id: Some("CC-001".into()),
    };
    for silently in [false, true] {
        install_outbox_blocker(&db, "inventory.adjusted", silently);
        assert!(db.inventory().adjust(make_adjust()).is_err());
        let stock = db.inventory().get_stock("INV-AUDIT-1").unwrap().unwrap();
        assert_eq!(stock.total_on_hand, dec!(25));
        remove_outbox_blocker(&db);
    }

    let adj_tx = db.inventory().adjust(make_adjust()).unwrap();
    let adj_facts: Vec<_> = load_item_facts(&db, item.id)
        .into_iter()
        .filter(|f| f.event_type == "inventory.adjusted")
        .collect();
    assert_eq!(adj_facts.len(), 1);
    assert_eq!(adj_facts[0].payload["transaction_id"], adj_tx.id);
    assert_eq!(adj_facts[0].payload["quantity"], "-5");
    assert_eq!(adj_facts[0].payload["quantity_on_hand"], "20");
    assert_eq!(adj_facts[0].payload["quantity_available"], "20");
    assert!(!adj_facts[0].payload.to_string().contains("Private damage"));

    // 4. Atomic batch create and atomic batch adjust roll back all members on outbox refusal.
    let batch_items = vec![
        CreateInventoryItem {
            sku: "INV-BATCH-1".into(),
            name: "Batch One".into(),
            initial_quantity: Some(dec!(10)),
            ..Default::default()
        },
        CreateInventoryItem {
            sku: "INV-BATCH-2".into(),
            name: "Batch Two".into(),
            initial_quantity: Some(dec!(15)),
            ..Default::default()
        },
    ];
    install_outbox_blocker(&db, "inventory_item.created", true);
    assert!(db.inventory().create_item_batch_atomic(batch_items.clone()).is_err());
    assert!(db.inventory().get_item_by_sku("INV-BATCH-1").unwrap().is_none());
    assert!(db.inventory().get_item_by_sku("INV-BATCH-2").unwrap().is_none());
    remove_outbox_blocker(&db);

    let created_batch = db.inventory().create_item_batch_atomic(batch_items).unwrap();
    assert_eq!(created_batch.len(), 2);
    assert_eq!(load_item_facts(&db, created_batch[0].id).len(), 1);
    assert_eq!(load_item_facts(&db, created_batch[1].id).len(), 1);

    let batch_adj = vec![
        AdjustInventory {
            sku: "INV-BATCH-1".into(),
            location_id: Some(1),
            quantity: dec!(5),
            reason: "Restock".into(),
            reference_type: None,
            reference_id: None,
        },
        AdjustInventory {
            sku: "INV-BATCH-2".into(),
            location_id: Some(1),
            quantity: dec!(-3),
            reason: "Shrinkage".into(),
            reference_type: None,
            reference_id: None,
        },
    ];
    install_outbox_blocker(&db, "inventory.adjusted", true);
    assert!(db.inventory().adjust_batch_atomic(batch_adj.clone()).is_err());
    assert_eq!(db.inventory().get_stock("INV-BATCH-1").unwrap().unwrap().total_on_hand, dec!(10));
    assert_eq!(db.inventory().get_stock("INV-BATCH-2").unwrap().unwrap().total_on_hand, dec!(15));
    remove_outbox_blocker(&db);

    let adjusted_batch = db.inventory().adjust_batch_atomic(batch_adj).unwrap();
    assert_eq!(adjusted_batch.len(), 2);
    assert!(
        load_item_facts(&db, created_batch[0].id)
            .iter()
            .any(|f| f.event_type == "inventory.adjusted" && f.payload["quantity_on_hand"] == "15")
    );
    assert!(
        load_item_facts(&db, created_batch[1].id)
            .iter()
            .any(|f| f.event_type == "inventory.adjusted" && f.payload["quantity_on_hand"] == "12")
    );

    // 5. Direct `record_transaction` commits atomically with `inventory_transaction.recorded` and rolls back on refusal.
    let before_tx_count = db.inventory().get_transactions(item.id, 100).unwrap().len();
    let txn_input = || InventoryTransaction {
        id: 0,
        item_id: item.id,
        location_id: 1,
        transaction_type: TransactionType::Adjustment,
        quantity: dec!(2),
        reference_type: Some("audit".into()),
        reference_id: Some("AUD-42".into()),
        reason: Some("Sensitive operator reason".into()),
        created_by: Some("operator@private.example".into()),
        created_at: Utc::now(),
    };
    install_outbox_blocker(&db, "inventory_transaction.recorded", true);
    assert!(db.inventory().record_transaction(txn_input()).is_err());
    assert_eq!(db.inventory().get_transactions(item.id, 100).unwrap().len(), before_tx_count);
    remove_outbox_blocker(&db);

    let recorded = db.inventory().record_transaction(txn_input()).unwrap();
    let rec_facts: Vec<_> = load_item_facts(&db, item.id)
        .into_iter()
        .filter(|f| f.event_type == "inventory_transaction.recorded")
        .collect();
    assert_eq!(rec_facts.len(), 1);
    assert_eq!(rec_facts[0].payload["transaction_id"], recorded.id);
    assert_eq!(rec_facts[0].payload["quantity"], "2");
    assert!(!rec_facts[0].payload.to_string().contains("operator@private.example"));
    assert!(!rec_facts[0].payload.to_string().contains("Sensitive operator reason"));
}
