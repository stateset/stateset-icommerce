//! An analytics report covers the period it was asked for, on whichever
//! backend runs this.
//!
//! Three things were wrong on both backends:
//!
//! - Fulfillment metrics took a period and never read it. The four timing
//!   figures were always absent, whatever had shipped.
//! - `LastQuarter` was the same trailing ninety days as `ThisQuarter`, and
//!   `LastYear` was the trailing 365 days, which is mostly this year.
//! - `compare_previous` was never read, and the change in order count went
//!   through a float.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Timelike, Utc};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use stateset_core::*;
use stateset_db::Database;
use uuid::Uuid;

/// Moves a recorded time. The engine stamps each of these with the clock when
/// the thing happens, so a test of durations and periods moves them afterwards.
pub(crate) trait Backdate {
    fn order_placed(&self, order: OrderId, at: DateTime<Utc>);
    fn shipment_shipped(&self, shipment: ShipmentId, at: DateTime<Utc>);
    fn shipment_delivered(&self, shipment: ShipmentId, at: DateTime<Utc>);
}

/// Now, to the second. Both backends work out durations in whole seconds.
fn now() -> DateTime<Utc> {
    Utc::now().with_nanosecond(0).expect("zero nanoseconds is a valid time")
}

const fn noon(date: NaiveDate) -> DateTime<Utc> {
    let time = NaiveTime::from_hms_opt(12, 0, 0).expect("noon is a valid time");
    DateTime::from_naive_utc_and_offset(date.and_time(time), Utc)
}

const fn hours(n: i64) -> Duration {
    Duration::hours(n)
}

fn customer(db: &dyn Database) -> CustomerId {
    db.customers()
        .create(CreateCustomer {
            email: format!("analytics-{}@example.com", Uuid::new_v4()),
            first_name: "Period".into(),
            last_name: "Report".into(),
            ..Default::default()
        })
        .unwrap()
        .id
}

/// An order for one unit at `total`, so its total is that amount.
fn order(db: &dyn Database, total: Decimal) -> OrderId {
    db.orders()
        .create(CreateOrder {
            customer_id: customer(db),
            items: vec![CreateOrderItem {
                product_id: ProductId::new(),
                sku: format!("AP-{}", &Uuid::new_v4().simple().to_string()[..12]),
                name: "Period report".into(),
                quantity: 1,
                unit_price: total,
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap_or_else(|e| panic!("create an order of {total}: {e}"))
        .id
}

fn order_placed_at(
    db: &dyn Database,
    clock: &dyn Backdate,
    total: Decimal,
    at: DateTime<Utc>,
) -> OrderId {
    let id = order(db, total);
    clock.order_placed(id, at);
    id
}

struct Journey {
    shipped_after: Duration,
    delivered_after_shipping: Option<Duration>,
    estimate_after_placing: Option<Duration>,
}

/// A shipment of `order`, which was placed at `placed`, moved along `journey`.
fn shipment(
    db: &dyn Database,
    clock: &dyn Backdate,
    order: OrderId,
    placed: DateTime<Utc>,
    journey: &Journey,
) {
    let shipments = db.shipments();
    let created = shipments
        .create(CreateShipment {
            order_id: order,
            recipient_name: "Period Report".into(),
            shipping_address: "1 Quarter Street".into(),
            estimated_delivery: journey.estimate_after_placing.map(|after| placed + after),
            ..Default::default()
        })
        .unwrap_or_else(|e| panic!("create a shipment: {e}"));
    let id = created.id;
    let shipped_at = placed + journey.shipped_after;
    shipments.mark_processing(id).unwrap_or_else(|e| panic!("start processing: {e}"));
    shipments.mark_ready(id).unwrap_or_else(|e| panic!("make ready: {e}"));
    shipments.ship(id, None).unwrap_or_else(|e| panic!("ship: {e}"));
    clock.shipment_shipped(id, shipped_at);
    if let Some(after) = journey.delivered_after_shipping {
        shipments.mark_in_transit(id).unwrap_or_else(|e| panic!("put in transit: {e}"));
        shipments.mark_out_for_delivery(id).unwrap_or_else(|e| panic!("send out: {e}"));
        shipments.mark_delivered(id).unwrap_or_else(|e| panic!("deliver: {e}"));
        clock.shipment_delivered(id, shipped_at + after);
    }
}

fn fulfillment(db: &dyn Database, query: AnalyticsQuery) -> FulfillmentMetrics {
    db.analytics().get_fulfillment_metrics(query).expect("fulfillment metrics")
}

fn sales(db: &dyn Database, query: AnalyticsQuery) -> SalesSummary {
    db.analytics().get_sales_summary(query).expect("sales summary")
}

/// Three shipments in the last ten days and one a hundred days ago.
///
/// | Shipment | Ships after | Arrives after shipping | Against its estimate |
/// | --- | --- | --- | --- |
/// | A | 12 h | 48 h | a day early |
/// | B1 | 36 h | 96 h | 32 h late |
/// | B2 | 48 h | still on its way | none given |
/// | C (old) | 1 h | 24 h | 5 h early |
fn four_shipments(db: &dyn Database, clock: &dyn Backdate, now: DateTime<Utc>) {
    let placed = now - Duration::days(10);
    let a = order_placed_at(db, clock, dec!(10), placed);
    shipment(
        db,
        clock,
        a,
        placed,
        &Journey {
            shipped_after: hours(12),
            delivered_after_shipping: Some(hours(48)),
            estimate_after_placing: Some(hours(84)),
        },
    );
    let b = order_placed_at(db, clock, dec!(10), placed);
    shipment(
        db,
        clock,
        b,
        placed,
        &Journey {
            shipped_after: hours(36),
            delivered_after_shipping: Some(hours(96)),
            estimate_after_placing: Some(hours(100)),
        },
    );
    shipment(
        db,
        clock,
        b,
        placed,
        &Journey {
            shipped_after: hours(48),
            delivered_after_shipping: None,
            estimate_after_placing: None,
        },
    );
    let long_ago = now - Duration::days(100);
    let c = order_placed_at(db, clock, dec!(10), long_ago);
    shipment(
        db,
        clock,
        c,
        long_ago,
        &Journey {
            shipped_after: hours(1),
            delivered_after_shipping: Some(hours(24)),
            estimate_after_placing: Some(hours(30)),
        },
    );
}

/// The timing figures describe the shipments of the period asked for.
pub(crate) fn fulfillment_metrics_cover_the_period_asked_for(
    db: &dyn Database,
    clock: &dyn Backdate,
) {
    let now = now();
    four_shipments(db, clock, now);

    // The last thirty days hold A, B1 and B2. It is also the default period.
    for query in [AnalyticsQuery::new(), AnalyticsQuery::new().period(TimePeriod::Last30Days)] {
        let recent = fulfillment(db, query);
        assert_eq!(recent.avg_time_to_ship_hours, Some(dec!(32)), "(12 + 36 + 48) / 3");
        assert_eq!(recent.avg_time_to_deliver_hours, Some(dec!(72)), "(48 + 96) / 2");
        assert_eq!(recent.on_time_delivery_percent, Some(dec!(50)), "A on time, B1 late");
    }

    // All time adds C.
    let all = fulfillment(db, AnalyticsQuery::new().period(TimePeriod::AllTime));
    assert_eq!(all.avg_time_to_ship_hours, Some(dec!(24.25)), "(12 + 36 + 48 + 1) / 4");
    assert_eq!(all.avg_time_to_deliver_hours, Some(dec!(56)), "(48 + 96 + 24) / 3");
    assert_eq!(
        all.on_time_delivery_percent.map(|p| p.round_dp(20)),
        Some((dec!(200) / dec!(3)).round_dp(20)),
        "A and C on time, B1 late"
    );

    // A range around C alone.
    let old = fulfillment(
        db,
        AnalyticsQuery::new().date_range(now - Duration::days(101), now - Duration::days(90)),
    );
    assert_eq!(old.avg_time_to_ship_hours, Some(dec!(1)));
    assert_eq!(old.avg_time_to_deliver_hours, Some(dec!(24)));
    assert_eq!(old.on_time_delivery_percent, Some(dec!(100)));
}

/// A period in which nothing shipped has no timing figures, not zeroes.
pub(crate) fn fulfillment_metrics_of_a_quiet_period_are_absent(
    db: &dyn Database,
    clock: &dyn Backdate,
) {
    let now = now();
    four_shipments(db, clock, now);

    let quiet = fulfillment(
        db,
        AnalyticsQuery::new().date_range(now - Duration::days(400), now - Duration::days(300)),
    );
    assert_eq!(quiet.avg_time_to_ship_hours, None);
    assert_eq!(quiet.avg_time_to_deliver_hours, None);
    assert_eq!(quiet.on_time_delivery_percent, None);

    // Shipped in the period but not yet delivered: a time to ship and nothing
    // about delivery. B2 shipped 48 h after an order placed ten days ago.
    let shipped_only = fulfillment(
        db,
        AnalyticsQuery::new()
            .date_range(now - Duration::days(10) + hours(47), now - Duration::days(10) + hours(49)),
    );
    assert_eq!(shipped_only.avg_time_to_ship_hours, Some(dec!(48)));
    assert_eq!(shipped_only.avg_time_to_deliver_hours, None);
    assert_eq!(shipped_only.on_time_delivery_percent, None);

    // No order carries a date it was promised to ship by, so there is nothing
    // to measure shipping against in any period.
    for period in [TimePeriod::Last30Days, TimePeriod::AllTime] {
        assert_eq!(
            fulfillment(db, AnalyticsQuery::new().period(period)).on_time_shipping_percent,
            None
        );
    }
}

/// `LastQuarter` and `LastYear` are the calendar quarter and year before this
/// one, and hold nothing from this one.
pub(crate) fn last_quarter_and_last_year_are_calendar_periods(
    db: &dyn Database,
    clock: &dyn Backdate,
) {
    let today = Utc::now().date_naive();
    let this_quarter_starts = NaiveDate::from_ymd_opt(today.year(), today.month0() / 3 * 3 + 1, 1)
        .expect("first day of this quarter");
    let last_day_of_last_quarter = this_quarter_starts.pred_opt().expect("a day before");
    let middle_of_last_year =
        NaiveDate::from_ymd_opt(today.year() - 1, 6, 15).expect("15 June last year");

    let _today = order(db, dec!(10));
    let _last_quarter = order_placed_at(db, clock, dec!(25), noon(last_day_of_last_quarter));
    let _last_year = order_placed_at(db, clock, dec!(40), noon(middle_of_last_year));

    // In the first quarter of a year, last quarter was last year's fourth.
    let last_quarter_was_last_year = last_day_of_last_quarter.year() < today.year();
    let (this_year, last_year) =
        if last_quarter_was_last_year { (dec!(10), dec!(65)) } else { (dec!(35), dec!(40)) };

    let revenue = |period| sales(db, AnalyticsQuery::new().period(period)).total_revenue;
    assert_eq!(revenue(TimePeriod::ThisQuarter), dec!(10), "this quarter: today's order");
    assert_eq!(revenue(TimePeriod::LastQuarter), dec!(25), "last quarter: its last day's order");
    assert_eq!(revenue(TimePeriod::ThisYear), this_year, "this year");
    assert_eq!(revenue(TimePeriod::LastYear), last_year, "last year");
    assert_eq!(revenue(TimePeriod::AllTime), dec!(75), "all time: every order");
}

/// A sales summary compares with the period before unless told not to.
pub(crate) fn sales_summary_compares_with_the_period_before_unless_told_not_to(
    db: &dyn Database,
    clock: &dyn Backdate,
) {
    let now = now();
    // A day that ends an hour from now, and the day before it.
    let (start, end) = (now - hours(23), now + hours(1));
    for _ in 0..3 {
        let _the_day_before = order_placed_at(db, clock, dec!(10), now - hours(36));
    }
    for _ in 0..4 {
        let _in_the_day = order(db, dec!(10));
    }
    let one_third_more = (dec!(100) / dec!(3)).round_dp(20);

    for query in [
        AnalyticsQuery::new().date_range(start, end),
        AnalyticsQuery::new().date_range(start, end).compare_previous(true),
    ] {
        let compared = sales(db, query);
        assert_eq!(compared.order_count, 4);
        assert_eq!(compared.total_revenue, dec!(40));
        assert_eq!(
            compared.revenue_change_percent.map(|p| p.round_dp(20)),
            Some(one_third_more),
            "40 after 30"
        );
        assert_eq!(
            compared.order_count_change_percent.map(|p| p.round_dp(20)),
            Some(one_third_more),
            "four orders after three"
        );
    }

    let alone = sales(db, AnalyticsQuery::new().date_range(start, end).compare_previous(false));
    assert_eq!(alone.order_count, 4);
    assert_eq!(alone.total_revenue, dec!(40));
    assert_eq!(alone.revenue_change_percent, None);
    assert_eq!(alone.order_count_change_percent, None);
}
