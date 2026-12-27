# Store-File Format Specification (`v1`)

A StateSet iCommerce store is a **single standard SQLite 3 database file**
(`*.db`) with an additive, checksum-verified migration ledger, exact base-10
money encoding, and a tamper-evident Trust Kernel audit chain.

Developers can inspect, back up, replicate, ship, and archive a store using
standard SQLite tooling without any StateSet daemon running.

## 1. File Container & SQLite Settings

| Property | Contract |
| --- | --- |
| Container format | Standard SQLite 3 database file (`SQLite format 3\0` header) |
| Text encoding | UTF-8 |
| Journal mode | `WAL` (Write-Ahead Logging; optional transient `-wal` / `-shm` sidecars while open) |
| Foreign keys | `PRAGMA foreign_keys = ON` enforced on every connection |
| Concurrency | Single-writer immediate transactions (`BEGIN IMMEDIATE`) with `PRAGMA busy_timeout` |
| Integrity | Must pass `PRAGMA integrity_check = 'ok'` and empty `PRAGMA foreign_key_check` |

### Safe Backup & Snapshot

To produce a single self-contained archival file while the store is open or closed:

```sql
VACUUM INTO './store-backup.db';
```

Or via the SQLite CLI:

```bash
sqlite3 ./store.db ".backup './store-backup.db'"
```

Do not copy a live `store.db` file without its `-wal` sidecar unless the store
is closed cleanly or checkpointed with `PRAGMA wal_checkpoint(TRUNCATE)`.

## 2. Additive Migration Ledger (`_migrations`)

Schema evolution is tracked in `_migrations`:

```sql
CREATE TABLE _migrations (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE,
    checksum   TEXT,
    applied_at TEXT NOT NULL DEFAULT (datetime('now'))
);
```

### Stability Guarantees

1. **Additive-only across minor and patch releases:** Migrations `001_initial_schema`
   through `128_erp_finance_hardening` (and all future `v2.x` migrations) only add
   tables, columns, indexes, triggers, or backfills. Existing tables and columns
   are never dropped or destructively rewritten.
2. **Fail-closed checksum verification:** Every applied migration stores its
   64-character lowercase hex SHA-256 digest in `_migrations.checksum`. Opening
   a store whose recorded migration checksum does not match the canonical engine
   SQL fails closed instead of silently running against a corrupted schema.
3. **Automatic forward upgrade:** Opening a store created by an earlier `v1.x` or
   `v2.x` release automatically backfills missing legacy checksums, applies only
   the pending migrations in order (each in its own immediate transaction), and
   preserves all historical rows.
4. **Idempotent reopen:** Opening an already up-to-date store writes zero rows to
   `_migrations`.
5. **SQLite / PostgreSQL structural parity:** Enforced continuously by
   `crates/stateset-db/tests/postgres_schema_parity_gate.rs` across all shared
   commerce, inventory, WMS, finance, and Trust Kernel tables.

## 3. Data Representation Contracts

| Domain Type | SQLite Storage | PostgreSQL Storage | Contract |
| --- | --- | --- | --- |
| Money & quantities | `TEXT` (exact base-10 decimal string, e.g. `"125.50"`) | `NUMERIC` (unconstrained exact decimal) | Never binary `REAL` / `DOUBLE PRECISION`; currency scale validated at write boundary |
| Identifiers (UUIDs) | `TEXT` (lowercase hyphenated RFC 4122 UUID) | `UUID` | Globally unique across offline stores |
| Timestamps | `TEXT` (RFC 3339 UTC, e.g. `2026-12-27T17:00:00Z`) | `TIMESTAMPTZ` | Strictly UTC |
| Currency codes | `TEXT` (3-letter ISO 4217 uppercase, e.g. `"USD"`) | `TEXT` | Per-currency accounting; mixed currencies are never summed silently |
| Optimistic locking | `version INTEGER` | `INTEGER` | Monotonic per aggregate (`orders`, `shipments`, etc.); stale writes return `VersionConflict` |

## 4. Trust Kernel & Offline Verifiability Tables

When governed writes execute through the Trust Kernel, the store seals four
authoritative ledger structures inside the same transaction as the state
mutation:

| Table | Role |
| --- | --- |
| `kernel_receipts` | Durable execution receipts keyed by `idempotency_key` (`succeeded`, `previewed`, or `rejected`), preventing duplicate charges or shipments across retries and restarts |
| `kernel_audit_chain` | Append-only SHA-256 hash-chained ledger over RFC 8785 JCS canonical receipts (`sha256-jcs-v1`) |
| `kernel_outbox` | Transactional domain events emitted atomically with every mutating write (leased delivery + dead-letter queue) |
| `economic_budgets` | Immutable operator-provisioned spending limits with exact-decimal available/committed balances |

Exporting a `KernelAudit` bundle serializes the hash chain into a portable JSON
document that any third party can verify offline without opening `store.db`:

```bash
npx -y -p @stateset/cli stateset-verify --bundle ./audit-bundle.json
```

## 5. Compatibility & Conformance Verification

Two automated test suites defend this specification:

- **Cross-release legacy store upgrade compatibility:**
  `crates/stateset-db/tests/sqlite_store_format_compat.rs` creates an authentic
  early-release SQLite store (`001`–`026`) populated with historical customers,
  products, inventory, orders, and payments, upgrades it in place with the
  current engine, and verifies zero data loss, zero FK violations, backfilled
  columns, and full modern operation.
- **Public 4-surface behavioral conformance suite:**
  `bindings/test-vectors/business-outcomes-v1.json` executed identically across
  Rust, Node.js, Python, and Governed MCP via
  `scripts/ci/run_cross_interface_conformance.sh`.
