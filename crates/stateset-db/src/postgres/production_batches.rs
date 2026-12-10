//! PostgreSQL production batch repository implementation

use super::map_db_error;
use chrono::{DateTime, Utc};
use sqlx::FromRow;
use sqlx::postgres::PgPool;
use stateset_core::{
    CommerceError, CreateProductionBatch, ProductionBatch, ProductionBatchFilter,
    ProductionBatchId, ProductionBatchRepository, ProductionBatchStatus, Result,
    UpdateProductionBatch,
};
use uuid::Uuid;

/// PostgreSQL implementation of `ProductionBatchRepository`
#[derive(Debug, Clone)]
pub struct PgProductionBatchRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct ProductionBatchRow {
    id: Uuid,
    name: String,
    status: String,
    vendor_id: Option<Uuid>,
    work_order_ids: serde_json::Value,
    unresolved_links: bool,
    notes: Option<String>,
    scheduled_start: Option<DateTime<Utc>>,
    scheduled_end: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl PgProductionBatchRepository {
    pub(super) async fn create_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateProductionBatch,
    ) -> Result<ProductionBatch> {
        let id = ProductionBatchId::new();
        let now = Utc::now();
        let work_order_ids = serde_json::to_value(&input.work_order_ids)
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        sqlx::query(
            "INSERT INTO production_batches (id, name, status, vendor_id, work_order_ids, notes, scheduled_start, scheduled_end, created_at, updated_at)
             VALUES ($1, $2, 'planned', $3, $4, $5, $6, $7, $8, $8)",
        )
        .bind(Uuid::from(id))
        .bind(&input.name)
        .bind(input.vendor_id)
        .bind(&work_order_ids)
        .bind(&input.notes)
        .bind(input.scheduled_start)
        .bind(input.scheduled_end)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::production_batch_members::add(tx, id.into(), &input.work_order_ids, now).await?;
        let row = sqlx::query_as::<_, ProductionBatchRow>(
            "SELECT * FROM production_batch_state WHERE id = $1",
        )
        .bind(Uuid::from(id))
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let batch = Self::row_to_batch(row)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "production_batch.created",
                aggregate_type: "production_batch",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "batch_id": id_str,
                    "status": batch.status.to_string(),
                    "vendor_id": batch.vendor_id.map(|v| v.to_string()),
                    "work_order_count": batch.work_order_ids.len(),
                    "scheduled_start": batch.scheduled_start.map(|d| d.to_rfc3339()),
                    "scheduled_end": batch.scheduled_end.map(|d| d.to_rfc3339()),
                }),
            },
        )
        .await?;
        Ok(batch)
    }
    pub(super) async fn update_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: ProductionBatchId,
        input: UpdateProductionBatch,
    ) -> Result<ProductionBatch> {
        let now = Utc::now();
        super::production_batch_members::update_status(tx, id.into(), input.status, now).await?;
        sqlx::query("UPDATE production_batches SET name = COALESCE($1, name), vendor_id = COALESCE($2, vendor_id), notes = COALESCE($3, notes), scheduled_start = COALESCE($4, scheduled_start), scheduled_end = COALESCE($5, scheduled_end), updated_at = $6 WHERE id = $7")
            .bind(input.name).bind(input.vendor_id).bind(input.notes).bind(input.scheduled_start).bind(input.scheduled_end).bind(now).bind(Uuid::from(id)).execute(tx.as_mut()).await.map_err(map_db_error)?;
        let row = sqlx::query_as::<_, ProductionBatchRow>(
            "SELECT * FROM production_batch_state WHERE id = $1",
        )
        .bind(Uuid::from(id))
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let batch = Self::row_to_batch(row)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "production_batch.updated",
                aggregate_type: "production_batch",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "batch_id": id_str,
                    "status": batch.status.to_string(),
                    "vendor_id": batch.vendor_id.map(|v| v.to_string()),
                    "work_order_count": batch.work_order_ids.len(),
                    "scheduled_start": batch.scheduled_start.map(|d| d.to_rfc3339()),
                    "scheduled_end": batch.scheduled_end.map(|d| d.to_rfc3339()),
                }),
            },
        )
        .await?;
        Ok(batch)
    }
    pub(super) async fn delete_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: ProductionBatchId,
    ) -> Result<()> {
        super::production_batch_members::guard(tx, id.into(), true, Utc::now()).await?;
        let res = sqlx::query("DELETE FROM production_batches WHERE id = $1")
            .bind(Uuid::from(id))
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        if res.rows_affected() > 0 {
            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "production_batch.deleted",
                    aggregate_type: "production_batch",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({ "batch_id": id_str }),
                },
            )
            .await?;
        }
        Ok(())
    }
    pub(super) async fn add_work_orders_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: ProductionBatchId,
        work_order_ids: Vec<Uuid>,
    ) -> Result<ProductionBatch> {
        let now = Utc::now();
        super::production_batch_members::guard(tx, id.into(), true, now).await?;
        super::production_batch_members::add(tx, id.into(), &work_order_ids, now).await?;
        let row = sqlx::query_as::<_, ProductionBatchRow>(
            "SELECT * FROM production_batch_state WHERE id = $1",
        )
        .bind(Uuid::from(id))
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let batch = Self::row_to_batch(row)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "production_batch.work_orders_added",
                aggregate_type: "production_batch",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "batch_id": id_str,
                    "requested_count": work_order_ids.len(),
                    "work_order_count": batch.work_order_ids.len(),
                }),
            },
        )
        .await?;
        Ok(batch)
    }
    pub(super) async fn remove_work_order_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: ProductionBatchId,
        work_order_id: Uuid,
    ) -> Result<ProductionBatch> {
        let now = Utc::now();
        super::production_batch_members::guard(tx, id.into(), true, now).await?;
        let res = sqlx::query(
            "DELETE FROM production_batch_work_orders WHERE batch_id = $1 AND work_order_id = $2",
        )
        .bind(Uuid::from(id))
        .bind(work_order_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        super::production_batch_members::sync(tx, id.into(), now).await?;
        let row = sqlx::query_as::<_, ProductionBatchRow>(
            "SELECT * FROM production_batch_state WHERE id = $1",
        )
        .bind(Uuid::from(id))
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let batch = Self::row_to_batch(row)?;
        if res.rows_affected() > 0 {
            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "production_batch.work_order_removed",
                    aggregate_type: "production_batch",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({
                        "batch_id": id_str,
                        "work_order_id": work_order_id.to_string(),
                        "work_order_count": batch.work_order_ids.len(),
                    }),
                },
            )
            .await?;
        }
        Ok(batch)
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_batch(row: ProductionBatchRow) -> Result<ProductionBatch> {
        if row.unresolved_links {
            return Err(CommerceError::ValidationError(
                "Legacy production batch has missing work-order links; reconcile before reading"
                    .into(),
            ));
        }
        let status: ProductionBatchStatus = row.status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid production_batch.status '{}': {}",
                row.status, e
            ))
        })?;
        let work_order_ids: Vec<Uuid> =
            serde_json::from_value(row.work_order_ids).map_err(|e| {
                CommerceError::DatabaseError(format!(
                    "Invalid production_batch.work_order_ids: {e}"
                ))
            })?;
        Ok(ProductionBatch {
            id: row.id.into(),
            name: row.name,
            status,
            vendor_id: row.vendor_id,
            work_order_ids,
            notes: row.notes,
            scheduled_start: row.scheduled_start,
            scheduled_end: row.scheduled_end,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    async fn fetch_async(&self, id: Uuid) -> Result<Option<ProductionBatch>> {
        let row = sqlx::query_as::<_, ProductionBatchRow>(
            "SELECT * FROM production_batch_state WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;
        row.map(Self::row_to_batch).transpose()
    }

    /// Create a production batch (async)
    pub async fn create_async(&self, input: CreateProductionBatch) -> Result<ProductionBatch> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Get a production batch by ID (async)
    pub async fn get_async(&self, id: ProductionBatchId) -> Result<Option<ProductionBatch>> {
        self.fetch_async(id.into()).await
    }

    /// Update a production batch (async, partial)
    pub async fn update_async(
        &self,
        id: ProductionBatchId,
        input: UpdateProductionBatch,
    ) -> Result<ProductionBatch> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::update_tx(&mut tx, id, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// List production batches (async)
    pub async fn list_async(&self, filter: ProductionBatchFilter) -> Result<Vec<ProductionBatch>> {
        let limit = super::effective_limit(filter.limit);
        let offset = i64::from(filter.offset.unwrap_or(0));

        let mut query = String::from("SELECT * FROM production_batch_state WHERE 1=1");
        let mut param_idx = 1;
        if filter.status.is_some() {
            query.push_str(&format!(" AND status = ${param_idx}"));
            param_idx += 1;
        }
        if filter.vendor_id.is_some() {
            query.push_str(&format!(" AND vendor_id = ${param_idx}"));
            param_idx += 1;
        }
        query.push_str(&format!(
            " ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
            param_idx,
            param_idx + 1
        ));

        let mut q = sqlx::query_as::<_, ProductionBatchRow>(&query);
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }
        if let Some(vendor_id) = filter.vendor_id {
            q = q.bind(vendor_id);
        }
        let rows = q.bind(limit).bind(offset).fetch_all(&self.pool).await.map_err(map_db_error)?;
        rows.into_iter().map(Self::row_to_batch).collect()
    }

    /// Delete a production batch (async)
    pub async fn delete_async(&self, id: ProductionBatchId) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        Self::delete_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    /// Add work orders to a batch, ignoring duplicates (async)
    pub async fn add_work_orders_async(
        &self,
        id: ProductionBatchId,
        work_order_ids: Vec<Uuid>,
    ) -> Result<ProductionBatch> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::add_work_orders_tx(&mut tx, id, work_order_ids).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Remove a work order from a batch (async)
    pub async fn remove_work_order_async(
        &self,
        id: ProductionBatchId,
        work_order_id: Uuid,
    ) -> Result<ProductionBatch> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::remove_work_order_tx(&mut tx, id, work_order_id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }
}

impl ProductionBatchRepository for PgProductionBatchRepository {
    fn create(&self, input: CreateProductionBatch) -> Result<ProductionBatch> {
        super::block_on(self.create_async(input))
    }

    fn get(&self, id: ProductionBatchId) -> Result<Option<ProductionBatch>> {
        super::block_on(self.get_async(id))
    }

    fn update(
        &self,
        id: ProductionBatchId,
        input: UpdateProductionBatch,
    ) -> Result<ProductionBatch> {
        super::block_on(self.update_async(id, input))
    }

    fn list(&self, filter: ProductionBatchFilter) -> Result<Vec<ProductionBatch>> {
        super::block_on(self.list_async(filter))
    }

    fn delete(&self, id: ProductionBatchId) -> Result<()> {
        super::block_on(self.delete_async(id))
    }

    fn add_work_orders(
        &self,
        id: ProductionBatchId,
        work_order_ids: Vec<Uuid>,
    ) -> Result<ProductionBatch> {
        super::block_on(self.add_work_orders_async(id, work_order_ids))
    }

    fn remove_work_order(
        &self,
        id: ProductionBatchId,
        work_order_id: Uuid,
    ) -> Result<ProductionBatch> {
        super::block_on(self.remove_work_order_async(id, work_order_id))
    }
}
