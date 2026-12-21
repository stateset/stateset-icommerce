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
