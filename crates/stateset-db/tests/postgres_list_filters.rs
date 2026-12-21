#![cfg(feature = "postgres")]
//! The list and count filters on PostgreSQL. Bodies are shared with
//! `sqlite_list_filters.rs`.

#[path = "support/list_filters.rs"]
mod filters;

fn run(test: impl FnOnce(&dyn stateset_db::Database)) {
    // Fails without a database unless skipping was allowed explicitly, so a
    // run that has no PostgreSQL cannot report these tests as passed.
    let Some(url) = stateset_test_utils::postgres_url() else {
        eprintln!("POSTGRES_URL/DATABASE_URL not set; skipping PostgreSQL list-filter test");
        return;
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let schema = format!("list_filters_{}", uuid::Uuid::new_v4().simple());
    let (db, admin) = rt.block_on(async {
        let admin = sqlx::PgPool::connect(&url).await.expect("connect to test database");
        sqlx::query(&format!("CREATE SCHEMA {schema}"))
            .execute(&admin)
            .await
            .expect("create isolated schema");
        let separator = if url.contains('?') { '&' } else { '?' };
        let scoped_url = format!("{url}{separator}options=-csearch_path%3D{schema}%2Cpublic");
        let db = stateset_db::PostgresDatabase::connect(scoped_url)
            .await
            .expect("migrate fresh PostgreSQL store");
        (db, admin)
    });
    // Repository traits are synchronous and intentionally refuse calls from
    // inside an entered Tokio runtime (including spawn_blocking workers).
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        test(&db);
    }));
    rt.block_on(async {
        db.pool().close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
            .execute(&admin)
            .await
            .expect("remove test schema");
    });
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
}

#[test]
fn payments() {
    run(filters::payments);
}

#[test]
fn invoices() {
    run(filters::invoices);
}

#[test]
fn carts() {
    run(filters::carts);
}

#[test]
fn lots() {
    run(filters::lots);
}

#[test]
fn warranties() {
    run(filters::warranties);
}

#[test]
fn warehouse() {
    run(filters::warehouse);
}

#[test]
fn put_aways() {
    run(filters::put_aways);
}

#[test]
fn pack_tasks() {
    run(filters::pack_tasks);
}

#[test]
fn credit() {
    run(filters::credit);
}

#[test]
fn receivables() {
    run(filters::receivables);
}

#[test]
fn backorders() {
    run(filters::backorders);
}

#[test]
fn inventory() {
    run(filters::inventory);
}

#[test]
fn ledger_account_transactions() {
    run(filters::ledger_account_transactions);
}

#[test]
fn suppliers() {
    run(filters::suppliers);
}

#[test]
fn quality() {
    run(filters::quality);
}
