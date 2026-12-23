# `chrono` → `jiff` Migration Guide (Clearing `RUSTSEC-2026-0543`)

StateSet iCommerce v2.7 ships `stateset_primitives::Timestamp` and
`stateset_primitives::CalendarDate` backed by **`jiff` 0.2** as the non-breaking
foundation for removing `chrono` (`RUSTSEC-2026-0543`, unmaintained) in v3.0.

## Why a Two-Phase Cutover?

- `chrono::DateTime<Utc>` and `chrono::NaiveDate` appear in 940+ public Rust
  struct fields and method signatures across 26 workspace crates and bindings.
- `sqlx-postgres` 0.8 does not ship a built-in `jiff` feature.
- Removing `chrono` from v2.x would be a breaking semver change for every Rust
  consumer.

## What Is Already Built & Verified in v2.x

1. **`stateset_primitives::Timestamp`** (`crates/stateset-primitives/src/timestamp.rs`):
   - `no_std + alloc` compatible core with `std` and `wasm-js` (`jiff/js`) clocks (`Timestamp::now()`).
   - RFC 3339 `serde` representation identical to `DateTime<Utc>`.
   - `parse_datetime_utc()` covering RFC 3339, PostgreSQL text timestamps, and SQLite naive UTC text timestamps, plus `checked_add_{seconds,hours,days}`, `checked_sub_{seconds,hours,days}`, `signed_duration_seconds()`, and `date_utc()`.
   - `trunc_microseconds()` for deterministic SQLite (`TEXT`) ↔ PostgreSQL
     (`TIMESTAMPTZ`) storage parity.
   - Zero-dependency PostgreSQL binary (`i64` microseconds since
     `2000-01-01T00:00:00Z`) and text `sqlx::Type` / `Encode` / `Decode`
     implementations (eliminating the `sqlx-postgres` blocker without adding
     `jiff-sqlx` or `time`).
   - Direct `rusqlite` `ToSql` / `FromSql` implementations.
2. **`stateset_primitives::CalendarDate`**:
   - Proleptic Gregorian `YYYY-MM-DD` date backed by `jiff::civil::Date`.
   - `today_utc()`, `checked_add_days()`, `checked_sub_days()`, `days_since()`, and `and_hms_utc()`.
   - Zero-dependency PostgreSQL `DATE` (`i32` days since `2000-01-01`) and
     SQLite `TEXT` codecs.
3. **v2.x Interop & Zero-Chrono Crates**:
   - `stateset_core::time` provides lossless conversion helpers (`timestamp_from_chrono`, `timestamp_to_chrono`, `calendar_date_from_chrono`, `calendar_date_to_chrono`) and re-exports `Timestamp`, `CalendarDate`, and `TimestampError` from `stateset_core` while keeping `stateset-primitives` completely `chrono`-free.
   - `bindings/wasm`, `bindings/dotnet`, and `crates/stateset-test-utils` have dropped direct `chrono` dependencies (`bindings/wasm` runs directly on `stateset_primitives::Timestamp` with `wasm-js`).

## v3.0 Cutover Checklist

1. Replace `chrono::DateTime<Utc>` fields in `stateset-core` with
   `stateset_primitives::Timestamp` and `NaiveDate` with `CalendarDate`.
2. Switch `crates/stateset-http/Cargo.toml`'s `utoipa` feature from `chrono` to
   `jiff_0_2`.
3. Drop `"chrono"` from `sqlx-postgres` features in workspace `Cargo.toml` and
   remove `chrono` from all 26 crate manifests.
4. Remove the `RUSTSEC-2026-0543` ignore from `deny.toml` and
   `scripts/ci/check_rust_audits.sh` so `cargo audit` runs with zero compiled
   advisory exceptions.
