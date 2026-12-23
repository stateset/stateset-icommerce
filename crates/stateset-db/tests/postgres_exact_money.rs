#![cfg(feature = "postgres")]
//! Documents keep the money they are written with, on PostgreSQL. Bodies are
//! shared with `sqlite_exact_money.rs`.

#[path = "support/exact_money.rs"]
mod money;

fn run(test: impl FnOnce(&dyn stateset_db::Database)) {
    // Fails without a database unless skipping was allowed explicitly, so a
    // run that has no PostgreSQL cannot report these tests as passed.
    let Some(url) = stateset_test_utils::postgres_url() else {
        eprintln!("POSTGRES_URL/DATABASE_URL not set; skipping PostgreSQL exact-money test");
        return;
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let schema = format!("exact_money_{}", uuid::Uuid::new_v4().simple());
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
fn orders() {
    run(money::orders);
}

#[test]
fn shipments() {
    run(money::shipments);
}

#[test]
fn suppliers() {
    run(money::suppliers);
}

#[test]
fn purchase_orders() {
    run(money::purchase_orders);
}

#[test]
fn warranty_claims() {
    run(money::warranty_claims);
}

#[test]
fn large_bill() {
    run(money::large_bill);
}

#[test]
fn large_gift_card() {
    run(money::large_gift_card);
}

#[test]
fn large_subscription_plan() {
    run(money::large_subscription_plan);
}

#[test]
fn large_cost_layer() {
    run(money::large_cost_layer);
}
