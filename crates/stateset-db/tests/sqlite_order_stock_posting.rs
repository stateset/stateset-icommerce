#![cfg(feature = "sqlite")]

use rust_decimal_macros::dec;
use stateset_core::{
    CreateCustomer, CreateInventoryItem, CreateOrder, CreateOrderItem, CustomerRepository,
    InventoryRepository, OrderRepository, OrderStatus, ProductId, ReservationStatus, UpdateOrder,
};
use stateset_db::SqliteDatabase;

fn fixture() -> (SqliteDatabase, stateset_core::Order) {
    let db = SqliteDatabase::in_memory().unwrap();
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "stock-posting@example.test".into(),
            first_name: "Stock".into(),
            last_name: "Posting".into(),
            ..Default::default()
        })
        .unwrap();
    for sku in ["POST-A", "POST-B"] {
        db.inventory()
            .create_item(CreateInventoryItem {
                sku: sku.into(),
                name: sku.into(),
                initial_quantity: Some(dec!(10)),
                ..Default::default()
            })
            .unwrap();
    }
    let order = db
        .orders()
        .create(CreateOrder {
            customer_id: customer.id,
            items: ["POST-A", "POST-B"]
                .into_iter()
                .map(|sku| CreateOrderItem {
                    product_id: ProductId::new(),
                    sku: sku.into(),
                    name: sku.into(),
                    quantity: 2,
                    unit_price: dec!(1.25),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
        .unwrap();
    (db, order)
}
fn ship(db: &SqliteDatabase, order: &stateset_core::Order) {
    for status in [OrderStatus::Confirmed, OrderStatus::Processing, OrderStatus::Shipped] {
        db.orders()
            .update(order.id, UpdateOrder { status: Some(status), ..Default::default() })
            .unwrap();
    }
}
#[test]
fn physical_posting_is_atomic_on_ship_and_retries_do_not_consume_twice() {
    let (db, order) = fixture();
    assert!(db.inventory().fulfill_order_stock(order.id.into_uuid()).is_err());
    ship(&db, &order);
    // Shipping now posts physical stock deduction atomically in the same transaction.
    for sku in ["POST-A", "POST-B"] {
        let stock = db.inventory().get_stock(sku).unwrap().unwrap();
        assert_eq!(
            (stock.total_on_hand, stock.total_allocated, stock.total_available),
            (dec!(8), dec!(0), dec!(8))
        );
    }
    // Calling fulfill_order_stock afterwards is an idempotent no-op.
    for _ in 0..2 {
        db.inventory().fulfill_order_stock(order.id.into_uuid()).unwrap();
    }
    for sku in ["POST-A", "POST-B"] {
        let stock = db.inventory().get_stock(sku).unwrap().unwrap();
        assert_eq!(
            (stock.total_on_hand, stock.total_allocated, stock.total_available),
            (dec!(8), dec!(0), dec!(8))
        );
    }
    let holds =
        db.inventory().list_reservations_by_reference("order", &order.id.to_string()).unwrap();
    assert!(holds.iter().all(|hold| hold.status == ReservationStatus::Fulfilled));
    for hold in holds {
        db.inventory().release_reservation(hold.id).unwrap();
    }
    assert_eq!(db.inventory().get_stock("POST-A").unwrap().unwrap().total_available, dec!(8));
}
#[test]
fn stock_posting_rolls_back_all_lines_when_required_fact_is_suppressed() {
    let (db, order) = fixture();
    for status in [OrderStatus::Confirmed, OrderStatus::Processing] {
        db.orders()
            .update(order.id, UpdateOrder { status: Some(status), ..Default::default() })
            .unwrap();
    }
    let connection = db.pool().get().unwrap();
    let second_hold: String = connection.query_row("SELECT id FROM inventory_reservations WHERE reference_id = ? ORDER BY item_id DESC LIMIT 1", [order.id.to_string()], |row| row.get(0)).unwrap();
    connection.execute_batch(&format!("CREATE TRIGGER suppress_fulfillment_fact BEFORE INSERT ON kernel_outbox WHEN NEW.event_type = 'inventory.reservation_fulfilled.v1' AND NEW.aggregate_id = '{second_hold}' BEGIN SELECT RAISE(IGNORE); END;")).unwrap();
    assert!(
        db.orders()
            .update(
                order.id,
                UpdateOrder { status: Some(OrderStatus::Shipped), ..Default::default() },
            )
            .is_err()
    );
    for sku in ["POST-A", "POST-B"] {
        let stock = db.inventory().get_stock(sku).unwrap().unwrap();
        assert_eq!((stock.total_on_hand, stock.total_allocated), (dec!(10), dec!(2)));
    }
    assert!(
        db.inventory()
            .list_reservations_by_reference("order", &order.id.to_string())
            .unwrap()
            .iter()
            .all(|hold| hold.status == ReservationStatus::Pending)
    );
    assert_eq!(db.orders().get(order.id).unwrap().unwrap().status, OrderStatus::Processing);
    connection.execute_batch("DROP TRIGGER suppress_fulfillment_fact").unwrap();
    db.orders()
        .update(order.id, UpdateOrder { status: Some(OrderStatus::Shipped), ..Default::default() })
        .unwrap();
    assert_eq!(db.inventory().get_stock("POST-A").unwrap().unwrap().total_on_hand, dec!(8));
}

#[test]
fn stock_posting_refuses_suppressed_or_rewritten_inventory_writes() {
    for trigger in [
        "CREATE TRIGGER interfere BEFORE UPDATE ON inventory_reservations WHEN NEW.status = 'fulfilled' BEGIN SELECT RAISE(IGNORE); END;",
        "CREATE TRIGGER interfere BEFORE INSERT ON inventory_transactions WHEN NEW.transaction_type = 'shipment' BEGIN SELECT RAISE(IGNORE); END;",
        "CREATE TRIGGER interfere AFTER UPDATE ON inventory_reservations WHEN NEW.status = 'fulfilled' BEGIN UPDATE inventory_reservations SET status = 'confirmed' WHERE id = NEW.id; END;",
        "CREATE TRIGGER interfere AFTER UPDATE ON inventory_balances WHEN NEW.quantity_on_hand != '10' BEGIN UPDATE inventory_balances SET quantity_on_hand = '99' WHERE item_id = NEW.item_id AND location_id = NEW.location_id; END;",
        "CREATE TRIGGER interfere AFTER INSERT ON inventory_transactions WHEN NEW.transaction_type = 'shipment' BEGIN UPDATE inventory_transactions SET quantity = '0' WHERE id = NEW.id; END;",
        "CREATE TRIGGER interfere AFTER INSERT ON kernel_outbox WHEN NEW.event_type = 'inventory.reservation_fulfilled.v1' BEGIN UPDATE inventory_balances SET quantity_on_hand = '99'; END;",
    ] {
        let (db, order) = fixture();
        for status in [OrderStatus::Confirmed, OrderStatus::Processing] {
            db.orders()
                .update(order.id, UpdateOrder { status: Some(status), ..Default::default() })
                .unwrap();
        }
        let connection = db.pool().get().unwrap();
        let facts_before: i64 = connection
            .query_row("SELECT COUNT(*) FROM kernel_outbox", [], |row| row.get(0))
            .unwrap();
        connection.execute_batch(trigger).unwrap();
        let result = db.orders().update(
            order.id,
            UpdateOrder { status: Some(OrderStatus::Shipped), ..Default::default() },
        );
        assert!(result.is_err(), "must refuse silently changed stock posting: {trigger}");
        for sku in ["POST-A", "POST-B"] {
            let stock = db.inventory().get_stock(sku).unwrap().unwrap();
            assert_eq!(
                (stock.total_on_hand, stock.total_allocated, stock.total_available),
                (dec!(10), dec!(2), dec!(8)),
                "{trigger}"
            );
        }
        let holds =
            db.inventory().list_reservations_by_reference("order", &order.id.to_string()).unwrap();
        assert!(
            holds
                .iter()
                .all(|hold| hold.status == ReservationStatus::Pending && hold.quantity == dec!(2))
        );
        let shipments: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM inventory_transactions WHERE transaction_type = 'shipment'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(shipments, 0, "{trigger}");
        let facts_after: i64 = connection
            .query_row("SELECT COUNT(*) FROM kernel_outbox", [], |row| row.get(0))
            .unwrap();
        assert_eq!(facts_after, facts_before, "{trigger}");
        connection.execute_batch("DROP TRIGGER interfere").unwrap();
        db.orders()
            .update(
                order.id,
                UpdateOrder { status: Some(OrderStatus::Shipped), ..Default::default() },
            )
            .unwrap();
        for _ in 0..2 {
            db.inventory().fulfill_order_stock(order.id.into_uuid()).unwrap();
        }
        assert_eq!(db.inventory().get_stock("POST-A").unwrap().unwrap().total_on_hand, dec!(8));
    }
}

#[test]
fn wave6_partial_ship_stock_cover_fefo_safety_stock_and_netted_picks() {
    use chrono::{Duration, Utc};
    use stateset_core::*;

    let db = SqliteDatabase::in_memory().unwrap();
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "wave6@example.test".into(),
            first_name: "Wave".into(),
            last_name: "Six".into(),
            ..Default::default()
        })
        .unwrap();

    // 1. Safety stock protection + stock cover guard on backordered orders
    let sku_safe = "WAVE6-SAFE";
    db.inventory()
        .create_item(CreateInventoryItem {
            sku: sku_safe.into(),
            name: "Safe Widget".into(),
            initial_quantity: Some(dec!(10)),
            safety_stock: Some(dec!(3)),
            ..Default::default()
        })
        .unwrap();
    // Requesting 8 under RejectIfInsufficient must fail because only 7 are above safety_stock (10 - 3 = 7).
    assert!(matches!(
        db.orders().create(CreateOrder {
            customer_id: customer.id,
            stock_policy: StockPolicy::RejectIfInsufficient,
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: sku_safe.into(),
                name: "Safe Widget".into(),
                quantity: 8,
                unit_price: dec!(10),
                ..Default::default()
            }],
            ..Default::default()
        }),
        Err(CommerceError::InsufficientStock { .. })
    ));
    // Requesting 7 succeeds and reserves 7 while preserving the 3-unit safety buffer.
    let order = db
        .orders()
        .create(CreateOrder {
            customer_id: customer.id,
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: sku_safe.into(),
                name: "Safe Widget".into(),
                quantity: 7,
                unit_price: dec!(10),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    let s = db.inventory().get_stock(sku_safe).unwrap().unwrap();
    assert_eq!(
        (s.total_on_hand, s.total_allocated, s.total_available),
        (dec!(10), dec!(7), dec!(3))
    );

    // 2. Partial shipment atomically deducts ONLY shipped units (3 of 7)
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
    let partial = db
        .orders()
        .ship(
            order.id,
            ShipOrder {
                lines: Some(vec![ShipmentLineInput {
                    order_item_id: order.items[0].id,
                    quantity: 3,
                }]),
                tracking_number: Some("PART-1".into()),
            },
        )
        .unwrap();
    assert_eq!(partial.status, OrderStatus::PartiallyShipped);
    let s = db.inventory().get_stock(sku_safe).unwrap().unwrap();
    assert_eq!(
        (s.total_on_hand, s.total_allocated, s.total_available),
        (dec!(7), dec!(4), dec!(3))
    );
    // fulfill_order_stock works idempotently on partially_shipped too
    db.inventory().fulfill_order_stock(order.id.into_uuid()).unwrap();
    // Ship remaining 4 units
    let full = db.orders().ship(order.id, ShipOrder::default()).unwrap();
    assert_eq!(full.status, OrderStatus::Shipped);
    let s = db.inventory().get_stock(sku_safe).unwrap().unwrap();
    assert_eq!(
        (s.total_on_hand, s.total_allocated, s.total_available),
        (dec!(3), dec!(0), dec!(3))
    );

    // 3. Backordered order without stock refuses to ship (stock cover guard)
    let sku_bo = "WAVE6-BO";
    db.inventory()
        .create_item(CreateInventoryItem {
            sku: sku_bo.into(),
            name: "Backordered".into(),
            initial_quantity: Some(dec!(0)),
            ..Default::default()
        })
        .unwrap();
    let bo_order = db
        .orders()
        .create(CreateOrder {
            customer_id: customer.id,
            stock_policy: StockPolicy::AllowBackorder,
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: sku_bo.into(),
                name: "Backordered".into(),
                quantity: 4,
                unit_price: dec!(10),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    db.orders()
        .update(
            bo_order.id,
            UpdateOrder { status: Some(OrderStatus::Confirmed), ..Default::default() },
        )
        .unwrap();
    db.orders()
        .update(
            bo_order.id,
            UpdateOrder { status: Some(OrderStatus::Processing), ..Default::default() },
        )
        .unwrap();
    assert!(matches!(
        db.orders().ship(bo_order.id, ShipOrder::default()),
        Err(CommerceError::InsufficientStock { .. })
    ));
    // Once stock arrives, shipping reserves + deducts cleanly!
    db.inventory()
        .adjust(AdjustInventory {
            sku: sku_bo.into(),
            location_id: None,
            quantity: dec!(4),
            reason: "Replenishment".into(),
            reference_type: None,
            reference_id: None,
        })
        .unwrap();
    let shipped_bo = db.orders().ship(bo_order.id, ShipOrder::default()).unwrap();
    assert_eq!(shipped_bo.status, OrderStatus::Shipped);
    assert_eq!(db.inventory().get_stock(sku_bo).unwrap().unwrap().total_on_hand, dec!(0));

    // 4. FEFO lot allocation + netted picks + complete_ship order/shipment sync
    let wh = db
        .warehouse()
        .create_warehouse(CreateWarehouse {
            code: "W6-WH".into(),
            name: "Wave 6 Warehouse".into(),
            ..Default::default()
        })
        .unwrap();
    let loc = db
        .warehouse()
        .create_location(CreateLocation {
            warehouse_id: wh.id,
            is_pickable: Some(true),
            is_receivable: Some(true),
            ..Default::default()
        })
        .unwrap();
    let sku_fefo = "WAVE6-FEFO";
    let lot_later = db
        .lots()
        .create(CreateLot {
            sku: sku_fefo.into(),
            quantity: dec!(5),
            expiration_date: Some(Utc::now() + Duration::days(180)),
            ..Default::default()
        })
        .unwrap();
    let lot_sooner = db
        .lots()
        .create(CreateLot {
            sku: sku_fefo.into(),
            quantity: dec!(5),
            expiration_date: Some(Utc::now() + Duration::days(10)),
            ..Default::default()
        })
        .unwrap();
    // Place later-expiring lot first, then sooner-expiring lot
    db.warehouse()
        .adjust_inventory(AdjustLocationInventory {
            location_id: loc.id,
            sku: sku_fefo.into(),
            lot_id: Some(lot_later.id),
            quantity: dec!(5),
            reason: "seed later".into(),
            reference_type: None,
            reference_id: None,
            performed_by: None,
        })
        .unwrap();
    db.warehouse()
        .adjust_inventory(AdjustLocationInventory {
            location_id: loc.id,
            sku: sku_fefo.into(),
            lot_id: Some(lot_sooner.id),
            quantity: dec!(5),
            reason: "seed sooner".into(),
            reference_type: None,
            reference_id: None,
            performed_by: None,
        })
        .unwrap();

    let fefo_order = db
        .orders()
        .create(CreateOrder {
            customer_id: customer.id,
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: sku_fefo.into(),
                name: "Perishable".into(),
                quantity: 3,
                unit_price: dec!(15),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
    // Automated pick creation selects the sooner-expiring lot (FEFO)
    let picks = db.fulfillment().create_picks_for_order(fefo_order.id, wh.id).unwrap();
    assert_eq!(picks.len(), 1);
    assert_eq!(picks[0].lot_id, Some(lot_sooner.id));
    assert_eq!(picks[0].quantity_requested, dec!(3));
    // Re-calling create_picks_for_order nets the already-created pick -> 0 new picks!
    let second_picks = db.fulfillment().create_picks_for_order(fefo_order.id, wh.id).unwrap();
    assert!(second_picks.is_empty());
    // Manual over-pick against the same order line is rejected
    assert!(
        db.fulfillment()
            .create_pick(CreatePickTask {
                wave_id: None,
                order_id: fefo_order.id,
                order_item_id: fefo_order.items[0].id,
                warehouse_id: wh.id,
                sku: sku_fefo.into(),
                product_name: None,
                source_location_id: loc.id,
                quantity_requested: dec!(1),
                lot_id: Some(lot_sooner.id),
                serial_number: None,
                priority: None,
                notes: None,
            })
            .is_err()
    );

    // Complete pick -> pack -> WMS ship and verify linked Shipment + Order both become shipped!
    db.fulfillment()
        .complete_pick(CompletePick {
            pick_id: picks[0].id,
            quantity_picked: dec!(3),
            quantity_short: None,
            short_reason: None,
            lot_id: Some(lot_sooner.id),
            serial_number: None,
            completed_by: Some("picker".into()),
        })
        .unwrap();
    let pack = db
        .fulfillment()
        .create_pack(CreatePackTask { order_id: fefo_order.id, notes: None })
        .unwrap();
    let carton = db
        .fulfillment()
        .add_carton(AddCarton { pack_task_id: pack.id, ..Default::default() })
        .unwrap();
    db.fulfillment()
        .add_carton_item(AddCartonItem {
            carton_id: carton.id,
            sku: sku_fefo.into(),
            quantity: dec!(3),
            lot_id: Some(lot_sooner.id),
            serial_number: None,
        })
        .unwrap();
    let shipment = db
        .shipments()
        .create(CreateShipment {
            order_id: fefo_order.id,
            recipient_name: "Wave Six".into(),
            shipping_address: "123 Main St".into(),
            ..Default::default()
        })
        .unwrap();
    let ship_task = db
        .fulfillment()
        .create_ship(CreateShipTask {
            order_id: fefo_order.id,
            shipment_id: shipment.id,
            pack_task_id: pack.id,
            carrier: Some("UPS".into()),
            service_level: None,
            notes: None,
        })
        .unwrap();
    db.fulfillment()
        .complete_ship(CompleteShip {
            ship_task_id: ship_task.id,
            tracking_number: "1Z-WAVE6".into(),
            shipping_cost: None,
            shipped_by: Some("shipper".into()),
        })
        .unwrap();

    // Verify all 3 surfaces synchronized!
    let synced_shipment = db.shipments().get(shipment.id).unwrap().unwrap();
    assert_eq!(synced_shipment.status, ShipmentStatus::Shipped);
    assert_eq!(synced_shipment.tracking_number.as_deref(), Some("1Z-WAVE6"));
    let synced_order = db.orders().get(fefo_order.id).unwrap().unwrap();
    assert_eq!(synced_order.status, OrderStatus::Shipped);
    assert_eq!(synced_order.items[0].shipped_quantity, 3);
    // Sooner-expiring lot consumed 3 (remaining 2), later lot untouched (remaining 5)
    assert_eq!(db.lots().get(lot_sooner.id).unwrap().unwrap().quantity_remaining, dec!(2));
    assert_eq!(db.lots().get(lot_later.id).unwrap().unwrap().quantity_remaining, dec!(5));
}
