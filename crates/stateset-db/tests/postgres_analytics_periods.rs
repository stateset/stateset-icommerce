#![cfg(feature = "postgres")]
//! Analytics reports cover the period asked for, on PostgreSQL. Bodies are
//! shared with `sqlite_analytics_periods.rs`.

#[path = "support/analytics_periods.rs"]
mod periods;

use chrono::{DateTime, Utc};
use periods::Backdate;
use stateset_core::{OrderId, ShipmentId};
use stateset_db::Database;
use uuid::Uuid;

struct Clock<'a> {
    rt: &'a tokio::runtime::Runtime,
    pool: sqlx::PgPool,
}

impl Clock<'_> {
    fn set(&self, sql: &str, at: DateTime<Utc>, id: Uuid) {
        let changed = self
            .rt
            .block_on(sqlx::query(sql).bind(at).bind(id).execute(&self.pool))
            .expect(sql)
            .rows_affected();
        assert_eq!(changed, 1, "{sql}");
    }
}

impl Backdate for Clock<'_> {
    fn order_placed(&self, order: OrderId, at: DateTime<Utc>) {
        self.set(
            "UPDATE orders SET created_at = $1, order_date = $1 WHERE id = $2",
            at,
            order.into_uuid(),
        );
    }

    fn shipment_shipped(&self, shipment: ShipmentId, at: DateTime<Utc>) {
        self.set("UPDATE shipments SET shipped_at = $1 WHERE id = $2", at, shipment.into_uuid());
    }

    fn shipment_delivered(&self, shipment: ShipmentId, at: DateTime<Utc>) {
        self.set("UPDATE shipments SET delivered_at = $1 WHERE id = $2", at, shipment.into_uuid());
    }
}

fn run(test: impl FnOnce(&dyn Database, &dyn Backdate)) {
    // Fails without a database unless skipping was allowed explicitly, so a
    // run that has no PostgreSQL cannot report these tests as passed.
    let Some(url) = stateset_test_utils::postgres_url() else {
        eprintln!("POSTGRES_URL/DATABASE_URL not set; skipping PostgreSQL analytics period test");
        return;
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let schema = format!("analytics_periods_{}", Uuid::new_v4().simple());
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
        test(&db, &Clock { rt: &rt, pool: db.pool().clone() });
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
fn fulfillment_metrics_cover_the_period_asked_for() {
    run(periods::fulfillment_metrics_cover_the_period_asked_for);
}

#[test]
fn fulfillment_metrics_of_a_quiet_period_are_absent() {
    run(periods::fulfillment_metrics_of_a_quiet_period_are_absent);
}

#[test]
fn last_quarter_and_last_year_are_calendar_periods() {
    run(periods::last_quarter_and_last_year_are_calendar_periods);
}

#[test]
fn sales_summary_compares_with_the_period_before_unless_told_not_to() {
    run(periods::sales_summary_compares_with_the_period_before_unless_told_not_to);
}
