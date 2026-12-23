#![cfg(feature = "postgres")]
//! Gate: no PostgreSQL column silently rounds or refuses ordinary money.
//!
//! PostgreSQL rounds a value to the scale of its `NUMERIC(p, s)` column
//! without an error and refuses one that does not fit the precision. New
//! tables kept arriving with `DECIMAL(12, 2)` and `NUMERIC(12, 4)` money
//! columns, and each one disagreed with SQLite, which stores money as exact
//! text: migrations 107, 134, 136, 137 and 138 each repaired a batch.
//!
//! This reads the migrated schema and fails on any numeric column whose
//! precision is below [`MONEY_PRECISION`] unless it is listed in [`NARROW`]
//! with what it measures. Money belongs in `NUMERIC` with no limit, or in
//! `NUMERIC(28, 4)` where four decimals are wanted.

use std::collections::BTreeSet;

/// The smallest precision a money column may declare. The schema's own
/// limited money columns are `NUMERIC(19, 4)` and wider.
const MONEY_PRECISION: i32 = 19;

/// Every numeric column that is narrower than [`MONEY_PRECISION`], as
/// `(table, column, precision, scale)`, grouped by why that is acceptable.
const NARROW: &[(&str, &str, i32, i32)] = &[
    // -- Invoice money. Both backends round invoice amounts to cents, SQLite
    //    in code (`sqlite/invoices.rs`, `money`) and PostgreSQL through these
    //    columns, so widening them alone would make the backends disagree. An
    //    invoice of 10^10 or more is refused here and accepted by SQLite.
    ("invoice_direct_payments", "amount", 12, 2),
    ("invoice_items", "discount_amount", 12, 2),
    ("invoice_items", "line_total", 12, 2),
    ("invoice_items", "tax_amount", 12, 2),
    ("invoice_items", "unit_price", 12, 4),
    ("invoices", "amount_paid", 12, 2),
    ("invoices", "balance_due", 12, 2),
    ("invoices", "direct_amount_paid", 12, 2),
    ("invoices", "discount_amount", 12, 2),
    ("invoices", "shipping_amount", 12, 2),
    ("invoices", "subtotal", 12, 2),
    ("invoices", "tax_amount", 12, 2),
    ("invoices", "total", 12, 2),
    // -- Percentages and rates.
    ("ap_bill_items", "tax_rate", 12, 6),
    ("cost_variances", "variance_percent", 12, 6),
    ("invoices", "discount_percent", 5, 2),
    ("invoices", "tax_rate", 5, 2),
    ("subscription_plans", "discount_percent", 12, 6),
    ("subscriptions", "discount_percent", 12, 6),
    // -- Quantities.
    ("ap_bill_items", "quantity", 12, 4),
    ("backorder_allocations", "quantity", 12, 4),
    ("backorder_fulfillments", "quantity", 12, 4),
    ("backorders", "quantity_fulfilled", 12, 4),
    ("backorders", "quantity_ordered", 12, 4),
    ("backorders", "quantity_remaining", 12, 4),
    ("inspection_items", "quantity_failed", 12, 4),
    ("inspection_items", "quantity_inspected", 12, 4),
    ("inspection_items", "quantity_passed", 12, 4),
    ("invoice_items", "quantity", 12, 4),
    ("non_conformances", "disposition_quantity", 12, 4),
    ("non_conformances", "quantity_affected", 12, 4),
    ("purchase_order_items", "quantity_ordered", 12, 4),
    ("purchase_order_items", "quantity_received", 12, 4),
    ("receipts", "expected_quantity", 12, 4),
    ("receipts", "pending_inspection_quantity", 12, 4),
    ("receipts", "put_away_quantity", 12, 4),
    ("receipts", "received_quantity", 12, 4),
    // -- Weights, volumes and dimensions.
    ("cart_items", "weight", 12, 4),
    ("cartons", "height_cm", 12, 4),
    ("cartons", "length_cm", 12, 4),
    ("cartons", "weight_kg", 12, 4),
    ("cartons", "width_cm", 12, 4),
    ("locations", "current_volume_m3", 12, 4),
    ("locations", "current_weight_kg", 12, 4),
    ("locations", "max_volume_m3", 12, 4),
    ("locations", "max_weight_kg", 12, 4),
    ("pack_tasks", "total_weight_kg", 12, 4),
    ("product_variants", "weight", 10, 4),
    ("shipments", "weight_kg", 10, 3),
];

#[tokio::test]
async fn narrow_numeric_columns_are_listed_with_what_they_measure() {
    let Some(url) = stateset_test_utils::postgres_url() else {
        eprintln!("POSTGRES_URL/DATABASE_URL not set; skipping the PostgreSQL money column gate");
        return;
    };
    // A schema of its own, so the columns read are the ones the embedded
    // migrations create and nothing another test left behind.
    let schema = format!("money_columns_{}", uuid::Uuid::new_v4().simple());
    let admin = sqlx::PgPool::connect(&url).await.expect("connect to test database");
    sqlx::query(&format!("CREATE SCHEMA {schema}"))
        .execute(&admin)
        .await
        .expect("create isolated schema");
    let separator = if url.contains('?') { '&' } else { '?' };
    let scoped_url = format!("{url}{separator}options=-csearch_path%3D{schema}%2Cpublic");
    let db = stateset_db::PostgresDatabase::connect(scoped_url)
        .await
        .expect("migrate fresh PostgreSQL store");

    let rows: Vec<(String, String, i32, i32)> = sqlx::query_as(
        "SELECT c.table_name::text, c.column_name::text,
                c.numeric_precision::int, c.numeric_scale::int
         FROM information_schema.columns c
         JOIN information_schema.tables t
           ON t.table_schema = c.table_schema AND t.table_name = c.table_name
         WHERE c.table_schema = $1 AND t.table_type = 'BASE TABLE'
           AND c.data_type = 'numeric' AND c.numeric_precision < $2
         ORDER BY 1, 2",
    )
    .bind(&schema)
    .bind(MONEY_PRECISION)
    .fetch_all(db.pool())
    .await
    .expect("read numeric columns");

    db.pool().close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(&admin)
        .await
        .expect("remove test schema");

    assert!(rows.len() > 40, "the migrated schema was not read: {} narrow columns", rows.len());

    let found: BTreeSet<(&str, &str, i32, i32)> =
        rows.iter().map(|(t, c, p, s)| (t.as_str(), c.as_str(), *p, *s)).collect();
    let listed: BTreeSet<(&str, &str, i32, i32)> = NARROW.iter().copied().collect();
    assert_eq!(listed.len(), NARROW.len(), "NARROW lists a column twice");

    let unlisted: Vec<String> = found
        .difference(&listed)
        .map(|(t, c, p, s)| format!("  {t}.{c} NUMERIC({p}, {s})"))
        .collect();
    assert!(
        unlisted.is_empty(),
        "numeric column(s) narrower than NUMERIC({MONEY_PRECISION}, _):\n{}\n\
         PostgreSQL rounds to the scale without an error and refuses 10^(precision - scale) \
         and above. Store money as NUMERIC, or NUMERIC(28, 4) where four decimals are wanted. \
         If the column is not money, add it to NARROW under what it measures.",
        unlisted.join("\n")
    );

    let stale: Vec<String> = listed
        .difference(&found)
        .map(|(t, c, p, s)| format!("  {t}.{c} NUMERIC({p}, {s})"))
        .collect();
    assert!(
        stale.is_empty(),
        "NARROW lists column(s) the schema no longer has at that type; remove them:\n{}",
        stale.join("\n")
    );
}
