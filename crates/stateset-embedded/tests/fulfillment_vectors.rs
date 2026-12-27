#![cfg(feature = "sqlite")]
//! Match the persisted business state checked by Node, Python and MCP.
use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde::Deserialize;
use stateset_core::{CreateCustomer, CreateOrder, CreateOrderItem, OrderStatus, ShipmentLineInput};
use stateset_embedded::Commerce;
use uuid::Uuid;

#[derive(Deserialize)]
struct Scenario {
    ordered: BTreeMap<String, i32>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    sku: String,
    quantity: i32,
    reject: bool,
    status: OrderStatus,
    shipped: BTreeMap<String, i32>,
}

#[test]
fn split_shipment_matches_shared_fixture() {
    let scenario: Scenario =
        serde_json::from_str(include_str!("../../../bindings/test-vectors/fulfillment-v1.json"))
            .expect("shared fulfillment fixture");
    let commerce = Commerce::new(":memory:").expect("open store");
    let buyer = commerce
        .customers()
        .create(CreateCustomer {
            email: "split@example.invalid".into(),
            first_name: "Test".into(),
            last_name: "Buyer".into(),
            ..Default::default()
        })
        .expect("buyer");
    let orders = commerce.orders();
    let order = orders
        .create(CreateOrder {
            customer_id: buyer.id,
            items: scenario
                .ordered
                .into_iter()
                .map(|(sku, quantity)| CreateOrderItem {
                    product_id: Uuid::new_v4().into(),
                    name: sku.clone(),
                    sku,
                    quantity,
                    unit_price: Decimal::ONE,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
        .expect("order");
    orders.update_status(order.id, OrderStatus::Confirmed).expect("confirm");
    let mut current = orders.update_status(order.id, OrderStatus::Processing).expect("process");
    for step in scenario.steps {
        let item = current.items.iter().find(|line| line.sku == step.sku).expect("known SKU");
        let lines = vec![ShipmentLineInput { order_item_id: item.id, quantity: step.quantity }];
        let result = orders.ship_lines(order.id, None, Some(lines));
        assert_eq!(result.is_err(), step.reject, "{result:?}");
        let before = current.version;
        current = orders.get(order.id).expect("reload").expect("order present");
        if step.reject {
            assert_eq!(current.version, before);
        }
        assert_eq!(current.status, step.status);
        let counts: BTreeMap<_, _> =
            current.items.iter().map(|line| (line.sku.clone(), line.shipped_quantity)).collect();
        assert_eq!(counts, step.shipped);
    }
}
