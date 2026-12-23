//! Non-breaking v2.x interoperability helpers between `chrono` and
//! `stateset_primitives::{Timestamp, CalendarDate}` (`jiff` 0.2).
//!
//! `stateset-primitives` itself carries zero dependency on `chrono`. Callers
//! migrating incrementally ahead of v3.0 can adopt [`Timestamp`] and
//! [`CalendarDate`] immediately and convert cleanly at v2.x model boundaries.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use stateset_primitives::{CalendarDate, Timestamp, TimestampError};

/// Convert a `chrono::DateTime<Utc>` into a `jiff`-backed [`Timestamp`].
pub fn timestamp_from_chrono(dt: DateTime<Utc>) -> Result<Timestamp, TimestampError> {
    let nanos = i32::try_from(dt.timestamp_subsec_nanos())
        .map_err(|_| TimestampError::new("chrono nanosecond out of range"))?;
    Timestamp::from_second(dt.timestamp(), nanos)
}

/// Convert a `jiff`-backed [`Timestamp`] into a `chrono::DateTime<Utc>`.
pub fn timestamp_to_chrono(ts: Timestamp) -> Result<DateTime<Utc>, TimestampError> {
    let nanos = u32::try_from(ts.subsec_nanosecond())
        .map_err(|_| TimestampError::new("negative timestamp nanoseconds"))?;
    DateTime::<Utc>::from_timestamp(ts.as_second(), nanos)
        .ok_or_else(|| TimestampError::new("timestamp out of chrono range"))
}

/// Convert a `chrono::NaiveDate` into a `jiff`-backed [`CalendarDate`].
pub fn calendar_date_from_chrono(date: NaiveDate) -> Result<CalendarDate, TimestampError> {
    let year = i16::try_from(date.year())
        .map_err(|_| TimestampError::new("calendar year out of jiff range"))?;
    let month = i8::try_from(date.month())
        .map_err(|_| TimestampError::new("calendar month out of range"))?;
    let day =
        i8::try_from(date.day()).map_err(|_| TimestampError::new("calendar day out of range"))?;
    CalendarDate::from_ymd(year, month, day)
}

/// Convert a `jiff`-backed [`CalendarDate`] into a `chrono::NaiveDate`.
pub fn calendar_date_to_chrono(date: CalendarDate) -> Result<NaiveDate, TimestampError> {
    let month = u32::try_from(date.month())
        .map_err(|_| TimestampError::new("calendar month out of range"))?;
    let day =
        u32::try_from(date.day()).map_err(|_| TimestampError::new("calendar day out of range"))?;
    NaiveDate::from_ymd_opt(i32::from(date.year()), month, day)
        .ok_or_else(|| TimestampError::new("calendar date out of chrono range"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrono_timestamp_round_trip_preserves_subsecond_precision() {
        let dt = DateTime::parse_from_rfc3339("2026-12-22T18:45:12.987654321Z")
            .unwrap()
            .with_timezone(&Utc);
        let ts = timestamp_from_chrono(dt).unwrap();
        assert_eq!(ts.to_rfc3339(), "2026-12-22T18:45:12.987654321Z");
        assert_eq!(timestamp_to_chrono(ts).unwrap(), dt);
    }

    #[test]
    fn chrono_calendar_date_round_trip_handles_leap_day() {
        let naive = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        let cal = calendar_date_from_chrono(naive).unwrap();
        assert_eq!(cal.to_string(), "2024-02-29");
        assert_eq!(calendar_date_to_chrono(cal).unwrap(), naive);
    }
}
