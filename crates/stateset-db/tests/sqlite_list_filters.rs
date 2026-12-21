#![cfg(feature = "sqlite")]
//! The list and count filters on SQLite. Bodies are shared with
//! `postgres_list_filters.rs`.

#[path = "support/list_filters.rs"]
mod filters;

fn db() -> stateset_db::SqliteDatabase {
    stateset_db::SqliteDatabase::in_memory().expect("in-memory sqlite")
}

#[test]
fn payments() {
    filters::payments(&db());
}

#[test]
fn invoices() {
    filters::invoices(&db());
}

#[test]
fn carts() {
    filters::carts(&db());
}

#[test]
fn lots() {
    filters::lots(&db());
}

#[test]
fn warranties() {
    filters::warranties(&db());
}

#[test]
fn warehouse() {
    filters::warehouse(&db());
}

#[test]
fn put_aways() {
    filters::put_aways(&db());
}

#[test]
fn pack_tasks() {
    filters::pack_tasks(&db());
}

#[test]
fn credit() {
    filters::credit(&db());
}

#[test]
fn receivables() {
    filters::receivables(&db());
}

#[test]
fn backorders() {
    filters::backorders(&db());
}

#[test]
fn inventory() {
    filters::inventory(&db());
}

#[test]
fn ledger_account_transactions() {
    filters::ledger_account_transactions(&db());
}

#[test]
fn suppliers() {
    filters::suppliers(&db());
}

#[test]
fn quality() {
    filters::quality(&db());
}
