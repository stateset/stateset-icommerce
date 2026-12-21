//! Warranty rules shared by both backends.

use chrono::{DateTime, Datelike, TimeDelta, Utc};

/// The window a `WarrantyFilter::expiring_within_days` filter selects:
/// coverage that ends after now and no later than `days` from now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExpiryWindow {
    /// A negative number of days. The window closed before now, so no
    /// warranty expires within it.
    Empty,
    /// Coverage that ends after now and at or before this instant.
    Until(DateTime<Utc>),
    /// The window ends after year 9999, later than any end date a warranty
    /// holds: every warranty that is still to expire.
    Unbounded,
}

/// Work out the window for `days` from `now`.
///
/// `days` is caller input with the whole `i32` range. Adding it to the clock
/// unchecked overflows `chrono` near 95 million days, PostgreSQL refuses a
/// timestamp past 294276 AD, and SQLite compares end dates as RFC 3339 text,
/// which orders instants only through year 9999. One rule for both backends
/// keeps them returning the same rows: past year 9999 the window has no end.
pub(crate) fn expiry_window(now: DateTime<Utc>, days: i32) -> ExpiryWindow {
    if days < 0 {
        return ExpiryWindow::Empty;
    }
    TimeDelta::try_days(i64::from(days))
        .and_then(|window| now.checked_add_signed(window))
        .filter(|until| until.year() <= 9999)
        .map_or(ExpiryWindow::Unbounded, ExpiryWindow::Until)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 21, 9, 0, 0).unwrap()
    }

    #[test]
    fn a_window_of_days_ends_that_many_days_from_now() {
        assert_eq!(
            expiry_window(now(), 30),
            ExpiryWindow::Until(Utc.with_ymd_and_hms(2027, 1, 20, 9, 0, 0).unwrap())
        );
        assert_eq!(expiry_window(now(), 0), ExpiryWindow::Until(now()));
    }

    #[test]
    fn a_negative_window_is_empty() {
        assert_eq!(expiry_window(now(), -1), ExpiryWindow::Empty);
        assert_eq!(expiry_window(now(), i32::MIN), ExpiryWindow::Empty);
    }

    #[test]
    fn a_window_past_year_9999_has_no_end() {
        // The last day that still ends inside year 9999, and the day after.
        let last = (Utc.with_ymd_and_hms(9999, 12, 31, 9, 0, 0).unwrap() - now()).num_days();
        let last = i32::try_from(last).unwrap();
        assert!(matches!(expiry_window(now(), last), ExpiryWindow::Until(_)));
        assert_eq!(expiry_window(now(), last + 1), ExpiryWindow::Unbounded);
        // Past what `chrono` can add to the clock at all.
        assert_eq!(expiry_window(now(), 100_000_000), ExpiryWindow::Unbounded);
        assert_eq!(expiry_window(now(), i32::MAX), ExpiryWindow::Unbounded);
    }
}
