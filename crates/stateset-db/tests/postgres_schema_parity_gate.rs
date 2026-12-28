#![cfg(all(feature = "sqlite", feature = "postgres"))]
//! Gate: SQLite and PostgreSQL schemas must stay in structural parity.
//!
//! Opens a fresh SQLite store (`SqliteDatabase::in_memory`) and a fresh
//! isolated PostgreSQL schema (`PostgresDatabase::connect`), introspects every
//! base table and column in both backends, and fails whenever a table or column
//! exists on only one backend unless explicitly documented in the backend-only
//! allowlist below.
//!
//! Requires `POSTGRES_URL` / `DATABASE_URL`; skipped when unset.

use std::collections::{BTreeMap, BTreeSet};

/// Tables that intentionally exist only on SQLite (excluding `sqlite_*` internal
/// tables and SQLite FTS5 virtual/shadow tables matched by [`is_sqlite_fts_table`]).
const SQLITE_ONLY_TABLES: &[(&str, &str)] = &[
    ("audit_log", "Opt-in SQLite audit helper table (see crates/stateset-db/src/audit.rs)"),
    ("product_currency_prices", "Legacy SQLite multi-currency product price table"),
    #[cfg(feature = "vector")]
    ("customer_embeddings", "SQLite-only `vector` feature embedding index"),
    #[cfg(feature = "vector")]
    ("embedding_metadata", "SQLite-only `vector` feature metadata table"),
    #[cfg(feature = "vector")]
    ("inventory_embeddings", "SQLite-only `vector` feature embedding index"),
    #[cfg(feature = "vector")]
    ("order_embeddings", "SQLite-only `vector` feature embedding index"),
    #[cfg(feature = "vector")]
    ("product_embeddings", "SQLite-only `vector` feature embedding index"),
];

/// Tables that intentionally exist only on PostgreSQL.
const POSTGRES_ONLY_TABLES: &[(&str, &str)] = &[
    #[cfg(feature = "saga")]
    ("sagas", "PostgreSQL-only `saga` feature coordinator table"),
    #[cfg(feature = "saga")]
    ("saga_steps", "PostgreSQL-only `saga` feature step table"),
];

/// Shared migration bookkeeping tables whose presence differs by backend.
const MIGRATION_TABLES: &[&str] = &["_migrations", "_stateset_migrations", "schema_migrations"];

/// Finite baseline of pre-existing backend-specific column naming / legacy
/// differences on shared tables: `(table, sqlite_only_cols, postgres_only_cols, reason)`.
///
/// This list is a strict ratchet:
/// - Any NEW column added to only one backend fails this gate immediately.
/// - Any legacy difference resolved in the future must be removed here (stale entries fail).
const KNOWN_LEGACY_COLUMN_DIFFS: &[(&str, &[&str], &[&str], &str)] = &[
    ("cart_items", &["currency"], &[], "Legacy SQLite per-line currency column"),
    (
        "custom_object_records",
        &["values_json"],
        &["values"],
        "SQLite TEXT *_json vs Postgres JSONB column name",
    ),
    (
        "custom_object_types",
        &["fields_json"],
        &["fields"],
        "SQLite TEXT *_json vs Postgres JSONB column name",
    ),
    (
        "gift_card_transactions",
        &["notes", "type"],
        &["transaction_type"],
        "Legacy gift_card_transactions column naming difference",
    ),
    (
        "gift_cards",
        &["customer_id", "issued_by", "notes"],
        &["message", "recipient_email", "sender_name"],
        "Legacy gift_cards metadata column divergence",
    ),
    (
        "http_idempotency_keys",
        &["created_at_sub_ms_ns"],
        &["created_at_epoch_seconds", "created_at_subsec_ns"],
        "Backend-specific sub-second timestamp storage for HTTP idempotency",
    ),
    ("loyalty_accounts", &["status"], &[], "Legacy SQLite loyalty_accounts.status column"),
    (
        "order_items",
        &["currency", "unit_price_base"],
        &[],
        "Legacy SQLite order_items base-currency helper columns",
    ),
    (
        "orders",
        &["base_currency_total", "exchange_rate"],
        &[],
        "Legacy SQLite orders base-currency helper columns",
    ),
    ("reviews", &["reported"], &["report_count"], "Legacy reviews report flag vs counter column"),
];

fn is_sqlite_fts_table(name: &str) -> bool {
    name.ends_with("_fts")
        || name.ends_with("_fts_config")
        || name.ends_with("_fts_content")
        || name.ends_with("_fts_data")
        || name.ends_with("_fts_docsize")
        || name.ends_with("_fts_idx")
}

fn sqlite_schema() -> BTreeMap<String, BTreeSet<String>> {
    let db = stateset_db::SqliteDatabase::in_memory().expect("migrate fresh SQLite store");
    let conn = db.conn().expect("sqlite conn");

    let mut stmt = conn
        .prepare(
            "SELECT name FROM sqlite_master
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%'
             ORDER BY name",
        )
        .expect("list sqlite tables");
    let tables: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .expect("query sqlite tables")
        .collect::<Result<Vec<_>, _>>()
        .expect("collect sqlite tables");

    let mut schema = BTreeMap::new();
    for table in tables {
        // Table names come directly from sqlite_master; quote safely.
        let escaped = table.replace('"', "\"\"");
        let mut col_stmt =
            conn.prepare(&format!("PRAGMA table_info(\"{escaped}\")")).expect("pragma table_info");
        let cols: BTreeSet<String> = col_stmt
            .query_map([], |row| row.get::<_, String>(1))
            .expect("query pragma")
            .collect::<Result<BTreeSet<_>, _>>()
            .expect("collect columns");
        schema.insert(table, cols);
    }
    schema
}

#[tokio::test]
async fn sqlite_and_postgres_schemas_stay_in_parity() {
    let Some(url) = stateset_test_utils::postgres_url() else {
        eprintln!("POSTGRES_URL/DATABASE_URL not set; skipping schema parity gate");
        return;
    };

    let sqlite = sqlite_schema();

    let schema_name = format!("schema_parity_{}", uuid::Uuid::new_v4().simple());
    let admin = sqlx::PgPool::connect(&url).await.expect("connect to postgres");
    sqlx::query(&format!("CREATE SCHEMA {schema_name}"))
        .execute(&admin)
        .await
        .expect("create isolated schema");
    let separator = if url.contains('?') { '&' } else { '?' };
    let scoped_url = format!("{url}{separator}options=-csearch_path%3D{schema_name}%2Cpublic");
    let pg = stateset_db::PostgresDatabase::connect(scoped_url)
        .await
        .expect("migrate fresh PostgreSQL store");

    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.table_name::text, c.column_name::text
         FROM information_schema.columns c
         JOIN information_schema.tables t
           ON t.table_schema = c.table_schema AND t.table_name = c.table_name
         WHERE c.table_schema = $1 AND t.table_type = 'BASE TABLE'
         ORDER BY 1, 2",
    )
    .bind(&schema_name)
    .fetch_all(pg.pool())
    .await
    .expect("read postgres schema");

    pg.pool().close().await;
    sqlx::query(&format!("DROP SCHEMA {schema_name} CASCADE"))
        .execute(&admin)
        .await
        .expect("drop isolated schema");

    let mut postgres: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (table, col) in rows {
        postgres.entry(table).or_default().insert(col);
    }

    let migration_tables: BTreeSet<&str> = MIGRATION_TABLES.iter().copied().collect();
    let sqlite_only_allowed: BTreeSet<&str> = SQLITE_ONLY_TABLES.iter().map(|(t, _)| *t).collect();
    let pg_only_allowed: BTreeSet<&str> = POSTGRES_ONLY_TABLES.iter().map(|(t, _)| *t).collect();

    let mut known_col_diffs: BTreeMap<&str, (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
    for (table, sq, pg_cols, _reason) in KNOWN_LEGACY_COLUMN_DIFFS {
        known_col_diffs
            .insert(*table, (sq.iter().copied().collect(), pg_cols.iter().copied().collect()));
    }

    let mut missing_tables_in_pg = Vec::new();
    let mut missing_tables_in_sqlite = Vec::new();
    let mut stale_allowlist_entries = Vec::new();
    let mut unexpected_column_diffs = Vec::new();

    for table in sqlite.keys() {
        if migration_tables.contains(table.as_str()) || is_sqlite_fts_table(table) {
            continue;
        }
        if !postgres.contains_key(table) && !sqlite_only_allowed.contains(table.as_str()) {
            missing_tables_in_pg.push(table.clone());
        }
    }
    for table in postgres.keys() {
        if migration_tables.contains(table.as_str()) {
            continue;
        }
        if !sqlite.contains_key(table) && !pg_only_allowed.contains(table.as_str()) {
            missing_tables_in_sqlite.push(table.clone());
        }
    }
    for (table, _) in SQLITE_ONLY_TABLES {
        if !sqlite.contains_key(*table) || postgres.contains_key(*table) {
            stale_allowlist_entries.push(format!("SQLITE_ONLY_TABLES: {table}"));
        }
    }
    for (table, _) in POSTGRES_ONLY_TABLES {
        if !postgres.contains_key(*table) || sqlite.contains_key(*table) {
            stale_allowlist_entries.push(format!("POSTGRES_ONLY_TABLES: {table}"));
        }
    }

    for (table, sq_cols) in &sqlite {
        if migration_tables.contains(table.as_str()) {
            continue;
        }
        let Some(pg_cols) = postgres.get(table) else { continue };
        let only_sq: BTreeSet<&str> = sq_cols.difference(pg_cols).map(String::as_str).collect();
        let only_pg: BTreeSet<&str> = pg_cols.difference(sq_cols).map(String::as_str).collect();
        match known_col_diffs.remove(table.as_str()) {
            Some((expected_sq, expected_pg)) => {
                if only_sq != expected_sq || only_pg != expected_pg {
                    unexpected_column_diffs.push(format!(
                        "{table}: actual(sqlite_only={only_sq:?}, postgres_only={only_pg:?}) != \
                         documented(sqlite_only={expected_sq:?}, postgres_only={expected_pg:?})"
                    ));
                }
            }
            None if !only_sq.is_empty() || !only_pg.is_empty() => {
                unexpected_column_diffs
                    .push(format!("{table}: sqlite_only={only_sq:?} postgres_only={only_pg:?}"));
            }
            None => {}
        }
    }
    for (stale_table, _) in known_col_diffs {
        stale_allowlist_entries.push(format!("KNOWN_LEGACY_COLUMN_DIFFS: {stale_table}"));
    }

    assert!(
        missing_tables_in_pg.is_empty()
            && missing_tables_in_sqlite.is_empty()
            && unexpected_column_diffs.is_empty()
            && stale_allowlist_entries.is_empty(),
        "SQLite vs PostgreSQL schema parity gate failed:\n\
         missing in Postgres ({}): {missing_tables_in_pg:?}\n\
         missing in SQLite ({}): {missing_tables_in_sqlite:?}\n\
         unexpected column diffs ({}):\n  {}\n\
         stale allowlist entries ({}): {stale_allowlist_entries:?}",
        missing_tables_in_pg.len(),
        missing_tables_in_sqlite.len(),
        unexpected_column_diffs.len(),
        unexpected_column_diffs.join("\n  "),
        stale_allowlist_entries.len(),
    );
}
