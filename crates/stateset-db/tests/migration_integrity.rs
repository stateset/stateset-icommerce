//! SQLite schema migration integrity, idempotency, and tamper-detection tests.
//!
//! Verifies against a real file-backed SQLite database:
//!   1. All known engine migrations apply cleanly with 64-hex SHA-256 checksums.
//!   2. `PRAGMA integrity_check` returns `"ok"` and `PRAGMA foreign_key_check` is empty.
//!   3. Closing and re-opening the database multiple times is 100% idempotent.
//!   4. Tampering with a recorded migration checksum causes re-open to fail closed.

#![cfg(feature = "sqlite")]

use stateset_db::migrations::known_migration_names;
use stateset_db::{DatabaseConfig, SqliteDatabase};
use uuid::Uuid;

#[test]
fn sqlite_migrations_are_idempotent_fk_clean_and_fail_closed_on_checksum_tamper() {
    let dir = std::env::temp_dir().join(format!("stateset-mig-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let db_path = dir.join("schema.db");
    let db_url = db_path.to_string_lossy().to_string();

    let expected_names = known_migration_names();
    assert!(
        expected_names.len() >= 10,
        "Expected substantial engine migration history, found {}",
        expected_names.len()
    );

    let first_checksums: Vec<(String, String)>;
    {
        let db = SqliteDatabase::new(&DatabaseConfig::sqlite(&db_url))
            .expect("open fresh file-backed sqlite db");
        let health = db.health_check().expect("health_check");
        assert!(health.db_size_bytes > 0);

        let storage = db.storage_status().expect("storage_status");
        assert_eq!(storage.journal_mode.to_lowercase(), "wal");

        let conn = db.conn().expect("get sqlite conn");
        let integrity: String = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .expect("PRAGMA integrity_check");
        assert_eq!(integrity, "ok");

        let mut fk_stmt = conn.prepare("PRAGMA foreign_key_check").expect("prepare fk check");
        let fk_violations =
            fk_stmt.query_map([], |row| row.get::<_, String>(0)).expect("run fk check").count();
        assert_eq!(fk_violations, 0, "Freshly migrated schema must have zero FK violations");

        let table_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )
            .expect("count tables");
        assert!(table_count >= 50, "Expected >= 50 commerce tables, found {table_count}");

        let mut stmt = conn
            .prepare("SELECT name, COALESCE(checksum, '') FROM _migrations ORDER BY id ASC")
            .expect("query _migrations");
        first_checksums = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .expect("read _migrations")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect _migrations");

        assert!(!first_checksums.is_empty());
        for (name, checksum) in &first_checksums {
            assert_eq!(
                checksum.len(),
                64,
                "Migration {name} should record a 64-hex SHA-256 checksum, got {checksum:?}"
            );
            assert!(checksum.chars().all(|c| c.is_ascii_hexdigit()));
        }
    }

    // Re-open the same file-backed DB twice: migrations must be 100% idempotent.
    for reopen in 1..=2 {
        let db = SqliteDatabase::new(&DatabaseConfig::sqlite(&db_url))
            .unwrap_or_else(|e| panic!("reopen #{reopen} failed: {e}"));
        let conn = db.conn().expect("reopen conn");
        let mut stmt = conn
            .prepare("SELECT name, COALESCE(checksum, '') FROM _migrations ORDER BY id ASC")
            .expect("query _migrations on reopen");
        let current: Vec<(String, String)> = stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .expect("read _migrations on reopen")
            .collect::<Result<Vec<_>, _>>()
            .expect("collect _migrations on reopen");
        assert_eq!(
            current, first_checksums,
            "Reopen #{reopen} must preserve exact migration ledger and checksums"
        );
    }

    // Tamper one recorded checksum and prove subsequent open fails closed.
    {
        let conn = rusqlite::Connection::open(&db_path).expect("open raw sqlite for tamper");
        let target_name = &first_checksums[0].0;
        conn.execute(
            "UPDATE _migrations SET checksum = ? WHERE name = ?",
            rusqlite::params!["0".repeat(64), target_name],
        )
        .expect("corrupt migration checksum");
    }

    let tampered_open = SqliteDatabase::new(&DatabaseConfig::sqlite(&db_url));
    assert!(
        tampered_open.is_err(),
        "Opening a database with a tampered _migrations checksum must fail closed"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
