//! `jiff`-backed timestamp and calendar date primitives with zero-dependency
//! PostgreSQL (`sqlx-postgres`) and SQLite (`rusqlite`) wire codecs.
//!
//! These types provide the non-breaking v2.x foundation for migrating the
//! workspace off `chrono` (`RUSTSEC-2026-0543`) onto `jiff` 0.2 without
//! requiring third-party `jiff-sqlx` adapters.

use alloc::format;
use alloc::string::{String, ToString};
use core::fmt;
use core::str::FromStr;

use jiff::SignedDuration;
use jiff::civil::Date as JiffDate;
use serde::{Deserialize, Serialize};

/// Seconds between Unix epoch (`1970-01-01T00:00:00Z`) and PostgreSQL epoch
/// (`2000-01-01T00:00:00Z`).
const UNIX_TO_PG_EPOCH_SECS: i64 = 946_684_800;
/// Seconds per hour.
const SECS_PER_HOUR: i64 = 3_600;
/// Seconds per day.
const SECS_PER_DAY: i64 = 86_400;
/// Microseconds per second.
const MICROS_PER_SEC: i64 = 1_000_000;
/// Nanoseconds per microsecond.
const NANOS_PER_MICRO: i32 = 1_000;

/// Error returned when parsing or converting a [`Timestamp`] or [`CalendarDate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimestampError {
    message: String,
}

impl TimestampError {
    /// Construct a timestamp error with a diagnostic message.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into() }
    }
}

impl fmt::Display for TimestampError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

#[cfg(feature = "std")]
impl std::error::Error for TimestampError {}

/// UTC instant backed by [`jiff::Timestamp`].
///
/// Serializes as RFC 3339 via `serde` and encodes directly to PostgreSQL
/// `TIMESTAMPTZ` (microseconds since `2000-01-01T00:00:00Z`) and SQLite
/// RFC 3339 `TEXT` columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Timestamp(jiff::Timestamp);

impl Timestamp {
    /// Current system UTC timestamp.
    #[cfg(feature = "std")]
    #[must_use]
    pub fn now() -> Self {
        Self(jiff::Timestamp::now())
    }

    /// Construct from Unix epoch seconds and subsecond nanoseconds (`0..=999_999_999`).
    pub fn from_second(second: i64, subsec_nanosecond: i32) -> Result<Self, TimestampError> {
        jiff::Timestamp::new(second, subsec_nanosecond)
            .map(Self)
            .map_err(|e| TimestampError::new(e.to_string()))
    }

    /// Construct from PostgreSQL `TIMESTAMPTZ` microseconds since `2000-01-01T00:00:00Z`.
    pub fn from_pg_microseconds(pg_micros: i64) -> Result<Self, TimestampError> {
        let secs_since_pg = pg_micros.div_euclid(MICROS_PER_SEC);
        let rem_micros = pg_micros.rem_euclid(MICROS_PER_SEC) as i32;
        let unix_secs = secs_since_pg
            .checked_add(UNIX_TO_PG_EPOCH_SECS)
            .ok_or_else(|| TimestampError::new("PostgreSQL timestamp out of range"))?;
        Self::from_second(unix_secs, rem_micros * NANOS_PER_MICRO)
    }

    /// Convert to PostgreSQL `TIMESTAMPTZ` microseconds since `2000-01-01T00:00:00Z`,
    /// truncating sub-microsecond nanoseconds toward `-inf` to match Postgres storage.
    pub fn to_pg_microseconds(self) -> Result<i64, TimestampError> {
        let secs_since_pg = self
            .0
            .as_second()
            .checked_sub(UNIX_TO_PG_EPOCH_SECS)
            .ok_or_else(|| TimestampError::new("timestamp before PostgreSQL range"))?;
        let micros = i64::from(self.0.subsec_nanosecond().div_euclid(NANOS_PER_MICRO));
        secs_since_pg
            .checked_mul(MICROS_PER_SEC)
            .and_then(|s| s.checked_add(micros))
            .ok_or_else(|| TimestampError::new("PostgreSQL microsecond overflow"))
    }

    /// Truncate sub-microsecond precision so values round-trip identically
    /// across SQLite (`TEXT`) and PostgreSQL (`TIMESTAMPTZ`).
    #[must_use]
    pub fn trunc_microseconds(self) -> Self {
        let nanos = (self.0.subsec_nanosecond() / NANOS_PER_MICRO) * NANOS_PER_MICRO;
        jiff::Timestamp::new(self.0.as_second(), nanos).map_or(self, Self)
    }

    /// Parse an RFC 3339 or PostgreSQL text timestamp (`YYYY-MM-DD HH:MM:SS[.fff]+00`).
    pub fn parse_rfc3339(input: &str) -> Result<Self, TimestampError> {
        let trimmed = input.trim();
        if let Ok(ts) = jiff::Timestamp::from_str(trimmed) {
            return Ok(Self(ts));
        }
        // Normalize PostgreSQL text timestamps (space separator or two-digit tz offset).
        let mut normalized = trimmed.replace(' ', "T");
        if normalized.ends_with("+00") || normalized.ends_with("-00") {
            normalized.push_str(":00");
        }
        jiff::Timestamp::from_str(&normalized)
            .map(Self)
            .map_err(|e| TimestampError::new(format!("invalid timestamp '{input}': {e}")))
    }

    /// Parse an RFC 3339, PostgreSQL text timestamp, or naive SQLite UTC
    /// datetime (`YYYY-MM-DD HH:MM:SS[.fff]`, assumed UTC when no timezone
    /// suffix is present).
    pub fn parse_datetime_utc(input: &str) -> Result<Self, TimestampError> {
        if let Ok(ts) = Self::parse_rfc3339(input) {
            return Ok(ts);
        }
        let trimmed = input.trim();
        let naive = jiff::civil::DateTime::from_str(&trimmed.replace(' ', "T"))
            .map_err(|e| TimestampError::new(format!("invalid UTC datetime '{input}': {e}")))?;
        jiff::tz::Offset::UTC
            .to_timestamp(naive)
            .map(Self)
            .map_err(|e| TimestampError::new(format!("UTC timestamp out of range '{input}': {e}")))
    }

    /// Format as RFC 3339 (`YYYY-MM-DDTHH:MM:SS[.fffffffff]Z`).
    #[must_use]
    pub fn to_rfc3339(self) -> String {
        self.0.to_string()
    }

    /// Whole seconds since Unix epoch (`1970-01-01T00:00:00Z`).
    #[must_use]
    pub fn as_second(self) -> i64 {
        self.0.as_second()
    }

    /// Fractional nanoseconds (`0..=999_999_999`).
    #[must_use]
    pub fn subsec_nanosecond(self) -> i32 {
        self.0.subsec_nanosecond()
    }

    /// Return the underlying [`jiff::Timestamp`].
    #[must_use]
    pub const fn into_inner(self) -> jiff::Timestamp {
        self.0
    }

    /// Checked addition of whole seconds.
    pub fn checked_add_seconds(self, seconds: i64) -> Result<Self, TimestampError> {
        self.0
            .checked_add(SignedDuration::from_secs(seconds))
            .map(Self)
            .map_err(|e| TimestampError::new(e.to_string()))
    }

    /// Checked subtraction of whole seconds.
    pub fn checked_sub_seconds(self, seconds: i64) -> Result<Self, TimestampError> {
        self.0
            .checked_sub(SignedDuration::from_secs(seconds))
            .map(Self)
            .map_err(|e| TimestampError::new(e.to_string()))
    }

    /// Checked addition of whole hours.
    pub fn checked_add_hours(self, hours: i64) -> Result<Self, TimestampError> {
        let secs = hours
            .checked_mul(SECS_PER_HOUR)
            .ok_or_else(|| TimestampError::new("hour arithmetic overflow"))?;
        self.checked_add_seconds(secs)
    }

    /// Checked subtraction of whole hours.
    pub fn checked_sub_hours(self, hours: i64) -> Result<Self, TimestampError> {
        let secs = hours
            .checked_mul(SECS_PER_HOUR)
            .ok_or_else(|| TimestampError::new("hour arithmetic overflow"))?;
        self.checked_sub_seconds(secs)
    }

    /// Checked addition of whole 24-hour UTC days.
    pub fn checked_add_days(self, days: i64) -> Result<Self, TimestampError> {
        let secs = days
            .checked_mul(SECS_PER_DAY)
            .ok_or_else(|| TimestampError::new("day arithmetic overflow"))?;
        self.checked_add_seconds(secs)
    }

    /// Checked subtraction of whole 24-hour UTC days.
    pub fn checked_sub_days(self, days: i64) -> Result<Self, TimestampError> {
        let secs = days
            .checked_mul(SECS_PER_DAY)
            .ok_or_else(|| TimestampError::new("day arithmetic overflow"))?;
        self.checked_sub_seconds(secs)
    }

    /// Signed whole seconds elapsed from `earlier` to `self` (`self - earlier`).
    #[must_use]
    pub fn signed_duration_seconds(self, earlier: Self) -> i64 {
        self.0.duration_since(earlier.0).as_secs()
    }

    /// Extract the UTC [`CalendarDate`] for this instant.
    #[must_use]
    pub fn date_utc(self) -> CalendarDate {
        CalendarDate(jiff::tz::Offset::UTC.to_datetime(self.0).date())
    }
}

impl From<jiff::Timestamp> for Timestamp {
    fn from(value: jiff::Timestamp) -> Self {
        Self(value)
    }
}

impl From<Timestamp> for jiff::Timestamp {
    fn from(value: Timestamp) -> Self {
        value.0
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl FromStr for Timestamp {
    type Err = TimestampError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_rfc3339(s)
    }
}

/// Proleptic Gregorian calendar date (`YYYY-MM-DD`) backed by [`jiff::civil::Date`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CalendarDate(JiffDate);

impl CalendarDate {
    /// PostgreSQL `DATE` epoch (`2000-01-01`).
    const PG_EPOCH: JiffDate = JiffDate::constant(2000, 1, 1);

    /// Construct from year, month (`1..=12`), and day (`1..=31`).
    pub fn from_ymd(year: i16, month: i8, day: i8) -> Result<Self, TimestampError> {
        JiffDate::new(year, month, day).map(Self).map_err(|e| TimestampError::new(e.to_string()))
    }

    /// Current UTC calendar date.
    #[cfg(feature = "std")]
    #[must_use]
    pub fn today_utc() -> Self {
        Timestamp::now().date_utc()
    }

    /// Checked addition of whole calendar days.
    pub fn checked_add_days(self, days: i64) -> Result<Self, TimestampError> {
        self.0
            .checked_add(jiff::Span::new().days(days))
            .map(Self)
            .map_err(|e| TimestampError::new(e.to_string()))
    }

    /// Checked subtraction of whole calendar days.
    pub fn checked_sub_days(self, days: i64) -> Result<Self, TimestampError> {
        self.0
            .checked_sub(jiff::Span::new().days(days))
            .map(Self)
            .map_err(|e| TimestampError::new(e.to_string()))
    }

    /// Signed calendar days elapsed from `earlier` to `self` (`self - earlier`).
    pub fn days_since(self, earlier: Self) -> Result<i32, TimestampError> {
        let span = earlier.0.until(self.0).map_err(|e| TimestampError::new(e.to_string()))?;
        Ok(span.get_days())
    }

    /// Combine this calendar date with a UTC time-of-day (`00:00:00`..=`23:59:59`).
    pub fn and_hms_utc(
        self,
        hour: i8,
        minute: i8,
        second: i8,
    ) -> Result<Timestamp, TimestampError> {
        let dt = self.0.at(hour, minute, second, 0);
        jiff::tz::Offset::UTC
            .to_timestamp(dt)
            .map(Timestamp)
            .map_err(|e| TimestampError::new(e.to_string()))
    }

    /// Construct from PostgreSQL `DATE` days since `2000-01-01`.
    pub fn from_pg_days(days: i32) -> Result<Self, TimestampError> {
        Self::PG_EPOCH
            .checked_add(jiff::Span::new().days(i64::from(days)))
            .map(Self)
            .map_err(|e| TimestampError::new(e.to_string()))
    }

    /// Convert to PostgreSQL `DATE` days since `2000-01-01`.
    pub fn to_pg_days(self) -> Result<i32, TimestampError> {
        let span = Self::PG_EPOCH.until(self.0).map_err(|e| TimestampError::new(e.to_string()))?;
        Ok(span.get_days())
    }

    /// Year component.
    #[must_use]
    pub fn year(self) -> i16 {
        self.0.year()
    }

    /// Month component (`1..=12`).
    #[must_use]
    pub fn month(self) -> i8 {
        self.0.month()
    }

    /// Day-of-month component (`1..=31`).
    #[must_use]
    pub fn day(self) -> i8 {
        self.0.day()
    }

    /// Return the underlying [`jiff::civil::Date`].
    #[must_use]
    pub const fn into_inner(self) -> JiffDate {
        self.0
    }
}

impl From<JiffDate> for CalendarDate {
    fn from(value: JiffDate) -> Self {
        Self(value)
    }
}

impl From<CalendarDate> for JiffDate {
    fn from(value: CalendarDate) -> Self {
        value.0
    }
}

impl fmt::Display for CalendarDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl FromStr for CalendarDate {
    type Err = TimestampError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        JiffDate::from_str(s.trim())
            .map(Self)
            .map_err(|e| TimestampError::new(format!("invalid calendar date '{s}': {e}")))
    }
}

// ---------------------------------------------------------------------------
// SQLite (rusqlite) codecs
// ---------------------------------------------------------------------------

#[cfg(feature = "rusqlite")]
impl rusqlite::types::ToSql for Timestamp {
    fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
        Ok(rusqlite::types::ToSqlOutput::Owned(rusqlite::types::Value::Text(self.to_rfc3339())))
    }
}

#[cfg(feature = "rusqlite")]
impl rusqlite::types::FromSql for Timestamp {
    fn column_result(value: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::parse_rfc3339(text).map_err(|e| rusqlite::types::FromSqlError::Other(Box::new(e)))
    }
}

#[cfg(feature = "rusqlite")]
impl rusqlite::types::ToSql for CalendarDate {
    fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
        Ok(rusqlite::types::ToSqlOutput::Owned(rusqlite::types::Value::Text(self.to_string())))
    }
}

#[cfg(feature = "rusqlite")]
impl rusqlite::types::FromSql for CalendarDate {
    fn column_result(value: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
        let text = value.as_str()?;
        Self::from_str(text).map_err(|e| rusqlite::types::FromSqlError::Other(Box::new(e)))
    }
}

// ---------------------------------------------------------------------------
// PostgreSQL (sqlx-postgres) zero-dependency wire codecs
// ---------------------------------------------------------------------------

#[cfg(feature = "sqlx-postgres")]
impl sqlx::Type<sqlx::Postgres> for Timestamp {
    fn type_info() -> sqlx::postgres::PgTypeInfo {
        sqlx::postgres::PgTypeInfo::with_name("TIMESTAMPTZ")
    }

    fn compatible(ty: &sqlx::postgres::PgTypeInfo) -> bool {
        *ty == Self::type_info() || *ty == sqlx::postgres::PgTypeInfo::with_name("TIMESTAMP")
    }
}

#[cfg(feature = "sqlx-postgres")]
impl<'q> sqlx::Encode<'q, sqlx::Postgres> for Timestamp {
    fn encode_by_ref(
        &self,
        buf: &mut sqlx::postgres::PgArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        let pg_micros = self.to_pg_microseconds()?;
        buf.extend(&pg_micros.to_be_bytes());
        Ok(sqlx::encode::IsNull::No)
    }

    fn size_hint(&self) -> usize {
        8
    }
}

#[cfg(feature = "sqlx-postgres")]
impl<'r> sqlx::Decode<'r, sqlx::Postgres> for Timestamp {
    fn decode(value: sqlx::postgres::PgValueRef<'r>) -> Result<Self, sqlx::error::BoxDynError> {
        match value.format() {
            sqlx::postgres::PgValueFormat::Binary => {
                let bytes = value.as_bytes()?;
                let raw: [u8; 8] = bytes.try_into().map_err(|_| {
                    TimestampError::new(format!(
                        "expected 8-byte TIMESTAMPTZ binary value, got {} bytes",
                        bytes.len()
                    ))
                })?;
                Ok(Self::from_pg_microseconds(i64::from_be_bytes(raw))?)
            }
            sqlx::postgres::PgValueFormat::Text => Ok(Self::parse_rfc3339(value.as_str()?)?),
        }
    }
}

#[cfg(feature = "sqlx-postgres")]
impl sqlx::Type<sqlx::Postgres> for CalendarDate {
    fn type_info() -> sqlx::postgres::PgTypeInfo {
        sqlx::postgres::PgTypeInfo::with_name("DATE")
    }
}

#[cfg(feature = "sqlx-postgres")]
impl<'q> sqlx::Encode<'q, sqlx::Postgres> for CalendarDate {
    fn encode_by_ref(
        &self,
        buf: &mut sqlx::postgres::PgArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        let days = self.to_pg_days()?;
        buf.extend(&days.to_be_bytes());
        Ok(sqlx::encode::IsNull::No)
    }

    fn size_hint(&self) -> usize {
        4
    }
}

#[cfg(feature = "sqlx-postgres")]
impl<'r> sqlx::Decode<'r, sqlx::Postgres> for CalendarDate {
    fn decode(value: sqlx::postgres::PgValueRef<'r>) -> Result<Self, sqlx::error::BoxDynError> {
        match value.format() {
            sqlx::postgres::PgValueFormat::Binary => {
                let bytes = value.as_bytes()?;
                let raw: [u8; 4] = bytes.try_into().map_err(|_| {
                    TimestampError::new(format!(
                        "expected 4-byte DATE binary value, got {} bytes",
                        bytes.len()
                    ))
                })?;
                Ok(Self::from_pg_days(i32::from_be_bytes(raw))?)
            }
            sqlx::postgres::PgValueFormat::Text => Ok(Self::from_str(value.as_str()?)?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pg_epoch_timestamp_round_trip_covers_pre_and_post_2000() {
        let pg_epoch = Timestamp::parse_rfc3339("2000-01-01T00:00:00Z").unwrap();
        assert_eq!(pg_epoch.to_pg_microseconds().unwrap(), 0);
        assert_eq!(Timestamp::from_pg_microseconds(0).unwrap(), pg_epoch);

        let unix_epoch = Timestamp::parse_rfc3339("1970-01-01T00:00:00Z").unwrap();
        let unix_micros = unix_epoch.to_pg_microseconds().unwrap();
        assert_eq!(unix_micros, -946_684_800 * 1_000_000);
        assert_eq!(Timestamp::from_pg_microseconds(unix_micros).unwrap(), unix_epoch);

        let modern = Timestamp::parse_rfc3339("2026-12-21T20:30:45.123456Z").unwrap();
        let micros = modern.to_pg_microseconds().unwrap();
        assert_eq!(Timestamp::from_pg_microseconds(micros).unwrap(), modern);
    }

    #[test]
    fn pg_text_timestamp_and_trunc_microseconds() {
        let parsed = Timestamp::parse_rfc3339("2026-02-28 14:05:09.987654+00").unwrap();
        assert_eq!(parsed.to_rfc3339(), "2026-02-28T14:05:09.987654Z");

        let submicro = Timestamp::from_second(1_700_000_000, 123_456_789).unwrap();
        assert_eq!(submicro.trunc_microseconds().subsec_nanosecond(), 123_456_000);
    }

    #[test]
    fn calendar_date_pg_days_round_trip_handles_leap_and_pre_2000() {
        let epoch = CalendarDate::from_ymd(2000, 1, 1).unwrap();
        assert_eq!(epoch.to_pg_days().unwrap(), 0);
        assert_eq!(CalendarDate::from_pg_days(0).unwrap(), epoch);

        let leap = CalendarDate::from_ymd(2024, 2, 29).unwrap();
        let days = leap.to_pg_days().unwrap();
        assert_eq!(CalendarDate::from_pg_days(days).unwrap(), leap);

        let pre2000 = CalendarDate::from_ymd(1999, 12, 31).unwrap();
        assert_eq!(pre2000.to_pg_days().unwrap(), -1);
        assert_eq!(CalendarDate::from_pg_days(-1).unwrap(), pre2000);
        assert!(CalendarDate::from_ymd(2025, 2, 29).is_err());
    }

    #[test]
    fn serde_json_round_trip_preserves_rfc3339_and_iso_date() {
        let ts = Timestamp::parse_rfc3339("2026-12-21T12:00:00Z").unwrap();
        let json = serde_json::to_string(&ts).unwrap();
        assert_eq!(json, "\"2026-12-21T12:00:00Z\"");
        assert_eq!(serde_json::from_str::<Timestamp>(&json).unwrap(), ts);

        let d = CalendarDate::from_ymd(2026, 12, 21).unwrap();
        let djson = serde_json::to_string(&d).unwrap();
        assert_eq!(djson, "\"2026-12-21\"");
        assert_eq!(serde_json::from_str::<CalendarDate>(&djson).unwrap(), d);
    }

    #[test]
    fn sqlite_naive_datetime_and_calendar_arithmetic_work_cleanly() {
        let ts = Timestamp::parse_datetime_utc("2026-03-01 09:15:30").unwrap();
        assert_eq!(ts.to_rfc3339(), "2026-03-01T09:15:30Z");
        assert_eq!(ts.date_utc(), CalendarDate::from_ymd(2026, 3, 1).unwrap());

        let plus_14d = ts.checked_add_days(14).unwrap();
        assert_eq!(plus_14d.signed_duration_seconds(ts), 14 * 86_400);
        assert_eq!(
            plus_14d.checked_sub_hours(24).unwrap().date_utc(),
            CalendarDate::from_ymd(2026, 3, 14).unwrap()
        );
        assert!(ts.checked_add_days(i64::MAX).is_err());

        let d0 = CalendarDate::from_ymd(2024, 2, 28).unwrap();
        let d1 = d0.checked_add_days(1).unwrap();
        assert_eq!(d1, CalendarDate::from_ymd(2024, 2, 29).unwrap());
        assert_eq!(d1.days_since(d0).unwrap(), 1);
        assert_eq!(d1.checked_sub_days(1).unwrap(), d0);
        let midnight = d1.and_hms_utc(0, 0, 0).unwrap();
        assert_eq!(midnight.to_rfc3339(), "2024-02-29T00:00:00Z");
    }
}
