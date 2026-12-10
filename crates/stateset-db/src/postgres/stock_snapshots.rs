//! PostgreSQL implementation of the stock snapshot repository

use super::{block_on, map_db_error};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::postgres::PgPool;
use sqlx::{FromRow, Postgres, QueryBuilder};
use stateset_core::{
    CaptureStockSnapshot, CommerceError, Result, StockSnapshot, StockSnapshotFilter,
    StockSnapshotId, StockSnapshotLine, StockSnapshotLineId, StockSnapshotRepository,
};

/// PostgreSQL-backed [`StockSnapshotRepository`].
#[derive(Debug, Clone)]
pub struct PgStockSnapshotRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct SnapshotRow {
    id: StockSnapshotId,
    label: Option<String>,
    total_skus: i64,
    total_units: Decimal,
    captured_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct LineRow {
    id: StockSnapshotLineId,
    stock_snapshot_id: StockSnapshotId,
    product_id: Option<uuid::Uuid>,
    sku: String,
    quantity_on_hand: Decimal,
    quantity_available: Decimal,
    location: Option<String>,
}

impl PgStockSnapshotRepository {
    async fn load_lines_on(
        conn: &mut sqlx::PgConnection,
        id: StockSnapshotId,
    ) -> Result<Vec<StockSnapshotLine>> {
        let rows = sqlx::query_as::<_, LineRow>(
            "SELECT * FROM stock_snapshot_lines WHERE stock_snapshot_id = $1 ORDER BY sku",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(map_db_error)?;
        Ok(rows.into_iter().map(Self::row_to_line).collect())
    }
    async fn load_full_on(
        conn: &mut sqlx::PgConnection,
        id: StockSnapshotId,
    ) -> Result<Option<StockSnapshot>> {
        let row = sqlx::query_as::<_, SnapshotRow>("SELECT * FROM stock_snapshots WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(map_db_error)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mut head = Self::row_to_head(row);
        head.lines = Self::load_lines_on(conn, id).await?;
        Ok(Some(head))
    }
    pub(super) async fn capture_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CaptureStockSnapshot,
    ) -> Result<StockSnapshot> {
        if !input.lines.is_empty() {
            return Err(CommerceError::ValidationError(
                "Snapshot lines are read from the stock ledger; omit caller-supplied lines".into(),
            ));
        }
        let id = StockSnapshotId::new();
        let now = Utc::now();
        type BalanceRow = (Option<uuid::Uuid>, String, Decimal, Decimal, Option<String>);
        let rows: Vec<BalanceRow> = sqlx::query_as("SELECT v.product_id, i.sku, b.quantity_on_hand, b.quantity_available, w.code FROM inventory_balances b JOIN inventory_items i ON i.id = b.item_id LEFT JOIN product_variants v ON v.sku = i.sku LEFT JOIN warehouses w ON w.id = b.location_id ORDER BY i.sku, b.location_id").fetch_all(tx.as_mut()).await.map_err(map_db_error)?;
        let lines: Vec<StockSnapshotLine> = rows
            .into_iter()
            .map(|(product, sku, on_hand, available, location)| StockSnapshotLine {
                id: StockSnapshotLineId::new(),
                stock_snapshot_id: id,
                product_id: product.map(Into::into),
                sku,
                quantity_on_hand: on_hand,
                quantity_available: available,
                location,
            })
            .collect();
        let total_skus =
            lines.iter().map(|line| &line.sku).collect::<std::collections::HashSet<_>>().len();
        let total_units: Decimal = lines.iter().map(|line| line.quantity_on_hand).sum();

        sqlx::query(
            "INSERT INTO stock_snapshots (id, label, total_skus, total_units, captured_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(&input.label)
        .bind(total_skus as i64)
        .bind(total_units)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        for line in &lines {
            sqlx::query(
                "INSERT INTO stock_snapshot_lines (id, stock_snapshot_id, product_id, sku, quantity_on_hand, quantity_available, location)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(StockSnapshotLineId::new())
            .bind(id)
            .bind(line.product_id.map(|id| *id.as_uuid()))
            .bind(&line.sku)
            .bind(line.quantity_on_hand)
            .bind(line.quantity_available)
            .bind(&line.location)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "stock_snapshot.captured",
                aggregate_type: "stock_snapshot",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "snapshot_id": &id_str,
                    "total_skus": total_skus as u64,
                    "total_units": total_units.to_string(),
                    "line_count": lines.len(),
                }),
            },
        )
        .await?;

        Self::load_full_on(tx.as_mut(), id)
            .await?
            .ok_or_else(|| CommerceError::DatabaseError("Failed to create stock snapshot".into()))
    }
    pub(super) async fn delete_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: StockSnapshotId,
    ) -> Result<()> {
        let id_str = id.to_string();
        let lines_deleted =
            sqlx::query("DELETE FROM stock_snapshot_lines WHERE stock_snapshot_id = $1")
                .bind(id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .rows_affected();
        let snapshots_deleted = sqlx::query("DELETE FROM stock_snapshots WHERE id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if snapshots_deleted > 0 || lines_deleted > 0 {
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "stock_snapshot.deleted",
                    aggregate_type: "stock_snapshot",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "snapshot_id": &id_str,
                        "lines_deleted": lines_deleted,
                    }),
                },
            )
            .await?;
        }
        Ok(())
    }

    /// Create a new repository over the given pool.
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_head(row: SnapshotRow) -> StockSnapshot {
        StockSnapshot {
            id: row.id,
            label: row.label,
            total_skus: row.total_skus.max(0) as u64,
            total_units: row.total_units,
            lines: Vec::new(),
            captured_at: row.captured_at,
        }
    }

    fn row_to_line(row: LineRow) -> StockSnapshotLine {
        StockSnapshotLine {
            id: row.id,
            stock_snapshot_id: row.stock_snapshot_id,
            product_id: row.product_id.map(Into::into),
            sku: row.sku,
            quantity_on_hand: row.quantity_on_hand,
            quantity_available: row.quantity_available,
            location: row.location,
        }
    }

    async fn load_full(&self, id: StockSnapshotId) -> Result<Option<StockSnapshot>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::load_full_on(&mut conn, id).await
    }

    /// Capture a new stock snapshot.
    pub async fn capture_async(&self, input: CaptureStockSnapshot) -> Result<StockSnapshot> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::capture_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Get a snapshot by ID (with lines).
    pub async fn get_async(&self, id: StockSnapshotId) -> Result<Option<StockSnapshot>> {
        self.load_full(id).await
    }

    /// Get the most recent snapshot, if any.
    pub async fn latest_async(&self) -> Result<Option<StockSnapshot>> {
        let id: Option<StockSnapshotId> =
            sqlx::query_scalar("SELECT id FROM stock_snapshots ORDER BY captured_at DESC LIMIT 1")
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_error)?;
        match id {
            Some(id) => self.load_full(id).await,
            None => Ok(None),
        }
    }

    /// List snapshots (header-level; lines omitted, fetch via `get`).
    pub async fn list_async(&self, filter: StockSnapshotFilter) -> Result<Vec<StockSnapshot>> {
        let mut builder = QueryBuilder::<Postgres>::new(
            "SELECT * FROM stock_snapshots ORDER BY captured_at DESC",
        );
        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(i64::from(offset));
        }
        let rows = builder
            .build_query_as::<SnapshotRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;
        Ok(rows.into_iter().map(Self::row_to_head).collect())
    }

    /// Delete a snapshot and its lines.
    pub async fn delete_async(&self, id: StockSnapshotId) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        Self::delete_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }
}

impl StockSnapshotRepository for PgStockSnapshotRepository {
    fn inventory_aging(
        &self,
        as_of: chrono::NaiveDate,
    ) -> Result<stateset_core::InventoryAgingReport> {
        block_on(async {
            let mut tx = self.pool.begin().await.map_err(map_db_error)?;
            sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            let report = super::stock_reports::aging(&mut tx, as_of).await?;
            tx.commit().await.map_err(map_db_error)?;
            Ok(report)
        })
    }

    fn capture(&self, input: CaptureStockSnapshot) -> Result<StockSnapshot> {
        block_on(self.capture_async(input))
    }

    fn get(&self, id: StockSnapshotId) -> Result<Option<StockSnapshot>> {
        block_on(self.get_async(id))
    }

    fn latest(&self) -> Result<Option<StockSnapshot>> {
        block_on(self.latest_async())
    }

    fn list(&self, filter: StockSnapshotFilter) -> Result<Vec<StockSnapshot>> {
        block_on(self.list_async(filter))
    }

    fn delete(&self, id: StockSnapshotId) -> Result<()> {
        block_on(self.delete_async(id))
    }
}
