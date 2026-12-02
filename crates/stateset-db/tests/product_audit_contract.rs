//! Transactional mutation-evidence contract for Products & Variants across SQLite and PostgreSQL.
//!
//! Verifies that product creation (including inline variants), updates, archiving,
//! and standalone variant creation/update/soft-deletion emit required `kernel_outbox`
//! facts (`tier = recorded`) in the same transaction as the business write, and roll
//! back completely under both explicit errors and silent `RAISE(IGNORE)` trigger
//! suppression (including suppression of product/variant table writes themselves).
#![cfg(feature = "sqlite")]

use rust_decimal_macros::dec;
use serde_json::Value;
use stateset_core::{
    CreateProduct, CreateProductVariant, ProductRepository, ProductStatus, UpdateProduct,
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

fn load_facts(db: &SqliteDatabase, aggregate_type: &str, aggregate_id: &str) -> Vec<OutboxFact> {
    let conn = db.conn().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT event_type, aggregate_type, aggregate_id, payload, tier, principal_type, principal_id
             FROM kernel_outbox
             WHERE aggregate_type = ?1 AND aggregate_id = ?2
             ORDER BY created_at, id",
        )
        .unwrap();
    stmt.query_map([aggregate_type, aggregate_id], |row| {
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
            "DROP TRIGGER IF EXISTS block_product_fact;
             CREATE TRIGGER block_product_fact BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = '{event_type}'
             BEGIN SELECT {refusal}; END;"
        ))
        .unwrap();
}

fn remove_outbox_blocker(db: &SqliteDatabase) {
    db.conn().unwrap().execute_batch("DROP TRIGGER IF EXISTS block_product_fact").unwrap();
}

#[test]
fn sqlite_product_and_variant_lifecycle_emits_required_facts_and_rolls_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();

    let make_product = || CreateProduct {
        name: "Audit Jacket".into(),
        slug: Some("audit-jacket".into()),
        description: Some("Confidential supplier margin note".into()),
        variants: Some(vec![CreateProductVariant {
            sku: "JKT-M-BLK".into(),
            name: Some("Medium Black".into()),
            price: dec!(129.99),
            ..Default::default()
        }]),
        ..Default::default()
    };

    // 1. Both explicit error and silent RAISE(IGNORE) roll back product + inline variant creation.
    for silently in [false, true] {
        install_outbox_blocker(&db, "product.created", silently);
        assert!(db.products().create(make_product()).is_err());
        assert_eq!(db.products().count(Default::default()).unwrap(), 0);
        assert!(db.products().get_variant_by_sku("JKT-M-BLK").unwrap().is_none());
        remove_outbox_blocker(&db);
    }

    // 2. Clean create succeeds and emits `product.created` with exact variant count.
    let product = db.products().create(make_product()).unwrap();
    let product_id_str = product.id.to_string();
    let facts = load_facts(&db, "product", &product_id_str);
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].event_type, "product.created");
    assert_eq!(facts[0].aggregate_type, "product");
    assert_eq!(facts[0].aggregate_id, product_id_str);
    assert_eq!(facts[0].tier, "recorded");
    assert_eq!(facts[0].principal_type, None);
    assert_eq!(facts[0].principal_id, None);
    assert_eq!(facts[0].payload["slug"], "audit-jacket");
    assert_eq!(facts[0].payload["variant_count"], 1);
    assert!(!facts[0].payload.to_string().contains("Confidential supplier"));

    // 3. Product update rolls back on refusal, then succeeds with supplied fields + status transition.
    for silently in [false, true] {
        install_outbox_blocker(&db, "product.updated", silently);
        assert!(
            db.products()
                .update(
                    product.id,
                    UpdateProduct { status: Some(ProductStatus::Active), ..Default::default() },
                )
                .is_err()
        );
        assert_eq!(db.products().get(product.id).unwrap().unwrap().status, ProductStatus::Draft);
        remove_outbox_blocker(&db);
    }
    let active = db
        .products()
        .update(
            product.id,
            UpdateProduct {
                name: Some("Audit Jacket v2".into()),
                status: Some(ProductStatus::Active),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(active.status, ProductStatus::Active);
    let update_facts: Vec<_> = load_facts(&db, "product", &product_id_str)
        .into_iter()
        .filter(|f| f.event_type == "product.updated")
        .collect();
    assert_eq!(update_facts.len(), 1);
    assert_eq!(update_facts[0].payload["previous_status"], "draft");
    assert_eq!(update_facts[0].payload["status"], "active");
    assert_eq!(update_facts[0].payload["fields"], serde_json::json!(["name", "status"]));

    // 4. Standalone variant add / update / delete emit facts and roll back on refusal.
    let make_variant = || CreateProductVariant {
        sku: "JKT-L-BLK".into(),
        name: Some("Large Black".into()),
        price: dec!(139.50),
        ..Default::default()
    };
    install_outbox_blocker(&db, "product_variant.created", true);
    assert!(db.products().add_variant(product.id, make_variant()).is_err());
    assert!(db.products().get_variant_by_sku("JKT-L-BLK").unwrap().is_none());
    remove_outbox_blocker(&db);

    let variant = db.products().add_variant(product.id, make_variant()).unwrap();
    let variant_id_str = variant.id.to_string();
    let v_facts = load_facts(&db, "product_variant", &variant_id_str);
    assert_eq!(v_facts.len(), 1);
    assert_eq!(v_facts[0].event_type, "product_variant.created");
    assert_eq!(v_facts[0].payload["price"], "139.50");

    // Update variant rolls back on silent suppression, then succeeds.
    let updated_variant_input = CreateProductVariant {
        sku: "JKT-L-BLK-V2".into(),
        name: Some("Large Black v2".into()),
        price: dec!(149.00),
        ..Default::default()
    };
    install_outbox_blocker(&db, "product_variant.updated", true);
    assert!(db.products().update_variant(variant.id, updated_variant_input.clone()).is_err());
    assert_eq!(db.products().get_variant(variant.id).unwrap().unwrap().sku, "JKT-L-BLK");
    remove_outbox_blocker(&db);

    let v_updated = db.products().update_variant(variant.id, updated_variant_input).unwrap();
    assert_eq!(v_updated.sku, "JKT-L-BLK-V2");
    assert!(load_facts(&db, "product_variant", &variant_id_str).iter().any(|f| {
        f.event_type == "product_variant.updated"
            && f.payload["previous_sku"] == "JKT-L-BLK"
            && f.payload["sku"] == "JKT-L-BLK-V2"
            && f.payload["price"] == "149.00"
    }));

    // Delete variant: suppressed UPDATE refuses delete; blocked fact rolls back; clean delete emits once.
    db.conn()
        .unwrap()
        .execute_batch(&format!(
            "CREATE TRIGGER suppress_variant_delete BEFORE UPDATE ON product_variants
             WHEN OLD.id = '{variant_id_str}'
             BEGIN SELECT RAISE(IGNORE); END;"
        ))
        .unwrap();
    assert!(db.products().delete_variant(variant.id).is_err());
    assert!(db.products().get_variant(variant.id).unwrap().unwrap().is_active);
    db.conn().unwrap().execute_batch("DROP TRIGGER suppress_variant_delete").unwrap();

    install_outbox_blocker(&db, "product_variant.deleted", true);
    assert!(db.products().delete_variant(variant.id).is_err());
    assert!(db.products().get_variant(variant.id).unwrap().unwrap().is_active);
    remove_outbox_blocker(&db);

    db.products().delete_variant(variant.id).unwrap();
    assert!(!db.products().get_variant(variant.id).unwrap().unwrap().is_active);
    // Repeat delete is a no-op emitting no duplicate fact.
    db.products().delete_variant(variant.id).unwrap();
    assert_eq!(
        load_facts(&db, "product_variant", &variant_id_str)
            .into_iter()
            .filter(|f| f.event_type == "product_variant.deleted")
            .count(),
        1
    );

    // 5. Product archive (delete): suppressed UPDATE refuses; blocked fact rolls back; clean archive emits once.
    db.conn()
        .unwrap()
        .execute_batch(&format!(
            "CREATE TRIGGER suppress_product_archive BEFORE UPDATE ON products
             WHEN OLD.id = '{product_id_str}'
             BEGIN SELECT RAISE(IGNORE); END;"
        ))
        .unwrap();
    assert!(db.products().delete(product.id).is_err());
    assert_eq!(db.products().get(product.id).unwrap().unwrap().status, ProductStatus::Active);
    db.conn().unwrap().execute_batch("DROP TRIGGER suppress_product_archive").unwrap();

    for silently in [false, true] {
        install_outbox_blocker(&db, "product.archived", silently);
        assert!(db.products().delete(product.id).is_err());
        assert_eq!(db.products().get(product.id).unwrap().unwrap().status, ProductStatus::Active);
        remove_outbox_blocker(&db);
    }

    db.products().delete(product.id).unwrap();
    assert_eq!(db.products().get(product.id).unwrap().unwrap().status, ProductStatus::Archived);
    // Repeat delete is a no-op emitting no duplicate fact.
    db.products().delete(product.id).unwrap();
    assert_eq!(
        load_facts(&db, "product", &product_id_str)
            .into_iter()
            .filter(|f| f.event_type == "product.archived")
            .count(),
        1
    );
}
