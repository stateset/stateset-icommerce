//! Cross-release SQLite store-file backward-compatibility tests.
//!
//! Proves the Phase 0 store-file format stability contract:
//! 1. Builds an authentic legacy pre-v2.9 store file on disk containing only
//!    early schema migrations (`001_initial_schema` through `026_idempotency_keys`)
//!    with NULL legacy checksums and real historical commerce rows (customer,
//!    product, inventory, already-shipped order, pending multi-line order, and
//!    completed payment).
//! 2. Reopens that file with the current `SqliteDatabase::new` engine.
//! 3. Asserts clean forward migration through the latest migration, checksum
//!    backfill, `PRAGMA integrity_check = ok`, zero `PRAGMA foreign_key_check`
//!    violations, preservation of all historical exact-decimal rows, backfill of
//!    `order_items.shipped_quantity` and `payments.amount_captured`, and full
//!    modern operations (atomic partial shipping, zero-drift over-ship rollback,
//!    and omitted-amount refund replay) on the upgraded legacy store file.

#![cfg(feature = "sqlite")]

use rusqlite::{Connection, params};
use rust_decimal_macros::dec;
use stateset_core::{
    CreateRefund, InventoryRepository, OrderId, OrderItemId, OrderRepository, OrderStatus,
    PaymentId, PaymentRepository, PaymentTransactionStatus, RefundStatus, ShipOrder,
    ShipmentLineInput,
};
use stateset_db::{DatabaseConfig, SqliteDatabase};
use uuid::Uuid;

#[test]
fn legacy_v1_store_file_upgrades_cleanly_preserving_data_and_supporting_v2_operations() {
    let dir = std::env::temp_dir().join(format!("stateset-compat-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let db_path = dir.join("legacy-store.db");
    let db_url = db_path.to_string_lossy().to_string();

    let customer_id = Uuid::new_v4();
    let product_a_id = Uuid::new_v4();
    let product_b_id = Uuid::new_v4();
    let shipped_order_id = Uuid::new_v4();
    let shipped_item_id = Uuid::new_v4();
    let pending_order_id = Uuid::new_v4();
    let pending_item_a_id = Uuid::new_v4();
    let pending_item_b_id = Uuid::new_v4();
    let payment_id = Uuid::new_v4();
    let created_at = "2025-06-15T12:00:00Z";

    // ── Phase 1: Create an authentic historical pre-v2.9 store file (migrations 001..026) ──
    {
        let conn = Connection::open(&db_path).expect("open raw legacy sqlite file");
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE _migrations (
                 id INTEGER PRIMARY KEY,
                 name TEXT NOT NULL UNIQUE,
                 applied_at TEXT NOT NULL DEFAULT (datetime('now'))
             );",
        )
        .expect("create legacy _migrations without checksum column");

        let mut legacy_count = 0usize;
        for (name, sql) in stateset_migrations::engine::migration_definitions() {
            conn.execute_batch(sql)
                .unwrap_or_else(|e| panic!("failed applying legacy migration {name}: {e}"));
            conn.execute("INSERT INTO _migrations (name) VALUES (?)", [name])
                .expect("record legacy migration");
            legacy_count += 1;
            if name == "026_idempotency_keys" {
                break;
            }
        }
        assert_eq!(legacy_count, 26, "expected 001..026 legacy slice");

        // Seed realistic historical rows using ONLY columns that existed at migration 026.
        conn.execute(
            "INSERT INTO customers (id, email, first_name, last_name, status, accepts_marketing, created_at, updated_at)
             VALUES (?, 'legacy-buyer@example.com', 'Ada', 'Legacy', 'active', 0, ?, ?)",
            params![customer_id.to_string(), created_at, created_at],
        )
        .expect("insert legacy customer");

        for (pid, name, slug) in [
            (product_a_id, "Legacy Widget A", "legacy-widget-a"),
            (product_b_id, "Legacy Widget B", "legacy-widget-b"),
        ] {
            conn.execute(
                "INSERT INTO products (id, name, slug, status, product_type, created_at, updated_at)
                 VALUES (?, ?, ?, 'active', 'simple', ?, ?)",
                params![pid.to_string(), name, slug, created_at, created_at],
            )
            .expect("insert legacy product");
        }

        for (sku, name) in [("LEG-SKU-A", "Legacy Widget A"), ("LEG-SKU-B", "Legacy Widget B")] {
            conn.execute(
                "INSERT INTO inventory_items (sku, name, is_active, created_at, updated_at)
                 VALUES (?, ?, 1, ?, ?)",
                params![sku, name, created_at, created_at],
            )
            .expect("insert legacy inventory item");
            let item_id: i64 = conn
                .query_row("SELECT id FROM inventory_items WHERE sku = ?", [sku], |r| r.get(0))
                .expect("inventory item id");
            conn.execute(
                "INSERT INTO inventory_balances (item_id, location_id, quantity_on_hand, quantity_allocated, quantity_available, version, updated_at)
                 VALUES (?, 1, '10', '0', '10', 1, ?)",
                params![item_id, created_at],
            )
            .expect("insert legacy balance");
        }

        // Historical already-shipped order (before 067_order_item_shipped_quantity existed)
        conn.execute(
            "INSERT INTO orders (id, order_number, customer_id, status, order_date, total_amount, currency, payment_status, fulfillment_status, version, created_at, updated_at)
             VALUES (?, 'ORD-LEG-SHIPPED', ?, 'shipped', ?, '75.00', 'USD', 'paid', 'shipped', 3, ?, ?)",
            params![shipped_order_id.to_string(), customer_id.to_string(), created_at, created_at, created_at],
        )
        .expect("insert legacy shipped order");
        conn.execute(
            "INSERT INTO order_items (id, order_id, product_id, sku, name, quantity, unit_price, discount, tax_amount, total)
             VALUES (?, ?, ?, 'LEG-SKU-A', 'Legacy Widget A', 3, '25.00', '0', '0', '75.00')",
            params![shipped_item_id.to_string(), shipped_order_id.to_string(), product_a_id.to_string()],
        )
        .expect("insert legacy shipped item");

        // Historical pending 2-line order
        conn.execute(
            "INSERT INTO orders (id, order_number, customer_id, status, order_date, total_amount, currency, payment_status, fulfillment_status, version, created_at, updated_at)
             VALUES (?, 'ORD-LEG-PENDING', ?, 'pending', ?, '60.00', 'USD', 'pending', 'unfulfilled', 1, ?, ?)",
            params![pending_order_id.to_string(), customer_id.to_string(), created_at, created_at, created_at],
        )
        .expect("insert legacy pending order");
        conn.execute(
            "INSERT INTO order_items (id, order_id, product_id, sku, name, quantity, unit_price, discount, tax_amount, total)
             VALUES (?, ?, ?, 'LEG-SKU-A', 'Legacy Widget A', 1, '25.00', '0', '0', '25.00')",
            params![pending_item_a_id.to_string(), pending_order_id.to_string(), product_a_id.to_string()],
        )
        .expect("insert legacy pending item A");
        conn.execute(
            "INSERT INTO order_items (id, order_id, product_id, sku, name, quantity, unit_price, discount, tax_amount, total)
             VALUES (?, ?, ?, 'LEG-SKU-B', 'Legacy Widget B', 1, '35.00', '0', '0', '35.00')",
            params![pending_item_b_id.to_string(), pending_order_id.to_string(), product_b_id.to_string()],
        )
        .expect("insert legacy pending item B");

        // Historical completed $120.00 payment (before amount_captured column existed)
        conn.execute(
            "INSERT INTO payments (id, payment_number, order_id, customer_id, status, payment_method, amount, currency, amount_refunded, paid_at, created_at, updated_at)
             VALUES (?, 'PAY-LEG-120', ?, ?, 'completed', 'credit_card', '120.00', 'USD', '0', ?, ?, ?)",
            params![payment_id.to_string(), shipped_order_id.to_string(), customer_id.to_string(), created_at, created_at, created_at],
        )
        .expect("insert legacy completed payment");
    }

    // ── Phase 2: Open with current engine -> automatic forward upgrade ──
    {
        let db = SqliteDatabase::new(&DatabaseConfig::sqlite(&db_url))
            .expect("upgrade legacy store file cleanly");

        {
            let conn = db.conn().expect("upgraded conn");
            let integrity: String = conn
                .query_row("PRAGMA integrity_check", [], |row| row.get(0))
                .expect("PRAGMA integrity_check");
            assert_eq!(integrity, "ok");

            let fk_violations = {
                let mut fk_stmt =
                    conn.prepare("PRAGMA foreign_key_check").expect("prepare fk check");
                fk_stmt.query_map([], |row| row.get::<_, String>(0)).expect("fk check").count()
            };
            assert_eq!(fk_violations, 0, "upgraded legacy store must have zero FK violations");

            // All legacy migration rows now carry valid 64-hex SHA-256 checksums.
            let missing_checksums: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM _migrations WHERE checksum IS NULL OR length(checksum) != 64",
                    [],
                    |row| row.get(0),
                )
                .expect("count missing checksums");
            assert_eq!(missing_checksums, 0, "legacy checksums must be backfilled cleanly");
        }

        // Verify historical rows survived intact and backfills populated correctly.
        let shipped = db
            .orders()
            .get(OrderId::from(shipped_order_id))
            .expect("load legacy shipped order")
            .expect("legacy shipped order exists");
        assert_eq!(shipped.status, OrderStatus::Shipped);
        assert_eq!(shipped.total_amount, dec!(75.00));
        assert_eq!(shipped.items.len(), 1);
        assert_eq!(
            shipped.items[0].shipped_quantity, 3,
            "migration 067 must backfill shipped_quantity on legacy shipped orders"
        );

        let payment = db
            .payments()
            .get(PaymentId::from(payment_id))
            .expect("load legacy payment")
            .expect("legacy payment exists");
        assert_eq!(payment.status, PaymentTransactionStatus::Completed);
        assert_eq!(payment.amount, dec!(120.00));
        assert_eq!(
            payment.amount_captured,
            dec!(120.00),
            "migration 128 must backfill amount_captured on legacy completed payments"
        );

        // Modern v2.9+ operations work seamlessly on the upgraded legacy store:
        // 1) Failed over-ship on legacy pending order rolls back atomically with zero drift.
        let err = db
            .orders()
            .ship_atomic(
                OrderId::from(pending_order_id),
                ShipOrder {
                    tracking_number: Some("UPG-BAD".into()),
                    lines: Some(vec![ShipmentLineInput {
                        order_item_id: OrderItemId::from(pending_item_a_id),
                        quantity: 2,
                    }]),
                },
                true,
            )
            .expect_err("over-ship on upgraded legacy order must fail");
        assert!(matches!(err, stateset_core::CommerceError::ShipmentExceedsOrdered { .. }));
        let pending_after_fail =
            db.orders().get(OrderId::from(pending_order_id)).expect("reload").expect("exists");
        assert_eq!(pending_after_fail.status, OrderStatus::Pending);
        assert_eq!(pending_after_fail.version, 1);

        // 2) Valid partial shipment of line A deducts physical stock ONLY for LEG-SKU-A.
        let partial = db
            .orders()
            .ship_atomic(
                OrderId::from(pending_order_id),
                ShipOrder {
                    tracking_number: Some("UPG-PART-A".into()),
                    lines: Some(vec![ShipmentLineInput {
                        order_item_id: OrderItemId::from(pending_item_a_id),
                        quantity: 1,
                    }]),
                },
                true,
            )
            .expect("partial ship on upgraded legacy order");
        assert_eq!(partial.status, OrderStatus::PartiallyShipped);
        assert_eq!(
            partial
                .items
                .iter()
                .find(|i| i.id == OrderItemId::from(pending_item_a_id))
                .unwrap()
                .shipped_quantity,
            1
        );
        assert_eq!(
            partial
                .items
                .iter()
                .find(|i| i.id == OrderItemId::from(pending_item_b_id))
                .unwrap()
                .shipped_quantity,
            0
        );
        assert_eq!(
            db.inventory().get_stock("LEG-SKU-A").expect("stock A").unwrap().total_on_hand,
            dec!(9)
        );
        assert_eq!(
            db.inventory().get_stock("LEG-SKU-B").expect("stock B").unwrap().total_on_hand,
            dec!(10)
        );

        // 3) Full refund + omitted-amount idempotent replay on upgraded legacy $120 payment.
        let refund = db
            .payments()
            .create_refund(CreateRefund {
                payment_id: PaymentId::from(payment_id),
                amount: Some(dec!(120.00)),
                reason: Some("legacy compat refund".into()),
                idempotency_key: Some("legacy-compat-ref-120".into()),
                ..Default::default()
            })
            .expect("refund legacy payment");
        let done = db.payments().complete_refund(refund.id).expect("complete legacy refund");
        assert_eq!(done.status, RefundStatus::Completed);

        let replayed = db
            .payments()
            .create_refund(CreateRefund {
                payment_id: PaymentId::from(payment_id),
                amount: None,
                reason: Some("legacy compat refund".into()),
                idempotency_key: Some("legacy-compat-ref-120".into()),
                ..Default::default()
            })
            .expect("omitted-amount replay on legacy payment");
        assert_eq!(replayed.id, refund.id);
        assert_eq!(replayed.status, RefundStatus::Completed);
    }

    // ── Phase 3: Reopen upgraded store -> 100% idempotent ──
    {
        let db = SqliteDatabase::new(&DatabaseConfig::sqlite(&db_url))
            .expect("second open of upgraded store must succeed idempotently");
        let shipped =
            db.orders().get(OrderId::from(shipped_order_id)).expect("load").expect("exists");
        assert_eq!(shipped.total_amount, dec!(75.00));
    }

    let _ = std::fs::remove_dir_all(&dir);
}
