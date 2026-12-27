#![cfg(feature = "postgres")]
#[path = "support/erp_purchase_controls.rs"]
mod controls;

fn run_isolated(prefix: &str, f: impl FnOnce(&stateset_db::PostgresDatabase)) {
    let Ok(url) = std::env::var("POSTGRES_URL").or_else(|_| std::env::var("DATABASE_URL")) else {
        return;
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let schema = format!("{prefix}_{}", uuid::Uuid::new_v4().simple());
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
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&db)));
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
fn approved_lines_are_immutable() {
    run_isolated("po_immutable", |db| controls::approved_lines_are_immutable(db));
}
#[test]
fn receipt_serials_and_line_statuses() {
    run_isolated("po_serials", |db| controls::receipt_serials_and_line_statuses(db));
}
#[test]
fn po_backorders_consume_received_stock() {
    run_isolated("po_backorders", |db| controls::po_backorders_consume_received_stock(db));
}
#[test]
fn wave5_po_locks_netted_rejections_partial_match_and_landed_cost() {
    run_isolated("po_wave5", |db| {
        controls::wave5_po_locks_netted_rejections_partial_match_and_landed_cost(db)
    });
}
