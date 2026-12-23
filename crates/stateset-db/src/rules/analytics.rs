//! Analytics rules shared by both backends.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc};
use rust_decimal::Decimal;
use stateset_core::{AnalyticsQuery, TimePeriod};

const fn start_of_day(date: NaiveDate) -> DateTime<Utc> {
    DateTime::from_naive_utc_and_offset(date.and_time(NaiveTime::MIN), Utc)
}

/// The last instant of `date`: one nanosecond before the next day starts.
///
/// Every analytics query includes both ends of its range. Ending a day a whole
/// second before midnight left an order placed in that second out of the day,
/// and so out of the month, quarter and year it closed.
fn end_of_day(date: NaiveDate) -> DateTime<Utc> {
    start_of_day(date) + Duration::days(1) - Duration::nanoseconds(1)
}

fn first_day_of_month(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

/// The first day of the calendar quarter `date` falls in: 1 January, 1 April,
/// 1 July or 1 October.
fn first_day_of_quarter(date: NaiveDate) -> NaiveDate {
    let first_month = date.month0() / 3 * 3 + 1;
    NaiveDate::from_ymd_opt(date.year(), first_month, 1).unwrap_or_else(|| first_day_of_month(date))
}

fn first_day_of_year(date: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(date.year(), 1, 1).unwrap_or_else(|| first_day_of_month(date))
}

fn all_time_start() -> DateTime<Utc> {
    NaiveDate::from_ymd_opt(2000, 1, 1).map_or(DateTime::UNIX_EPOCH, start_of_day)
}

/// The whole calendar period that ended the day before `this_period_start`,
/// given the function that finds the first day of such a period.
fn period_before(
    this_period_start: NaiveDate,
    first_day: fn(NaiveDate) -> NaiveDate,
) -> (DateTime<Utc>, DateTime<Utc>) {
    let last_day = this_period_start.pred_opt().unwrap_or(this_period_start);
    (start_of_day(first_day(last_day)), end_of_day(last_day))
}

/// The instants an analytics query covers, both ends included.
///
/// - `Last7Days` and `Last30Days` are trailing windows that end now.
/// - `Today`, `ThisMonth`, `ThisQuarter` and `ThisYear` run from the start of
///   the calendar period to now.
/// - `Yesterday`, `LastMonth`, `LastQuarter` and `LastYear` are the whole
///   calendar period before the current one.
/// - `Custom` is the range given; a missing start is thirty days ago and a
///   missing end is now.
///
/// Days are UTC days. With no period the query covers the last thirty days.
pub(crate) fn period_range(
    query: &AnalyticsQuery,
    now: DateTime<Utc>,
) -> (DateTime<Utc>, DateTime<Utc>) {
    let today = now.date_naive();
    let last_thirty_days = now - Duration::days(30);

    match query.period.unwrap_or(TimePeriod::Last30Days) {
        TimePeriod::Today => (start_of_day(today), now),
        TimePeriod::Yesterday => period_before(today, |day| day),
        TimePeriod::Last7Days => (now - Duration::days(7), now),
        TimePeriod::ThisMonth => (start_of_day(first_day_of_month(today)), now),
        TimePeriod::LastMonth => period_before(first_day_of_month(today), first_day_of_month),
        TimePeriod::ThisQuarter => (start_of_day(first_day_of_quarter(today)), now),
        TimePeriod::LastQuarter => period_before(first_day_of_quarter(today), first_day_of_quarter),
        TimePeriod::ThisYear => (start_of_day(first_day_of_year(today)), now),
        TimePeriod::LastYear => period_before(first_day_of_year(today), first_day_of_year),
        TimePeriod::AllTime => (all_time_start(), now),
        TimePeriod::Custom => query.date_range.as_ref().map_or((last_thirty_days, now), |range| {
            (range.start.unwrap_or(last_thirty_days), range.end.unwrap_or(now))
        }),
        // `Last30Days`, and any period added to the enum before it is given a
        // range here.
        _ => (last_thirty_days, now),
    }
}

/// The mean of `count` durations that add up to `total_seconds`, in hours.
/// `None` when there were no durations to average.
pub(crate) fn average_hours(total_seconds: i64, count: i64) -> Option<Decimal> {
    if count <= 0 {
        return None;
    }
    let seconds_in_all_hours = Decimal::from(count).checked_mul(Decimal::from(3600))?;
    Decimal::from(total_seconds).checked_div(seconds_in_all_hours)
}

/// `part` as a percentage of `whole`. `None` when `whole` is zero: a share of
/// nothing is not zero percent.
pub(crate) fn share_percent(part: i64, whole: i64) -> Option<Decimal> {
    if whole <= 0 {
        return None;
    }
    Decimal::from(part).checked_mul(Decimal::ONE_HUNDRED)?.checked_div(Decimal::from(whole))
}

/// The change from `previous` to `current`, as a percentage of `previous`.
///
/// Growth from nothing has no percentage, so it reports 100 when `current` is
/// anything at all and 0 when both are zero. `None` only when the result does
/// not fit a `Decimal`.
pub(crate) fn change_percent(current: Decimal, previous: Decimal) -> Option<Decimal> {
    if previous.is_zero() {
        return Some(if current.is_zero() { Decimal::ZERO } else { Decimal::ONE_HUNDRED });
    }
    current.checked_sub(previous)?.checked_mul(Decimal::ONE_HUNDRED)?.checked_div(previous)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use rust_decimal_macros::dec;
    use stateset_core::DateRange;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, mo, d, h, mi, s).unwrap()
    }

    fn range(period: TimePeriod, now: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
        period_range(&AnalyticsQuery::new().period(period), now)
    }

    /// The last instant of a day that a nanosecond clock can report.
    fn last_instant(y: i32, mo: u32, d: u32) -> DateTime<Utc> {
        at(y, mo, d, 0, 0, 0) + Duration::days(1) - Duration::nanoseconds(1)
    }

    #[test]
    fn trailing_periods_end_now() {
        let now = at(2026, 12, 21, 9, 30, 0);
        assert_eq!(range(TimePeriod::Last7Days, now), (at(2026, 12, 14, 9, 30, 0), now));
        assert_eq!(range(TimePeriod::Last30Days, now), (at(2026, 11, 21, 9, 30, 0), now));
        assert_eq!(period_range(&AnalyticsQuery::new(), now), (at(2026, 11, 21, 9, 30, 0), now));
    }

    #[test]
    fn periods_to_date_start_with_their_calendar_period() {
        let now = at(2026, 12, 21, 9, 30, 0);
        assert_eq!(range(TimePeriod::Today, now), (at(2026, 12, 21, 0, 0, 0), now));
        assert_eq!(range(TimePeriod::ThisMonth, now), (at(2026, 12, 1, 0, 0, 0), now));
        assert_eq!(range(TimePeriod::ThisQuarter, now), (at(2026, 10, 1, 0, 0, 0), now));
        assert_eq!(range(TimePeriod::ThisYear, now), (at(2026, 1, 1, 0, 0, 0), now));
    }

    #[test]
    fn this_quarter_starts_on_the_first_day_of_the_quarter() {
        for (now, start) in [
            (at(2026, 1, 1, 0, 0, 0), at(2026, 1, 1, 0, 0, 0)),
            (at(2026, 3, 31, 23, 59, 59), at(2026, 1, 1, 0, 0, 0)),
            (at(2026, 4, 1, 0, 0, 0), at(2026, 4, 1, 0, 0, 0)),
            (at(2026, 8, 15, 12, 0, 0), at(2026, 7, 1, 0, 0, 0)),
            (at(2026, 12, 31, 23, 59, 59), at(2026, 10, 1, 0, 0, 0)),
        ] {
            assert_eq!(range(TimePeriod::ThisQuarter, now), (start, now), "now = {now}");
        }
    }

    #[test]
    fn last_periods_are_the_whole_calendar_period_before_this_one() {
        let now = at(2026, 12, 21, 9, 30, 0);
        assert_eq!(
            range(TimePeriod::Yesterday, now),
            (at(2026, 12, 20, 0, 0, 0), last_instant(2026, 12, 20))
        );
        assert_eq!(
            range(TimePeriod::LastMonth, now),
            (at(2026, 11, 1, 0, 0, 0), last_instant(2026, 11, 30))
        );
        assert_eq!(
            range(TimePeriod::LastQuarter, now),
            (at(2026, 7, 1, 0, 0, 0), last_instant(2026, 9, 30))
        );
        assert_eq!(
            range(TimePeriod::LastYear, now),
            (at(2025, 1, 1, 0, 0, 0), last_instant(2025, 12, 31))
        );
    }

    #[test]
    fn last_periods_cross_the_turn_of_the_year() {
        let now = at(2027, 1, 1, 0, 0, 0);
        assert_eq!(
            range(TimePeriod::Yesterday, now),
            (at(2026, 12, 31, 0, 0, 0), last_instant(2026, 12, 31))
        );
        assert_eq!(
            range(TimePeriod::LastMonth, now),
            (at(2026, 12, 1, 0, 0, 0), last_instant(2026, 12, 31))
        );
        assert_eq!(
            range(TimePeriod::LastQuarter, now),
            (at(2026, 10, 1, 0, 0, 0), last_instant(2026, 12, 31))
        );
        assert_eq!(
            range(TimePeriod::LastYear, now),
            (at(2026, 1, 1, 0, 0, 0), last_instant(2026, 12, 31))
        );
    }

    #[test]
    fn last_month_ends_on_a_leap_day() {
        assert_eq!(
            range(TimePeriod::LastMonth, at(2028, 3, 10, 8, 0, 0)),
            (at(2028, 2, 1, 0, 0, 0), last_instant(2028, 2, 29))
        );
    }

    #[test]
    fn a_last_period_and_the_one_after_it_leave_no_instant_out() {
        // An order placed half a second before midnight on the last day of a
        // month belongs to that month. A period that ended a whole second
        // before midnight left it in no month at all.
        let now = at(2026, 12, 21, 9, 30, 0);
        let half_a_second_before_december =
            at(2026, 11, 30, 23, 59, 59) + Duration::milliseconds(500);
        let (_, november_end) = range(TimePeriod::LastMonth, now);
        let (december_start, _) = range(TimePeriod::ThisMonth, now);
        assert!(half_a_second_before_december <= november_end);
        assert!(half_a_second_before_december < december_start);
        assert_eq!(december_start - november_end, Duration::nanoseconds(1));
    }

    #[test]
    fn last_quarter_is_not_this_quarter() {
        let now = at(2026, 12, 21, 9, 30, 0);
        let (_, last_end) = range(TimePeriod::LastQuarter, now);
        let (this_start, _) = range(TimePeriod::ThisQuarter, now);
        assert!(last_end < this_start);
    }

    #[test]
    fn last_year_is_not_this_year() {
        let now = at(2026, 12, 21, 9, 30, 0);
        let (_, last_end) = range(TimePeriod::LastYear, now);
        let (this_start, _) = range(TimePeriod::ThisYear, now);
        assert!(last_end < this_start);
    }

    #[test]
    fn all_time_starts_before_any_recorded_order() {
        let now = at(2026, 12, 21, 9, 30, 0);
        assert_eq!(range(TimePeriod::AllTime, now), (at(2000, 1, 1, 0, 0, 0), now));
    }

    #[test]
    fn a_custom_period_is_the_range_given() {
        let now = at(2026, 12, 21, 9, 30, 0);
        let start = at(2026, 2, 3, 4, 5, 6);
        let end = at(2026, 2, 7, 8, 9, 10);
        assert_eq!(period_range(&AnalyticsQuery::new().date_range(start, end), now), (start, end));
    }

    #[test]
    fn a_custom_period_with_an_open_end_falls_back_to_the_last_thirty_days() {
        let now = at(2026, 12, 21, 9, 30, 0);
        let start = at(2026, 2, 3, 4, 5, 6);
        let open_end = AnalyticsQuery {
            period: Some(TimePeriod::Custom),
            date_range: Some(DateRange { start: Some(start), end: None }),
            ..Default::default()
        };
        assert_eq!(period_range(&open_end, now), (start, now));
        let no_range = AnalyticsQuery { period: Some(TimePeriod::Custom), ..Default::default() };
        assert_eq!(period_range(&no_range, now), (at(2026, 11, 21, 9, 30, 0), now));
    }

    #[test]
    fn average_hours_is_exact() {
        // 12 h + 36 h + 48 h over three shipments.
        assert_eq!(average_hours(96 * 3600, 3), Some(dec!(32)));
        // 90 minutes.
        assert_eq!(average_hours(5400, 1), Some(dec!(1.5)));
        assert_eq!(average_hours(0, 4), Some(dec!(0)));
    }

    #[test]
    fn average_hours_of_nothing_is_absent() {
        assert_eq!(average_hours(0, 0), None);
        assert_eq!(average_hours(3600, 0), None);
        assert_eq!(average_hours(3600, -1), None);
    }

    #[test]
    fn share_percent_is_exact() {
        assert_eq!(share_percent(1, 2), Some(dec!(50)));
        assert_eq!(share_percent(3, 3), Some(dec!(100)));
        assert_eq!(share_percent(0, 7), Some(dec!(0)));
        assert_eq!(share_percent(1, 8), Some(dec!(12.5)));
    }

    #[test]
    fn share_percent_of_nothing_is_absent() {
        assert_eq!(share_percent(0, 0), None);
        assert_eq!(share_percent(1, 0), None);
        assert_eq!(share_percent(1, -2), None);
    }

    #[test]
    fn change_percent_is_exact() {
        assert_eq!(change_percent(dec!(150), dec!(100)), Some(dec!(50)));
        assert_eq!(change_percent(dec!(75), dec!(100)), Some(dec!(-25)));
        assert_eq!(change_percent(dec!(100), dec!(100)), Some(dec!(0)));
        // Four orders after three: one third more, not the nearest double.
        assert_eq!(
            change_percent(dec!(4), dec!(3)).map(|p| p.round_dp(20)),
            Some(dec!(33.33333333333333333333))
        );
    }

    #[test]
    fn change_percent_from_nothing() {
        assert_eq!(change_percent(dec!(12.50), dec!(0)), Some(dec!(100)));
        assert_eq!(change_percent(dec!(0), dec!(0)), Some(dec!(0)));
    }

    #[test]
    fn change_percent_too_large_to_hold_is_absent() {
        assert_eq!(change_percent(Decimal::MAX, dec!(1)), None);
        assert_eq!(change_percent(Decimal::MAX, Decimal::MIN), None);
    }
}
