#![cfg(feature = "sqlite")]
//! Analytics reports cover the period asked for, on SQLite. Bodies are shared
//! with `postgres_analytics_periods.rs`.

#[path = "support/analytics_periods.rs"]
mod periods;

use chrono::{DateTime, Utc};
use periods::Backdate;
use stateset_core::{OrderId, ShipmentId};
use stateset_db::{Database, SqliteDatabase};

struct Clock<'a>(&'a SqliteDatabase);

impl Clock<'_> {
    fn set(&self, sql: &str, at: DateTime<Utc>, id: String) {
        let changed =
            self.0.conn().expect("connection").execute(sql, [at.to_rfc3339(), id]).expect(sql);
        assert_eq!(changed, 1, "{sql}");
    }
}

impl Backdate for Clock<'_> {
    fn order_placed(&self, order: OrderId, at: DateTime<Utc>) {
        self.set(
            "UPDATE orders SET created_at = ?1, order_date = ?1 WHERE id = ?2",
            at,
            order.to_string(),
        );
    }

    fn shipment_shipped(&self, shipment: ShipmentId, at: DateTime<Utc>) {
        self.set("UPDATE shipments SET shipped_at = ?1 WHERE id = ?2", at, shipment.to_string());
    }

    fn shipment_delivered(&self, shipment: ShipmentId, at: DateTime<Utc>) {
        self.set("UPDATE shipments SET delivered_at = ?1 WHERE id = ?2", at, shipment.to_string());
    }
}

fn run(test: impl FnOnce(&dyn Database, &dyn Backdate)) {
    let db = SqliteDatabase::in_memory().expect("in-memory sqlite");
    test(&db, &Clock(&db));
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
