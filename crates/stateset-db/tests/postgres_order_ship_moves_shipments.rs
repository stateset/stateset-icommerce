#![cfg(feature = "postgres")]
//! PostgreSQL twin of the SQLite rule in `sqlite_partial_shipments.rs`: an
//! order that ships in full carries its open shipment records (`pending`,
//! `processing`, `ready_to_ship`) to `shipped`, a shipment without a tracking
//! number adopts the order's, one with its own keeps it, holds and
//! cancellations are left alone, and a partial shipment moves nothing.

use rust_decimal_macros::dec;
use stateset_core::{
    CreateCustomer, CreateOrder, CreateOrderItem, CreateShipment, CustomerId, Order, OrderStatus,
    ProductId, ShipOrder, ShipmentLineInput, ShipmentStatus, ShippingCarrier, UpdateOrder,
    UpdateShipment,
};
use stateset_db::PostgresDatabase;
use uuid::Uuid;

async fn connect() -> Option<PostgresDatabase> {
    let url = stateset_test_utils::postgres_url()?;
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

async fn customer(db: &PostgresDatabase) -> CustomerId {
    db.customers()
        .create_async(CreateCustomer {
            email: format!("pg-follow-{}@example.com", Uuid::new_v4()),
            first_name: "Pg".into(),
            last_name: "Follow".into(),
            ..Default::default()
        })
        .await
        .expect("create customer")
        .id
}

/// A two-unit, single-line order advanced to `Processing`.
async fn processing_order(db: &PostgresDatabase) -> Order {
    let customer_id = customer(db).await;
    let order = db
        .orders()
        .create_async(CreateOrder {
            customer_id,
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: format!("PG-FOLLOW-{}", Uuid::new_v4()),
                name: "Widget".into(),
                quantity: 2,
                unit_price: dec!(10.00),
                ..Default::default()
            }],
            ..Default::default()
        })
        .await
        .expect("create order");
    for status in [OrderStatus::Confirmed, OrderStatus::Processing] {
        db.orders()
            .update_async(
                order.id.into_uuid(),
                UpdateOrder { status: Some(status), ..Default::default() },
            )
            .await
            .expect("advance status");
    }
    order
}

async fn open_shipment(db: &PostgresDatabase, order: &Order, name: &str) -> Uuid {
    db.shipments()
        .create_async(CreateShipment {
            order_id: order.id,
            recipient_name: name.into(),
            shipping_address: "1 Main St".into(),
            carrier: Some(ShippingCarrier::Ups),
            ..Default::default()
        })
        .await
        .expect("create shipment")
        .id
        .into_uuid()
}

async fn load(db: &PostgresDatabase, id: Uuid) -> stateset_core::Shipment {
    db.shipments().get_async(id).await.expect("load").expect("shipment")
}

async fn facts(db: &PostgresDatabase, id: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT payload->>'status' FROM kernel_outbox
         WHERE event_type = 'shipment.status_changed' AND aggregate_id = $1
         ORDER BY created_at, id",
    )
    .bind(id.to_string())
    .fetch_all(db.pool())
    .await
    .expect("shipment facts")
}

#[tokio::test]
async fn postgres_full_order_ship_carries_open_shipments_but_partial_does_not() {
    let db = require_db!();
    let order = processing_order(&db).await;
    let pending = open_shipment(&db, &order, "Pending").await;
    let processing = open_shipment(&db, &order, "Processing").await;
    db.shipments().mark_processing_async(processing).await.expect("processing");
    let ready = open_shipment(&db, &order, "Ready").await;
    db.shipments().mark_processing_async(ready).await.expect("processing");
    db.shipments().mark_ready_async(ready).await.expect("ready");
    let held = open_shipment(&db, &order, "Held").await;
    db.shipments().hold_async(held).await.expect("hold");
    let cancelled = open_shipment(&db, &order, "Cancelled").await;
    db.shipments().cancel_async(cancelled).await.expect("cancel");
    let labelled = open_shipment(&db, &order, "Labelled").await;
    db.shipments()
        .update_async(
            labelled,
            UpdateShipment { tracking_number: Some("OWN-LABEL".into()), ..Default::default() },
        )
        .await
        .expect("label");

    // A partial shipment cannot say which package moved: nothing follows.
    let line = order.items[0].id;
    let partial = db
        .orders()
        .ship_async(
            order.id.into_uuid(),
            ShipOrder {
                tracking_number: Some("1Z-PG-PARTIAL".into()),
                lines: Some(vec![ShipmentLineInput { order_item_id: line, quantity: 1 }]),
            },
        )
        .await
        .expect("partial ship");
    assert_eq!(partial.status, OrderStatus::PartiallyShipped);
    for id in [pending, processing, ready, labelled] {
        assert_ne!(
            load(&db, id).await.status,
            ShipmentStatus::Shipped,
            "a partial ship moved an open shipment"
        );
        assert!(facts(&db, id).await.is_empty());
    }
    assert_eq!(load(&db, pending).await.tracking_number, None);

    let shipped = db
        .orders()
        .ship_async(
            order.id.into_uuid(),
            ShipOrder { tracking_number: Some("1Z-PG-FOLLOW".into()), lines: None },
        )
        .await
        .expect("ship remainder");
    assert_eq!(shipped.status, OrderStatus::Shipped);

    for id in [pending, processing, ready] {
        let moved = load(&db, id).await;
        assert_eq!(
            moved.status,
            ShipmentStatus::Shipped,
            "an open shipment should follow the order"
        );
        assert_eq!(moved.tracking_number.as_deref(), Some("1Z-PG-FOLLOW"));
        assert!(moved.tracking_url.as_deref().is_some_and(|u| u.contains("1Z-PG-FOLLOW")));
        assert!(moved.shipped_at.is_some());
        assert_eq!(facts(&db, id).await, vec!["shipped".to_string()]);
    }
    assert_eq!(load(&db, held).await.status, ShipmentStatus::OnHold);
    assert!(facts(&db, held).await.is_empty());
    assert_eq!(load(&db, cancelled).await.status, ShipmentStatus::Cancelled);
    assert!(facts(&db, cancelled).await.is_empty());
    let own = load(&db, labelled).await;
    assert_eq!(own.status, ShipmentStatus::Shipped);
    assert_eq!(own.tracking_number.as_deref(), Some("OWN-LABEL"));
}

#[tokio::test]
async fn postgres_status_update_to_shipped_carries_open_shipments() {
    let db = require_db!();
    let order = processing_order(&db).await;
    let pending = open_shipment(&db, &order, "Pending").await;
    db.orders()
        .update_async(
            order.id.into_uuid(),
            UpdateOrder { status: Some(OrderStatus::Shipped), ..Default::default() },
        )
        .await
        .expect("ship via status update");
    let moved = load(&db, pending).await;
    assert_eq!(moved.status, ShipmentStatus::Shipped);
    assert!(moved.shipped_at.is_some());
}

#[tokio::test]
async fn postgres_failed_atomic_overship_on_pending_order_leaves_state_unchanged() {
    let db = require_db!();
    let customer_id = customer(&db).await;
    let order = db
        .orders()
        .create_async(CreateOrder {
            customer_id,
            items: vec![
                CreateOrderItem {
                    product_id: ProductId::new(),
                    sku: format!("PG-ATOM-A-{}", Uuid::new_v4()),
                    name: "Item A".into(),
                    quantity: 1,
                    unit_price: dec!(25.00),
                    ..Default::default()
                },
                CreateOrderItem {
                    product_id: ProductId::new(),
                    sku: format!("PG-ATOM-B-{}", Uuid::new_v4()),
                    name: "Item B".into(),
                    quantity: 1,
                    unit_price: dec!(35.00),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .await
        .expect("create pending order");
    assert_eq!(order.status, OrderStatus::Pending);
    assert_eq!(order.version, 1);

    let outbox_before: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM kernel_outbox WHERE aggregate_id = $1")
            .bind(order.id.to_string())
            .fetch_one(db.pool())
            .await
            .expect("count outbox before");

    // Attempt to over-ship 2 units on a 1-unit line of a Pending order with
    // auto_advance=true: must reject atomically with zero persisted mutations.
    let err = db
        .orders()
        .ship_atomic_async(
            order.id.into_uuid(),
            ShipOrder {
                tracking_number: Some("1Z-PG-OVERSHIP".into()),
                lines: Some(vec![ShipmentLineInput {
                    order_item_id: order.items[0].id,
                    quantity: 2,
                }]),
            },
            true,
        )
        .await
        .expect_err("over-shipping must fail");
    assert!(
        matches!(err, stateset_core::CommerceError::ShipmentExceedsOrdered { .. }),
        "expected ShipmentExceedsOrdered, got {err:?}"
    );

    let after = db.orders().get_async(order.id.into_uuid()).await.expect("load").expect("order");
    assert_eq!(after.status, OrderStatus::Pending, "status must remain Pending after failed ship");
    assert_eq!(after.version, 1, "version must remain 1 after failed ship");
    assert_eq!(after.items[0].shipped_quantity, 0);
    assert_eq!(after.items[1].shipped_quantity, 0);

    let outbox_after: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM kernel_outbox WHERE aggregate_id = $1")
            .bind(order.id.to_string())
            .fetch_one(db.pool())
            .await
            .expect("count outbox after");
    assert_eq!(outbox_after, outbox_before, "no outbox events may be emitted on rollback");

    // A valid partial shipment directly from Pending succeeds atomically in one transaction.
    let partial = db
        .orders()
        .ship_atomic_async(
            order.id.into_uuid(),
            ShipOrder {
                tracking_number: Some("1Z-PG-PART-A".into()),
                lines: Some(vec![ShipmentLineInput {
                    order_item_id: order.items[0].id,
                    quantity: 1,
                }]),
            },
            true,
        )
        .await
        .expect("atomic partial ship from Pending");
    assert_eq!(partial.status, OrderStatus::PartiallyShipped);
    assert_eq!(partial.version, 2);
    assert_eq!(partial.items[0].shipped_quantity, 1);
    assert_eq!(partial.items[1].shipped_quantity, 0);
}
