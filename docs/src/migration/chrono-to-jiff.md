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

## What Is Already Built & Verified in v2.7

1. **`stateset_primitives::Timestamp`** (`crates/stateset-primitives/src/timestamp.rs`):
   - `no_std + alloc` compatible core with `std` clock (`Timestamp::now()`).
   - RFC 3339 `serde` representation identical to `DateTime<Utc>`.
   - `trunc_microseconds()` for deterministic SQLite (`TEXT`) ↔ PostgreSQL
     (`TIMESTAMPTZ`) storage parity.
   - Zero-dependency PostgreSQL binary (`i64` microseconds since
     `2000-01-01T00:00:00Z`) and text `sqlx::Type` / `Encode` / `Decode`
     implementations (eliminating the `sqlx-postgres` blocker without adding
     `jiff-sqlx` or `time`).
   - Direct `rusqlite` `ToSql` / `FromSql` implementations.
2. **`stateset_primitives::CalendarDate`**:
   - Proleptic Gregorian `YYYY-MM-DD` date backed by `jiff::civil::Date`.
   - Zero-dependency PostgreSQL `DATE` (`i32` days since `2000-01-01`) and
     SQLite `TEXT` codecs.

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
