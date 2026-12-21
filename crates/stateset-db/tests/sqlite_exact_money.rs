#![cfg(feature = "sqlite")]
//! Documents keep the money they are written with, on SQLite. Bodies are
//! shared with `postgres_exact_money.rs`.

#[path = "support/exact_money.rs"]
mod money;

fn db() -> stateset_db::SqliteDatabase {
    stateset_db::SqliteDatabase::in_memory().expect("in-memory sqlite")
}

#[test]
fn orders() {
    money::orders(&db());
}

#[test]
fn shipments() {
    money::shipments(&db());
}

#[test]
fn suppliers() {
    money::suppliers(&db());
}

#[test]
fn purchase_orders() {
    money::purchase_orders(&db());
}

#[test]
fn warranty_claims() {
    money::warranty_claims(&db());
}

#[test]
fn large_bill() {
    money::large_bill(&db());
}

#[test]
fn large_gift_card() {
    money::large_gift_card(&db());
}

#[test]
fn large_subscription_plan() {
    money::large_subscription_plan(&db());
}

#[test]
fn large_cost_layer() {
    money::large_cost_layer(&db());
}
