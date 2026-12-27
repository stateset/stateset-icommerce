//! PostgreSQL implementation for fulfillment (pick/pack/ship) management

use super::{block_on, map_db_error};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::postgres::PgPool;
use sqlx::{FromRow, Postgres, QueryBuilder};
use stateset_core::{
    AddCarton, AddCartonItem, BatchResult, Carton, CartonItem, CommerceError, CompletePick,
    CompleteShip, CreatePackTask, CreatePickTask, CreateShipTask, CreateWave, FulfillmentId,
    FulfillmentRepository, OrderId, PackStatus, PackTask, PackTaskFilter, PackageType, PickStatus,
    PickTask, PickTaskFilter, Result, ShipStatus, ShipTask, ShipTaskFilter, Wave, WaveFilter,
    WaveStatus, generate_carton_number, generate_wave_number, validate_batch_size,
};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PgFulfillmentRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct WaveRow {
    id: Uuid,
    wave_number: String,
    warehouse_id: i32,
    status: String,
    order_count: i32,
    pick_count: i32,
    completed_pick_count: i32,
    priority: i32,
    started_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
    notes: Option<String>,
    created_by: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct PickRow {
    id: Uuid,
    wave_id: Option<Uuid>,
    order_id: Uuid,
    order_item_id: Uuid,
    warehouse_id: i32,
    status: String,
    sku: String,
    product_name: Option<String>,
    source_location_id: i32,
    source_location_code: Option<String>,
    quantity_requested: Decimal,
    quantity_picked: Decimal,
    quantity_short: Decimal,
    lot_id: Option<Uuid>,
    serial_number: Option<String>,
    assigned_to: Option<String>,
    priority: i32,
    pick_sequence: i32,
    started_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct PackRow {
    id: Uuid,
    order_id: Uuid,
    shipment_id: Option<Uuid>,
    status: String,
    carton_count: i32,
    total_weight_kg: Option<Decimal>,
    assigned_to: Option<String>,
    packing_station: Option<String>,
    started_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct CartonRow {
    id: Uuid,
    pack_task_id: Uuid,
    carton_number: String,
    package_type: String,
    weight_kg: Option<Decimal>,
    length_cm: Option<Decimal>,
    width_cm: Option<Decimal>,
    height_cm: Option<Decimal>,
    tracking_number: Option<String>,
    label_printed: bool,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct CartonItemRow {
    id: Uuid,
    carton_id: Uuid,
    sku: String,
    quantity: Decimal,
    lot_id: Option<Uuid>,
    serial_number: Option<String>,
}

#[derive(FromRow)]
struct ShipRow {
    id: Uuid,
    order_id: Uuid,
    shipment_id: Uuid,
    pack_task_id: Uuid,
    status: String,
    carrier: Option<String>,
    service_level: Option<String>,
    tracking_number: Option<String>,
    label_url: Option<String>,
    shipping_cost: Option<Decimal>,
    assigned_to: Option<String>,
    shipped_at: Option<DateTime<Utc>>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl PgFulfillmentRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Finish a status-guarded transition inside its transaction.
    ///
    /// A 0-row UPDATE means the guard rejected the write: the row is either gone
    /// (`NotFound`) or in a status the transition does not allow (`Conflict`,
    /// naming the status). Otherwise the row is read back inside the same
    /// transaction. `table` and `entity` are always in-crate literals, never
    /// caller input.
    #[allow(clippy::too_many_arguments)]
    async fn transition_result_tx<T, R>(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        changed: u64,
        table: &str,
        entity: &str,
        id: Uuid,
        action: &str,
        map: impl FnOnce(R) -> Result<T>,
        build_fact: impl FnOnce(&T) -> (&'static str, &'static str, serde_json::Value),
    ) -> Result<T>
    where
        R: for<'r> FromRow<'r, sqlx::postgres::PgRow> + Send + Unpin,
    {
        if changed == 0 {
            let current: Option<String> =
                sqlx::query_scalar(&format!("SELECT status FROM {table} WHERE id = $1"))
                    .bind(id)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
            return Err(current.map_or(CommerceError::NotFound, |status| {
                CommerceError::Conflict(format!(
                    "cannot {action} {entity} {id}: status is {status}"
                ))
            }));
        }

        let row = sqlx::query_as::<_, R>(&format!("SELECT * FROM {table} WHERE id = $1"))
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or(CommerceError::NotFound)?;
        let value = map(row)?;
        let (event_type, aggregate_type, payload) = build_fact(&value);
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type,
                aggregate_type,
                aggregate_id: &id_str,
                payload,
            },
        )
        .await?;
        Ok(value)
    }

    /// Guard that a pack task is still open for carton changes.
    ///
    /// Cartons may only be added while the pack task is in one of
    /// `Pending`/`ReadyToPack`/`Assigned`/`InProgress`; adding one to a
    /// `Completed` or `Cancelled` pack task inflates `pack_tasks.carton_count`
    /// for a sealed shipment.
    async fn ensure_pack_open(
        conn: &mut sqlx::PgConnection,
        pack_task_id: Uuid,
        action: &str,
    ) -> Result<()> {
        let status: Option<String> =
            sqlx::query_scalar("SELECT status FROM pack_tasks WHERE id = $1 FOR UPDATE")
                .bind(pack_task_id)
                .fetch_optional(conn)
                .await
                .map_err(map_db_error)?;
        match status {
            None => Err(CommerceError::NotFound),
            Some(status) if matches!(status.as_str(), "completed" | "cancelled") => {
                Err(CommerceError::Conflict(format!(
                    "cannot {action} pack task {pack_task_id}: status is {status}"
                )))
            }
            Some(_) => Ok(()),
        }
    }

    fn row_to_wave(row: WaveRow) -> Result<Wave> {
        let status: WaveStatus = row.status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid wave.status '{}': {}", row.status, e))
        })?;

        Ok(Wave {
            id: row.id.into(),
            wave_number: row.wave_number,
            warehouse_id: row.warehouse_id,
            status,
            order_count: row.order_count,
            pick_count: row.pick_count,
            completed_pick_count: row.completed_pick_count,
            priority: row.priority,
            started_at: row.started_at,
            completed_at: row.completed_at,
            notes: row.notes,
            created_by: row.created_by,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    fn row_to_pick(row: PickRow) -> Result<PickTask> {
        let status: PickStatus = row.status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid pick_task.status '{}': {}",
                row.status, e
            ))
        })?;

        Ok(PickTask {
            id: row.id,
            wave_id: row.wave_id.map(Into::into),
            order_id: row.order_id.into(),
            order_item_id: row.order_item_id.into(),
            warehouse_id: row.warehouse_id,
            status,
            sku: row.sku,
            product_name: row.product_name,
            source_location_id: row.source_location_id,
            source_location_code: row.source_location_code,
            quantity_requested: row.quantity_requested,
            quantity_picked: row.quantity_picked,
            quantity_short: row.quantity_short,
            lot_id: row.lot_id,
            serial_number: row.serial_number,
            assigned_to: row.assigned_to,
            priority: row.priority,
            pick_sequence: row.pick_sequence,
            started_at: row.started_at,
            completed_at: row.completed_at,
            notes: row.notes,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    fn row_to_pack(row: PackRow) -> Result<PackTask> {
        let status: PackStatus = row.status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid pack_task.status '{}': {}",
                row.status, e
            ))
        })?;

        Ok(PackTask {
            id: row.id,
            order_id: row.order_id.into(),
            shipment_id: row.shipment_id.map(Into::into),
            status,
            carton_count: row.carton_count,
            total_weight_kg: row.total_weight_kg,
            assigned_to: row.assigned_to,
            packing_station: row.packing_station,
            started_at: row.started_at,
            completed_at: row.completed_at,
            notes: row.notes,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    fn row_to_carton(row: CartonRow) -> Result<Carton> {
        let package_type: PackageType = row.package_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid carton.package_type '{}': {}",
                row.package_type, e
            ))
        })?;

        Ok(Carton {
            id: row.id,
            pack_task_id: row.pack_task_id,
            carton_number: row.carton_number,
            package_type,
            weight_kg: row.weight_kg,
            length_cm: row.length_cm,
            width_cm: row.width_cm,
            height_cm: row.height_cm,
            tracking_number: row.tracking_number,
            label_printed: row.label_printed,
            created_at: row.created_at,
        })
    }

    fn row_to_carton_item(row: CartonItemRow) -> CartonItem {
        CartonItem {
            id: row.id,
            carton_id: row.carton_id,
            sku: row.sku,
            quantity: row.quantity,
            lot_id: row.lot_id,
            serial_number: row.serial_number,
        }
    }

    fn row_to_ship(row: ShipRow) -> Result<ShipTask> {
        let status: ShipStatus = row.status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid ship_task.status '{}': {}",
                row.status, e
            ))
        })?;

        Ok(ShipTask {
            id: row.id,
            order_id: row.order_id.into(),
            shipment_id: row.shipment_id.into(),
            pack_task_id: row.pack_task_id,
            status,
            carrier: row.carrier,
            service_level: row.service_level,
            tracking_number: row.tracking_number,
            label_url: row.label_url,
            shipping_cost: row.shipping_cost,
            assigned_to: row.assigned_to,
            shipped_at: row.shipped_at,
            notes: row.notes,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }

    pub async fn create_wave_async(&self, input: CreateWave) -> Result<Wave> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::create_wave_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn create_wave_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: CreateWave,
    ) -> Result<Wave> {
        let now = Utc::now();
        let id = Uuid::new_v4();
        let wave_number = generate_wave_number();
        let order_count = input.order_ids.len() as i32;

        // Every order on the wave must exist; `wave_orders` has no FK to
        // `orders`, so an unknown id would otherwise be accepted and counted.
        // Checked before the header write so nothing lands (the early return
        // drops the transaction, which rolls it back).
        for order_id in &input.order_ids {
            let exists: Option<i32> = sqlx::query_scalar("SELECT 1 FROM orders WHERE id = $1")
                .bind(order_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            if exists.is_none() {
                return Err(CommerceError::OrderNotFound(order_id.into_uuid()));
            }
        }

        sqlx::query(
            r#"
            INSERT INTO waves (id, wave_number, warehouse_id, status, order_count, priority, notes, created_by, created_at, updated_at)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$9)
            "#,
        )
        .bind(id)
        .bind(&wave_number)
        .bind(input.warehouse_id)
        .bind(WaveStatus::Draft.to_string())
        .bind(order_count)
        .bind(input.priority.unwrap_or(0))
        .bind(&input.notes)
        .bind(&input.created_by)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        for order_id in &input.order_ids {
            sqlx::query("INSERT INTO wave_orders (wave_id, order_id) VALUES ($1,$2)")
                .bind(id)
                .bind(order_id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        }

        let row = sqlx::query_as::<_, WaveRow>("SELECT * FROM waves WHERE id = $1")
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or_else(|| CommerceError::DatabaseError("Failed to create wave".into()))?;
        let wave = Self::row_to_wave(row)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "wave.created",
                aggregate_type: "wave",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "wave_id": &id_str,
                    "wave_number": &wave.wave_number,
                    "warehouse_id": wave.warehouse_id,
                    "status": wave.status.to_string(),
                    "order_count": wave.order_count,
                    "priority": wave.priority,
                }),
            },
        )
        .await?;

        Ok(wave)
    }

    pub async fn get_wave_async(&self, id: Uuid) -> Result<Option<Wave>> {
        let row = sqlx::query_as::<_, WaveRow>("SELECT * FROM waves WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_wave).transpose()
    }

    pub async fn get_wave_by_number_async(&self, number: &str) -> Result<Option<Wave>> {
        let row = sqlx::query_as::<_, WaveRow>("SELECT * FROM waves WHERE wave_number = $1")
            .bind(number)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_wave).transpose()
    }

    pub async fn list_waves_async(&self, filter: WaveFilter) -> Result<Vec<Wave>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM waves WHERE 1=1");

        if let Some(warehouse_id) = filter.warehouse_id {
            builder.push(" AND warehouse_id = ").push_bind(warehouse_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND created_at >= ").push_bind(from_date);
        }
        if let Some(to_date) = filter.to_date {
            builder.push(" AND created_at <= ").push_bind(to_date);
        }

        builder.push(" ORDER BY created_at DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<WaveRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_wave).collect::<Result<Vec<_>>>()
    }

    /// Release a wave for picking.
    ///
    /// Legal only from [`WaveStatus::Draft`]; the guard used to be a silent
    /// `AND status = 'draft'` that reported success (returning the untouched
    /// wave) when it matched nothing.
    pub async fn release_wave_async(&self, id: Uuid) -> Result<Wave> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::release_wave_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn release_wave_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<Wave> {
        let now = Utc::now();

        let changed = sqlx::query(
            "UPDATE waves SET status = $1, started_at = $2 WHERE id = $3 AND status = 'draft'",
        )
        .bind(WaveStatus::Released.to_string())
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "waves",
            "wave",
            id,
            "release",
            Self::row_to_wave,
            |wave| {
                (
                    "wave.released",
                    "wave",
                    serde_json::json!({
                        "wave_id": wave.id.to_string(),
                        "wave_number": &wave.wave_number,
                        "warehouse_id": wave.warehouse_id,
                        "status": wave.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    /// Complete a wave.
    ///
    /// Legal only from [`WaveStatus::Released`] or [`WaveStatus::InProgress`]:
    /// a `Draft` wave was never on the floor, and a `Cancelled` or already
    /// `Completed` wave is terminal. Completing a cancelled wave used to
    /// succeed, resurrecting it with counters that describe nothing.
    ///
    /// A wave also cannot complete while any of its picks is still open
    /// (`pending`/`assigned`/`in_progress`): the predicate is computed from the
    /// `pick_tasks` table rather than the `pick_count` counter so waves created
    /// before the counter was maintained are judged correctly.
    pub async fn complete_wave_async(&self, id: Uuid) -> Result<Wave> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::complete_wave_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn complete_wave_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<Wave> {
        let now = Utc::now();

        let changed = sqlx::query(
            "UPDATE waves SET status = $1, completed_at = $2
             WHERE id = $3 AND status IN ('released', 'in_progress')
               AND NOT EXISTS (
                   SELECT 1 FROM pick_tasks
                   WHERE wave_id = waves.id
                     AND status IN ('pending', 'assigned', 'in_progress'))",
        )
        .bind(WaveStatus::Completed.to_string())
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        if changed == 0 {
            let (open,): (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM pick_tasks WHERE wave_id = $1
                 AND status IN ('pending', 'assigned', 'in_progress')",
            )
            .bind(id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            let status: Option<String> =
                sqlx::query_scalar("SELECT status FROM waves WHERE id = $1")
                    .bind(id)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
            if open > 0 && matches!(status.as_deref(), Some("released" | "in_progress")) {
                return Err(CommerceError::ValidationError(format!(
                    "cannot complete wave {id}: {open} pick task(s) still open"
                )));
            }
        }

        Self::transition_result_tx(
            tx,
            changed,
            "waves",
            "wave",
            id,
            "complete",
            Self::row_to_wave,
            |wave| {
                (
                    "wave.completed",
                    "wave",
                    serde_json::json!({
                        "wave_id": wave.id.to_string(),
                        "wave_number": &wave.wave_number,
                        "warehouse_id": wave.warehouse_id,
                        "status": wave.status.to_string(),
                        "pick_count": wave.pick_count,
                        "completed_pick_count": wave.completed_pick_count,
                    }),
                )
            },
        )
        .await
    }

    /// Cancel a wave.
    ///
    /// Legal from [`WaveStatus::Draft`], [`WaveStatus::Released`] or
    /// [`WaveStatus::InProgress`]; a `Completed` wave's picks are already folded
    /// into its counters and a `Cancelled` one is terminal.
    pub async fn cancel_wave_async(&self, id: Uuid) -> Result<Wave> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::cancel_wave_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn cancel_wave_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<Wave> {
        let changed = sqlx::query(
            "UPDATE waves SET status = $1
             WHERE id = $2 AND status IN ('draft', 'released', 'in_progress')",
        )
        .bind(WaveStatus::Cancelled.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "waves",
            "wave",
            id,
            "cancel",
            Self::row_to_wave,
            |wave| {
                (
                    "wave.cancelled",
                    "wave",
                    serde_json::json!({
                        "wave_id": wave.id.to_string(),
                        "wave_number": &wave.wave_number,
                        "warehouse_id": wave.warehouse_id,
                        "status": wave.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn get_wave_orders_async(&self, wave_id: Uuid) -> Result<Vec<Uuid>> {
        let rows =
            sqlx::query_as::<_, (Uuid,)>("SELECT order_id FROM wave_orders WHERE wave_id = $1")
                .bind(wave_id)
                .fetch_all(&self.pool)
                .await
                .map_err(map_db_error)?;

        Ok(rows.into_iter().map(|row| row.0).collect())
    }

    /// Count waves matching `filter` (same filters as `list_waves_async`).
    pub async fn count_waves_async(&self, filter: WaveFilter) -> Result<u64> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM waves WHERE 1=1");

        if let Some(warehouse_id) = filter.warehouse_id {
            builder.push(" AND warehouse_id = ").push_bind(warehouse_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND created_at >= ").push_bind(from_date);
        }
        if let Some(to_date) = filter.to_date {
            builder.push(" AND created_at <= ").push_bind(to_date);
        }

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    /// Insert one pick task on `conn` and read it back.
    ///
    /// Shared by `create_pick_async` and `create_picks_for_order_async` so a
    /// multi-line order's picks are created by the same statement in one
    /// transaction.
    async fn in_flight_pick_quantity_on(
        conn: &mut sqlx::PgConnection,
        order_item_id: Uuid,
    ) -> Result<Decimal> {
        let rows: Vec<(String, Decimal, Decimal, Decimal)> = sqlx::query_as(
            "SELECT p.status, p.quantity_requested, p.quantity_picked, COALESCE(c.quantity_shipped, 0)
             FROM pick_tasks p
             LEFT JOIN pick_stock_custody c ON c.pick_id = p.id
             WHERE p.order_item_id = $1 AND p.status != 'cancelled'",
        )
        .bind(order_item_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(map_db_error)?;
        let mut total = Decimal::ZERO;
        for (status, requested, picked, shipped) in rows {
            if matches!(status.as_str(), "completed" | "short") {
                total += (picked - shipped).max(Decimal::ZERO);
            } else {
                total += requested;
            }
        }
        Ok(total)
    }

    async fn insert_pick_on(
        conn: &mut sqlx::PgConnection,
        input: &CreatePickTask,
    ) -> Result<PickTask> {
        if input.quantity_requested <= Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "Pick requested quantity must be greater than zero".into(),
            ));
        }
        let order_line: Option<(Uuid, String, i32, i32)> = sqlx::query_as(
            "SELECT order_id, sku, quantity, shipped_quantity FROM order_items WHERE id = $1 FOR UPDATE",
        )
        .bind(input.order_item_id.into_uuid())
        .fetch_optional(&mut *conn)
        .await
        .map_err(map_db_error)?;
        if let Some((line_order_id, line_sku, ordered, shipped)) = order_line {
            if line_order_id != input.order_id.into_uuid() {
                return Err(CommerceError::ValidationError(format!(
                    "Order item {} does not belong to order {}",
                    input.order_item_id, input.order_id
                )));
            }
            if line_sku != input.sku {
                return Err(CommerceError::ValidationError(format!(
                    "Pick SKU '{}' does not match order item SKU '{line_sku}'",
                    input.sku
                )));
            }
            let in_flight =
                Self::in_flight_pick_quantity_on(conn, input.order_item_id.into_uuid()).await?;
            let remaining =
                (Decimal::from(ordered) - Decimal::from(shipped) - in_flight).max(Decimal::ZERO);
            if input.quantity_requested > remaining {
                return Err(CommerceError::ValidationError(format!(
                    "Pick quantity {} exceeds remaining unpicked/unshipped quantity {remaining} for order item {}",
                    input.quantity_requested, input.order_item_id
                )));
            }
        }
        super::stock_guard::ensure_pick_location(
            conn,
            input.warehouse_id,
            input.source_location_id,
        )
        .await?;
        super::stock_guard::ensure_sellable(
            conn,
            &input.sku,
            input.lot_id,
            input.serial_number.as_deref(),
            Some(input.source_location_id),
        )
        .await?;
        let now = Utc::now();
        let id = Uuid::new_v4();

        // Count the pick on its wave. A wave that is already completed or
        // cancelled cannot take new picks: they would never be reflected in
        // its counters and `complete_wave` could no longer reconcile them.
        if let Some(wave_id) = input.wave_id {
            let changed = sqlx::query(
                "UPDATE waves SET pick_count = pick_count + 1
                 WHERE id = $1 AND status IN ('draft', 'released', 'in_progress')",
            )
            .bind(wave_id)
            .execute(&mut *conn)
            .await
            .map_err(map_db_error)?
            .rows_affected();
            if changed == 0 {
                let current: Option<String> =
                    sqlx::query_scalar("SELECT status FROM waves WHERE id = $1")
                        .bind(wave_id)
                        .fetch_optional(&mut *conn)
                        .await
                        .map_err(map_db_error)?;
                return Err(current.map_or(CommerceError::NotFound, |status| {
                    CommerceError::Conflict(format!(
                        "cannot add a pick to wave {wave_id}: status is {status}"
                    ))
                }));
            }
        }

        sqlx::query(
            r#"
            INSERT INTO pick_tasks (
                id, wave_id, order_id, order_item_id, warehouse_id, status, sku, product_name,
                source_location_id, quantity_requested, lot_id, serial_number, priority, notes, created_at, updated_at
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$15)
            "#,
        )
        .bind(id)
        .bind(input.wave_id)
        .bind(input.order_id)
        .bind(input.order_item_id)
        .bind(input.warehouse_id)
        .bind(PickStatus::Pending.to_string())
        .bind(&input.sku)
        .bind(&input.product_name)
        .bind(input.source_location_id)
        .bind(input.quantity_requested)
        .bind(input.lot_id)
        .bind(&input.serial_number)
        .bind(input.priority.unwrap_or(0))
        .bind(&input.notes)
        .bind(now)
        .execute(&mut *conn)
        .await
        .map_err(map_db_error)?;

        let row = sqlx::query_as::<_, PickRow>("SELECT * FROM pick_tasks WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(map_db_error)?
            .ok_or_else(|| CommerceError::DatabaseError("Failed to create pick".into()))?;

        let pick = Self::row_to_pick(row)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            conn,
            crate::kernel_outbox::RecordedFact {
                event_type: "pick_task.created",
                aggregate_type: "pick_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pick_task_id": &id_str,
                    "wave_id": pick.wave_id.map(|w| w.to_string()),
                    "order_id": pick.order_id.to_string(),
                    "order_item_id": pick.order_item_id.to_string(),
                    "warehouse_id": pick.warehouse_id,
                    "sku": &pick.sku,
                    "source_location_id": pick.source_location_id,
                    "quantity_requested": pick.quantity_requested.to_string(),
                    "status": pick.status.to_string(),
                }),
            },
        )
        .await?;
        Ok(pick)
    }

    /// Create a pick task. The insert and the wave counter bump are one
    /// transaction.
    pub async fn create_pick_async(&self, input: CreatePickTask) -> Result<PickTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let pick = Self::create_pick_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(pick)
    }

    pub(super) async fn create_pick_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: CreatePickTask,
    ) -> Result<PickTask> {
        Self::insert_pick_on(tx.as_mut(), &input).await
    }

    pub async fn get_pick_async(&self, id: Uuid) -> Result<Option<PickTask>> {
        let row = sqlx::query_as::<_, PickRow>("SELECT * FROM pick_tasks WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_pick).transpose()
    }

    pub async fn list_picks_async(&self, filter: PickTaskFilter) -> Result<Vec<PickTask>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM pick_tasks WHERE 1=1");

        if let Some(warehouse_id) = filter.warehouse_id {
            builder.push(" AND warehouse_id = ").push_bind(warehouse_id);
        }
        if let Some(wave_id) = filter.wave_id {
            builder.push(" AND wave_id = ").push_bind(wave_id);
        }
        if let Some(order_id) = filter.order_id {
            builder.push(" AND order_id = ").push_bind(order_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(assigned_to) = filter.assigned_to {
            builder.push(" AND assigned_to = ").push_bind(assigned_to);
        }

        builder.push(" ORDER BY created_at DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<PickRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_pick).collect::<Result<Vec<_>>>()
    }

    /// Assign (or re-assign) a pick task to a worker.
    ///
    /// Legal from [`PickStatus::Pending`] or [`PickStatus::Assigned`]. It is
    /// refused once the pick has started or finished: the UPDATE also writes
    /// `status = 'assigned'`, so assigning a started pick would rewind it and
    /// assigning a finished one would resurrect it (and a later completion would
    /// double-count it into the wave).
    pub async fn assign_pick_async(&self, id: Uuid, assigned_to: &str) -> Result<PickTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::assign_pick_tx(&mut tx, id, assigned_to).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn assign_pick_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
        assigned_to: &str,
    ) -> Result<PickTask> {
        let changed = sqlx::query(
            "UPDATE pick_tasks SET assigned_to = $1, status = $2
             WHERE id = $3 AND status IN ('pending', 'assigned')",
        )
        .bind(assigned_to)
        .bind(PickStatus::Assigned.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "pick_tasks",
            "pick task",
            id,
            "assign",
            Self::row_to_pick,
            |pick| {
                (
                    "pick_task.assigned",
                    "pick_task",
                    serde_json::json!({
                        "pick_task_id": pick.id.to_string(),
                        "wave_id": pick.wave_id.map(|w| w.to_string()),
                        "order_id": pick.order_id.to_string(),
                        "warehouse_id": pick.warehouse_id,
                        "status": pick.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    /// Start a pick task.
    ///
    /// Legal from [`PickStatus::Pending`] or [`PickStatus::Assigned`]. Starting
    /// an already-started pick would reset `started_at` (destroying the pick's
    /// measured duration); starting a finished or cancelled one is refused.
    pub async fn start_pick_async(&self, id: Uuid) -> Result<PickTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::start_pick_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn start_pick_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<PickTask> {
        let now = Utc::now();

        let changed = sqlx::query(
            "UPDATE pick_tasks SET status = $1, started_at = $2
             WHERE id = $3 AND status IN ('pending', 'assigned')",
        )
        .bind(PickStatus::InProgress.to_string())
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "pick_tasks",
            "pick task",
            id,
            "start",
            Self::row_to_pick,
            |pick| {
                (
                    "pick_task.started",
                    "pick_task",
                    serde_json::json!({
                        "pick_task_id": pick.id.to_string(),
                        "wave_id": pick.wave_id.map(|w| w.to_string()),
                        "order_id": pick.order_id.to_string(),
                        "warehouse_id": pick.warehouse_id,
                        "status": pick.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    /// Complete a pick task and take the picked units off the shelf.
    ///
    /// **Stock effect** (mirrors the SQLite backend): `quantity_picked` leaves
    /// the source location's on-hand and becomes `allocated` at warehouse
    /// level — on the cart, committed to the order, still in the building. The
    /// matching ship task releases exactly that allocation. The "already
    /// finalized" guard returns early, so completing twice never moves stock
    /// twice.
    pub async fn complete_pick_async(&self, input: CompletePick) -> Result<PickTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let pick = Self::complete_pick_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(pick)
    }

    pub(super) async fn complete_pick_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: CompletePick,
    ) -> Result<PickTask> {
        let now = Utc::now();
        let short_qty = input.quantity_short.unwrap_or(Decimal::ZERO);
        let status =
            if short_qty > Decimal::ZERO { PickStatus::Short } else { PickStatus::Completed };

        let (status_str, requested): (String, Decimal) = sqlx::query_as(
            "SELECT status, quantity_requested FROM pick_tasks WHERE id = $1 FOR UPDATE",
        )
        .bind(input.pick_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        let current_status: PickStatus = status_str.parse().map_err(|_| {
            CommerceError::DatabaseError(format!("Invalid pick status '{status_str}'"))
        })?;

        if matches!(current_status, PickStatus::Completed | PickStatus::Short) {
            let row = sqlx::query_as::<_, PickRow>("SELECT * FROM pick_tasks WHERE id = $1")
                .bind(input.pick_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            return Self::row_to_pick(row);
        }
        if current_status == PickStatus::Cancelled {
            return Err(CommerceError::ValidationError(
                "Cannot complete a cancelled pick task".into(),
            ));
        }
        if input.quantity_picked < Decimal::ZERO
            || short_qty < Decimal::ZERO
            || input.quantity_picked > requested
            || short_qty > requested - input.quantity_picked
        {
            return Err(CommerceError::ValidationError(format!(
                "Picked and short quantities must be nonnegative and total at most {} for pick task {}",
                requested, input.pick_id
            )));
        }

        let (sku, lot, serial, location, warehouse): (String, Option<Uuid>, Option<String>, i32, i32) =
            sqlx::query_as("SELECT sku, lot_id, serial_number, source_location_id, warehouse_id FROM pick_tasks WHERE id = $1")
                .bind(input.pick_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        super::stock_guard::ensure_pick_location(tx.as_mut(), warehouse, location).await?;
        super::stock_guard::ensure_sellable(
            tx.as_mut(),
            &sku,
            input.lot_id.or(lot),
            input.serial_number.as_deref().or(serial.as_deref()),
            Some(location),
        )
        .await?;

        sqlx::query(
            r#"
            UPDATE pick_tasks SET
                status = $1,
                quantity_picked = $2,
                quantity_short = $3,
                lot_id = COALESCE($4, lot_id),
                serial_number = COALESCE($5, serial_number),
                completed_at = $6
            WHERE id = $7
            "#,
        )
        .bind(status.to_string())
        .bind(input.quantity_picked)
        .bind(short_qty)
        .bind(input.lot_id)
        .bind(&input.serial_number)
        .bind(now)
        .bind(input.pick_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let wave_id: Option<Uuid> =
            sqlx::query_scalar("SELECT wave_id FROM pick_tasks WHERE id = $1")
                .bind(input.pick_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        if let Some(wave_id) = wave_id {
            sqlx::query(
                "UPDATE waves SET completed_pick_count = completed_pick_count + 1 WHERE id = $1",
            )
            .bind(wave_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }

        let picked = sqlx::query_as::<_, PickRow>("SELECT * FROM pick_tasks WHERE id = $1")
            .bind(input.pick_id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let pick = Self::row_to_pick(picked)?;
        super::stock_custody::pick(tx, &pick, now).await?;
        let pick_id_str = pick.id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "pick_task.completed",
                aggregate_type: "pick_task",
                aggregate_id: &pick_id_str,
                payload: serde_json::json!({
                    "pick_task_id": &pick_id_str,
                    "wave_id": pick.wave_id.map(|w| w.to_string()),
                    "order_id": pick.order_id.to_string(),
                    "warehouse_id": pick.warehouse_id,
                    "sku": &pick.sku,
                    "source_location_id": pick.source_location_id,
                    "quantity_requested": pick.quantity_requested.to_string(),
                    "quantity_picked": pick.quantity_picked.to_string(),
                    "quantity_short": pick.quantity_short.to_string(),
                    "status": pick.status.to_string(),
                }),
            },
        )
        .await?;

        Ok(pick)
    }

    pub async fn report_short_async(
        &self,
        id: Uuid,
        short_qty: Decimal,
        reason: &str,
    ) -> Result<PickTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let pick = Self::report_short_tx(&mut tx, id, short_qty, reason).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(pick)
    }

    pub(super) async fn report_short_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
        short_qty: Decimal,
        reason: &str,
    ) -> Result<PickTask> {
        let now = Utc::now();

        let (status, requested, picked): (String, Decimal, Decimal) = sqlx::query_as(
            "SELECT status, quantity_requested, quantity_picked FROM pick_tasks WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        if !matches!(status.as_str(), "pending" | "assigned" | "in_progress") {
            return Self::transition_result_tx(
                tx,
                0,
                "pick_tasks",
                "pick task",
                id,
                "report a shortage on",
                Self::row_to_pick,
                |_| ("pick_task.short_reported", "pick_task", serde_json::Value::Null),
            )
            .await;
        }
        if short_qty < Decimal::ZERO
            || picked < Decimal::ZERO
            || picked > requested
            || short_qty > requested - picked
        {
            return Err(CommerceError::ValidationError(
                "Short quantity must be nonnegative and fit the unpicked request".into(),
            ));
        }

        let changed = sqlx::query(
            "UPDATE pick_tasks SET status = $1, quantity_short = $2, notes = $3, completed_at = $4
             WHERE id = $5 AND status IN ('pending', 'assigned', 'in_progress')",
        )
        .bind(PickStatus::Short.to_string())
        .bind(short_qty)
        .bind(reason)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        if changed > 0 {
            let wave_id: Option<Uuid> =
                sqlx::query_scalar("SELECT wave_id FROM pick_tasks WHERE id = $1")
                    .bind(id)
                    .fetch_one(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
            if let Some(wave_id) = wave_id {
                sqlx::query(
                    "UPDATE waves SET completed_pick_count = completed_pick_count + 1 WHERE id = $1",
                )
                .bind(wave_id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            }
        }

        Self::transition_result_tx(
            tx,
            changed,
            "pick_tasks",
            "pick task",
            id,
            "report a shortage on",
            Self::row_to_pick,
            |pick| {
                (
                    "pick_task.short_reported",
                    "pick_task",
                    serde_json::json!({
                        "pick_task_id": pick.id.to_string(),
                        "wave_id": pick.wave_id.map(|w| w.to_string()),
                        "order_id": pick.order_id.to_string(),
                        "warehouse_id": pick.warehouse_id,
                        "sku": &pick.sku,
                        "quantity_short": pick.quantity_short.to_string(),
                        "status": pick.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    /// Cancel a pick task.
    ///
    /// Legal from `Pending`/`Assigned`/`InProgress` only. Cancelling a finished
    /// pick (`Completed`/`Short`) used to succeed while leaving the wave's
    /// `completed_pick_count` counting a pick that no longer claims to have
    /// happened, so the wave's counters stopped describing reality.
    pub async fn cancel_pick_async(&self, id: Uuid) -> Result<PickTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::cancel_pick_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn cancel_pick_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<PickTask> {
        let changed = sqlx::query(
            "UPDATE pick_tasks SET status = $1
             WHERE id = $2 AND status IN ('pending', 'assigned', 'in_progress')",
        )
        .bind(PickStatus::Cancelled.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        // A cancelled pick no longer counts toward the wave's workload.
        if changed > 0 {
            sqlx::query(
                "UPDATE waves SET pick_count = GREATEST(pick_count - 1, 0)
                 WHERE id = (SELECT wave_id FROM pick_tasks WHERE id = $1)",
            )
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }

        Self::transition_result_tx(
            tx,
            changed,
            "pick_tasks",
            "pick task",
            id,
            "cancel",
            Self::row_to_pick,
            |pick| {
                (
                    "pick_task.cancelled",
                    "pick_task",
                    serde_json::json!({
                        "pick_task_id": pick.id.to_string(),
                        "wave_id": pick.wave_id.map(|w| w.to_string()),
                        "order_id": pick.order_id.to_string(),
                        "warehouse_id": pick.warehouse_id,
                        "status": pick.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn get_picks_for_order_async(&self, order_id: Uuid) -> Result<Vec<PickTask>> {
        self.list_picks_async(PickTaskFilter {
            order_id: Some(order_id.into()),
            ..Default::default()
        })
        .await
    }

    pub async fn get_picks_for_wave_async(&self, wave_id: Uuid) -> Result<Vec<PickTask>> {
        self.list_picks_async(PickTaskFilter {
            wave_id: Some(wave_id.into()),
            ..Default::default()
        })
        .await
    }

    /// Count pick tasks matching `filter` (same filters as `list_picks_async`).
    pub async fn count_picks_async(&self, filter: PickTaskFilter) -> Result<u64> {
        let mut builder =
            QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM pick_tasks WHERE 1=1");

        if let Some(warehouse_id) = filter.warehouse_id {
            builder.push(" AND warehouse_id = ").push_bind(warehouse_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(wave_id) = filter.wave_id {
            builder.push(" AND wave_id = ").push_bind(wave_id);
        }
        if let Some(order_id) = filter.order_id {
            builder.push(" AND order_id = ").push_bind(order_id);
        }
        if let Some(assigned_to) = filter.assigned_to {
            builder.push(" AND assigned_to = ").push_bind(assigned_to);
        }

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    pub async fn create_pack_async(&self, input: CreatePackTask) -> Result<PackTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let pack = Self::create_pack_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(pack)
    }

    pub(super) async fn create_pack_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: CreatePackTask,
    ) -> Result<PackTask> {
        let now = Utc::now();
        let id = Uuid::new_v4();

        sqlx::query(
            "INSERT INTO pack_tasks (id, order_id, status, notes, created_at, updated_at) VALUES ($1,$2,$3,$4,$5,$5)",
        )
        .bind(id)
        .bind(input.order_id)
        .bind(PackStatus::Pending.to_string())
        .bind(&input.notes)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let row = sqlx::query_as::<_, PackRow>("SELECT * FROM pack_tasks WHERE id = $1")
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or_else(|| CommerceError::DatabaseError("Failed to create pack".into()))?;
        let pack = Self::row_to_pack(row)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "pack_task.created",
                aggregate_type: "pack_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pack_task_id": &id_str,
                    "order_id": pack.order_id.to_string(),
                    "status": pack.status.to_string(),
                }),
            },
        )
        .await?;

        Ok(pack)
    }

    pub async fn get_pack_async(&self, id: Uuid) -> Result<Option<PackTask>> {
        let row = sqlx::query_as::<_, PackRow>("SELECT * FROM pack_tasks WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_pack).transpose()
    }

    pub async fn list_packs_async(&self, filter: PackTaskFilter) -> Result<Vec<PackTask>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM pack_tasks WHERE 1=1");

        if let Some(order_id) = filter.order_id {
            builder.push(" AND order_id = ").push_bind(order_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(assigned_to) = filter.assigned_to {
            builder.push(" AND assigned_to = ").push_bind(assigned_to);
        }

        builder.push(" ORDER BY created_at DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<PackRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_pack).collect::<Result<Vec<_>>>()
    }

    /// Assign (or re-assign) a pack task to a packer.
    ///
    /// Legal from `Pending`/`ReadyToPack`/`Assigned`.
    pub async fn assign_pack_async(&self, id: Uuid, assigned_to: &str) -> Result<PackTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let pack = Self::assign_pack_tx(&mut tx, id, assigned_to).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(pack)
    }

    pub(super) async fn assign_pack_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
        assigned_to: &str,
    ) -> Result<PackTask> {
        let changed = sqlx::query(
            "UPDATE pack_tasks SET assigned_to = $1, status = $2
             WHERE id = $3 AND status IN ('pending', 'ready_to_pack', 'assigned')",
        )
        .bind(assigned_to)
        .bind(PackStatus::Assigned.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "pack_tasks",
            "pack task",
            id,
            "assign",
            Self::row_to_pack,
            |pack| {
                (
                    "pack_task.assigned",
                    "pack_task",
                    serde_json::json!({
                        "pack_task_id": pack.id.to_string(),
                        "order_id": pack.order_id.to_string(),
                        "status": pack.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn start_pack_async(&self, id: Uuid) -> Result<PackTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let pack = Self::start_pack_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(pack)
    }

    pub(super) async fn start_pack_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<PackTask> {
        let now = Utc::now();

        let changed = sqlx::query(
            "UPDATE pack_tasks SET status = $1, started_at = $2
             WHERE id = $3 AND status IN ('pending', 'ready_to_pack', 'assigned')",
        )
        .bind(PackStatus::InProgress.to_string())
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "pack_tasks",
            "pack task",
            id,
            "start",
            Self::row_to_pack,
            |pack| {
                (
                    "pack_task.started",
                    "pack_task",
                    serde_json::json!({
                        "pack_task_id": pack.id.to_string(),
                        "order_id": pack.order_id.to_string(),
                        "status": pack.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn complete_pack_async(&self, id: Uuid) -> Result<PackTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let pack = Self::complete_pack_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(pack)
    }

    pub(super) async fn complete_pack_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<PackTask> {
        let now = Utc::now();

        let changed = sqlx::query(
            "UPDATE pack_tasks SET status = $1, completed_at = $2
             WHERE id = $3 AND status IN ('pending', 'ready_to_pack', 'assigned', 'in_progress')",
        )
        .bind(PackStatus::Completed.to_string())
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "pack_tasks",
            "pack task",
            id,
            "complete",
            Self::row_to_pack,
            |pack| {
                (
                    "pack_task.completed",
                    "pack_task",
                    serde_json::json!({
                        "pack_task_id": pack.id.to_string(),
                        "order_id": pack.order_id.to_string(),
                        "carton_count": pack.carton_count,
                        "status": pack.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn add_carton_async(&self, input: AddCarton) -> Result<Carton> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let carton = Self::add_carton_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(carton)
    }

    pub(super) async fn add_carton_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: AddCarton,
    ) -> Result<Carton> {
        let now = Utc::now();
        let id = Uuid::new_v4();
        let carton_number = generate_carton_number();

        Self::ensure_pack_open(tx.as_mut(), input.pack_task_id, "add a carton to").await?;

        sqlx::query(
            r#"
            INSERT INTO cartons (id, pack_task_id, carton_number, package_type, weight_kg, length_cm, width_cm, height_cm, created_at)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
            "#,
        )
        .bind(id)
        .bind(input.pack_task_id)
        .bind(&carton_number)
        .bind(input.package_type.to_string())
        .bind(input.weight_kg)
        .bind(input.length_cm)
        .bind(input.width_cm)
        .bind(input.height_cm)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        sqlx::query("UPDATE pack_tasks SET carton_count = carton_count + 1 WHERE id = $1")
            .bind(input.pack_task_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

        let row = sqlx::query_as::<_, CartonRow>("SELECT * FROM cartons WHERE id = $1")
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or_else(|| CommerceError::DatabaseError("Failed to create carton".into()))?;
        let carton = Self::row_to_carton(row)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "carton.added",
                aggregate_type: "carton",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "carton_id": &id_str,
                    "pack_task_id": carton.pack_task_id.to_string(),
                    "carton_number": &carton.carton_number,
                    "package_type": carton.package_type.to_string(),
                }),
            },
        )
        .await?;

        Ok(carton)
    }

    pub async fn add_carton_item_async(&self, input: AddCartonItem) -> Result<CartonItem> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let item = Self::add_carton_item_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(item)
    }

    pub(super) async fn add_carton_item_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: AddCartonItem,
    ) -> Result<CartonItem> {
        let id = Uuid::new_v4();

        let pack_task_id: Uuid =
            sqlx::query_scalar("SELECT pack_task_id FROM cartons WHERE id = $1")
                .bind(input.carton_id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        Self::ensure_pack_open(tx.as_mut(), pack_task_id, "add carton items to").await?;

        sqlx::query(
            "INSERT INTO carton_items (id, carton_id, sku, quantity, lot_id, serial_number) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(input.carton_id)
        .bind(&input.sku)
        .bind(input.quantity)
        .bind(input.lot_id)
        .bind(&input.serial_number)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let row = sqlx::query_as::<_, CartonItemRow>("SELECT * FROM carton_items WHERE id = $1")
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or_else(|| CommerceError::DatabaseError("Failed to create carton item".into()))?;
        let item = Self::row_to_carton_item(row);
        let carton_id_str = input.carton_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "carton.item_added",
                aggregate_type: "carton",
                aggregate_id: &carton_id_str,
                payload: serde_json::json!({
                    "carton_item_id": item.id.to_string(),
                    "carton_id": &carton_id_str,
                    "pack_task_id": pack_task_id.to_string(),
                    "sku": &item.sku,
                    "quantity": item.quantity.to_string(),
                    "lot_id": item.lot_id.map(|id| id.to_string()),
                }),
            },
        )
        .await?;

        Ok(item)
    }

    pub async fn get_cartons_async(&self, pack_task_id: Uuid) -> Result<Vec<Carton>> {
        let rows = sqlx::query_as::<_, CartonRow>("SELECT * FROM cartons WHERE pack_task_id = $1")
            .bind(pack_task_id)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_carton).collect::<Result<Vec<_>>>()
    }

    pub async fn get_carton_items_async(&self, carton_id: Uuid) -> Result<Vec<CartonItem>> {
        let rows =
            sqlx::query_as::<_, CartonItemRow>("SELECT * FROM carton_items WHERE carton_id = $1")
                .bind(carton_id)
                .fetch_all(&self.pool)
                .await
                .map_err(map_db_error)?;

        Ok(rows.into_iter().map(Self::row_to_carton_item).collect())
    }

    pub async fn mark_label_printed_async(&self, carton_id: Uuid) -> Result<Carton> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let carton = Self::mark_label_printed_tx(&mut tx, carton_id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(carton)
    }

    pub(super) async fn mark_label_printed_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        carton_id: Uuid,
    ) -> Result<Carton> {
        let changed = sqlx::query("UPDATE cartons SET label_printed = true WHERE id = $1")
            .bind(carton_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if changed == 0 {
            return Err(CommerceError::NotFound);
        }

        let row = sqlx::query_as::<_, CartonRow>("SELECT * FROM cartons WHERE id = $1")
            .bind(carton_id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or(CommerceError::NotFound)?;
        let carton = Self::row_to_carton(row)?;
        let id_str = carton_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "carton.label_printed",
                aggregate_type: "carton",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "carton_id": &id_str,
                    "pack_task_id": carton.pack_task_id.to_string(),
                    "carton_number": &carton.carton_number,
                    "label_printed": carton.label_printed,
                }),
            },
        )
        .await?;
        Ok(carton)
    }

    pub async fn cancel_pack_async(&self, id: Uuid) -> Result<PackTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let pack = Self::cancel_pack_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(pack)
    }

    pub(super) async fn cancel_pack_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<PackTask> {
        let changed = sqlx::query(
            "UPDATE pack_tasks SET status = $1
             WHERE id = $2 AND status IN ('pending', 'ready_to_pack', 'assigned', 'in_progress')",
        )
        .bind(PackStatus::Cancelled.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "pack_tasks",
            "pack task",
            id,
            "cancel",
            Self::row_to_pack,
            |pack| {
                (
                    "pack_task.cancelled",
                    "pack_task",
                    serde_json::json!({
                        "pack_task_id": pack.id.to_string(),
                        "order_id": pack.order_id.to_string(),
                        "status": pack.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn count_packs_async(&self, filter: PackTaskFilter) -> Result<u64> {
        let mut builder =
            QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM pack_tasks WHERE 1=1");

        if let Some(order_id) = filter.order_id {
            builder.push(" AND order_id = ").push_bind(order_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(assigned_to) = filter.assigned_to {
            builder.push(" AND assigned_to = ").push_bind(assigned_to);
        }

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    pub async fn create_ship_async(&self, input: CreateShipTask) -> Result<ShipTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let ship = Self::create_ship_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(ship)
    }

    pub(super) async fn create_ship_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: CreateShipTask,
    ) -> Result<ShipTask> {
        let now = Utc::now();
        let id = Uuid::new_v4();

        sqlx::query(
            "INSERT INTO ship_tasks (id, order_id, shipment_id, pack_task_id, status, carrier, service_level, notes, created_at, updated_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$9)",
        )
        .bind(id)
        .bind(input.order_id)
        .bind(input.shipment_id)
        .bind(input.pack_task_id)
        .bind(ShipStatus::Pending.to_string())
        .bind(&input.carrier)
        .bind(&input.service_level)
        .bind(&input.notes)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let row = sqlx::query_as::<_, ShipRow>("SELECT * FROM ship_tasks WHERE id = $1")
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or_else(|| CommerceError::DatabaseError("Failed to create ship task".into()))?;
        let ship = Self::row_to_ship(row)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ship_task.created",
                aggregate_type: "ship_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "ship_task_id": &id_str,
                    "order_id": ship.order_id.to_string(),
                    "shipment_id": ship.shipment_id.to_string(),
                    "pack_task_id": ship.pack_task_id.to_string(),
                    "carrier": &ship.carrier,
                    "service_level": &ship.service_level,
                    "status": ship.status.to_string(),
                }),
            },
        )
        .await?;

        Ok(ship)
    }

    pub async fn get_ship_async(&self, id: Uuid) -> Result<Option<ShipTask>> {
        let row = sqlx::query_as::<_, ShipRow>("SELECT * FROM ship_tasks WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_ship).transpose()
    }

    pub async fn list_ships_async(&self, filter: ShipTaskFilter) -> Result<Vec<ShipTask>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM ship_tasks WHERE 1=1");

        if let Some(order_id) = filter.order_id {
            builder.push(" AND order_id = ").push_bind(order_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(carrier) = filter.carrier {
            builder.push(" AND carrier = ").push_bind(carrier);
        }

        builder.push(" ORDER BY created_at DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<ShipRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_ship).collect::<Result<Vec<_>>>()
    }

    /// Assign (or re-assign) a ship task.
    ///
    /// Legal from `Pending`/`ReadyToShip`/`LabelPrinted`; a shipped or cancelled
    /// task is terminal and cannot change hands.
    pub async fn assign_ship_async(&self, id: Uuid, assigned_to: &str) -> Result<ShipTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let ship = Self::assign_ship_tx(&mut tx, id, assigned_to).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(ship)
    }

    pub(super) async fn assign_ship_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
        assigned_to: &str,
    ) -> Result<ShipTask> {
        let changed = sqlx::query(
            "UPDATE ship_tasks SET assigned_to = $1
             WHERE id = $2 AND status IN ('pending', 'ready_to_ship', 'label_printed')",
        )
        .bind(assigned_to)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "ship_tasks",
            "ship task",
            id,
            "assign",
            Self::row_to_ship,
            |ship| {
                (
                    "ship_task.assigned",
                    "ship_task",
                    serde_json::json!({
                        "ship_task_id": ship.id.to_string(),
                        "order_id": ship.order_id.to_string(),
                        "shipment_id": ship.shipment_id.to_string(),
                        "pack_task_id": ship.pack_task_id.to_string(),
                        "status": ship.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn print_label_async(&self, id: Uuid, label_url: &str) -> Result<ShipTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let ship = Self::print_label_tx(&mut tx, id, label_url).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(ship)
    }

    pub(super) async fn print_label_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
        label_url: &str,
    ) -> Result<ShipTask> {
        let changed = sqlx::query(
            "UPDATE ship_tasks SET status = $1, label_url = $2
             WHERE id = $3 AND status IN ('pending', 'ready_to_ship', 'label_printed')",
        )
        .bind(ShipStatus::LabelPrinted.to_string())
        .bind(label_url)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "ship_tasks",
            "ship task",
            id,
            "print a label for",
            Self::row_to_ship,
            |ship| {
                (
                    "ship_task.label_printed",
                    "ship_task",
                    serde_json::json!({
                        "ship_task_id": ship.id.to_string(),
                        "order_id": ship.order_id.to_string(),
                        "shipment_id": ship.shipment_id.to_string(),
                        "pack_task_id": ship.pack_task_id.to_string(),
                        "status": ship.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn complete_ship_async(&self, input: CompleteShip) -> Result<ShipTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let ship = Self::complete_ship_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(ship)
    }

    pub(super) async fn complete_ship_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        input: CompleteShip,
    ) -> Result<ShipTask> {
        let now = Utc::now();
        let id = input.ship_task_id;

        let changed = sqlx::query(
            "UPDATE ship_tasks SET status = $1, tracking_number = $2, shipping_cost = $3, shipped_at = $4
             WHERE id = $5 AND status IN ('pending', 'ready_to_ship', 'label_printed')",
        )
        .bind(ShipStatus::Shipped.to_string())
        .bind(&input.tracking_number)
        .bind(input.shipping_cost)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        if changed > 0 {
            let ship = sqlx::query_as::<_, ShipRow>("SELECT * FROM ship_tasks WHERE id = $1")
                .bind(id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            super::stock_custody::ship(
                tx,
                ship.id,
                ship.order_id,
                ship.pack_task_id,
                input.shipped_by.as_deref(),
                now,
            )
            .await?;

            // Synchronize linked shipment and order/order_items on carrier handoff.
            sqlx::query(
                "UPDATE shipments
                 SET status = 'shipped',
                     version = version + 1,
                     tracking_number = COALESCE(tracking_number, $1),
                     shipped_at = COALESCE(shipped_at, $2),
                     updated_at = $2
                 WHERE id = $3 AND status NOT IN ('shipped', 'in_transit', 'out_for_delivery', 'delivered', 'cancelled')",
            )
            .bind(&input.tracking_number)
            .bind(now)
            .bind(ship.shipment_id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let order_status: Option<String> =
                sqlx::query_scalar("SELECT status FROM orders WHERE id = $1 FOR UPDATE")
                    .bind(ship.order_id)
                    .fetch_optional(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
            if let Some(order_status) = order_status
                && !matches!(
                    order_status.as_str(),
                    "shipped" | "delivered" | "cancelled" | "refunded"
                )
            {
                let carton_items: Vec<(String, Decimal)> = sqlx::query_as(
                    "SELECT ci.sku, ci.quantity FROM carton_items ci
                     JOIN cartons c ON c.id = ci.carton_id
                     WHERE c.pack_task_id = $1 ORDER BY ci.id",
                )
                .bind(ship.pack_task_id)
                .fetch_all(tx.as_mut())
                .await
                .map_err(map_db_error)?;

                for (sku, qty) in carton_items {
                    let mut rem = qty.trunc().to_string().parse::<i32>().unwrap_or(0);
                    if rem <= 0 {
                        continue;
                    }
                    let lines: Vec<(Uuid, i32, i32)> = sqlx::query_as(
                        "SELECT id, quantity, shipped_quantity FROM order_items
                         WHERE order_id = $1 AND sku = $2 AND shipped_quantity < quantity
                         ORDER BY id FOR UPDATE",
                    )
                    .bind(ship.order_id)
                    .bind(&sku)
                    .fetch_all(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
                    for (line_id, ordered, shipped_so_far) in lines {
                        if rem <= 0 {
                            break;
                        }
                        let take = rem.min(ordered - shipped_so_far);
                        if take <= 0 {
                            continue;
                        }
                        sqlx::query(
                            "UPDATE order_items SET shipped_quantity = shipped_quantity + $1 WHERE id = $2",
                        )
                        .bind(take)
                        .bind(line_id)
                        .execute(tx.as_mut())
                        .await
                        .map_err(map_db_error)?;
                        rem -= take;
                    }
                }

                let (total_ordered, total_shipped): (i64, i64) = sqlx::query_as(
                    "SELECT COALESCE(SUM(quantity), 0)::BIGINT, COALESCE(SUM(shipped_quantity), 0)::BIGINT
                     FROM order_items WHERE order_id = $1",
                )
                .bind(ship.order_id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;
                if total_ordered > 0 && total_shipped > 0 {
                    let (next_status, next_fulfillment) = if total_shipped >= total_ordered {
                        ("shipped", "fulfilled")
                    } else {
                        ("partially_shipped", "partially_fulfilled")
                    };
                    sqlx::query(
                        "UPDATE orders
                         SET status = $1,
                             fulfillment_status = $2,
                             tracking_number = COALESCE(tracking_number, $3),
                             updated_at = $4,
                             version = version + 1
                         WHERE id = $5",
                    )
                    .bind(next_status)
                    .bind(next_fulfillment)
                    .bind(&input.tracking_number)
                    .bind(now)
                    .bind(ship.order_id)
                    .execute(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
                }
            }
        }

        Self::transition_result_tx(
            tx,
            changed,
            "ship_tasks",
            "ship task",
            id,
            "complete",
            Self::row_to_ship,
            |ship| {
                (
                    "ship_task.completed",
                    "ship_task",
                    serde_json::json!({
                        "ship_task_id": ship.id.to_string(),
                        "order_id": ship.order_id.to_string(),
                        "shipment_id": ship.shipment_id.to_string(),
                        "pack_task_id": ship.pack_task_id.to_string(),
                        "carrier": &ship.carrier,
                        "shipping_cost": ship.shipping_cost.map(|d| d.to_string()),
                        "status": ship.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn cancel_ship_async(&self, id: Uuid) -> Result<ShipTask> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let ship = Self::cancel_ship_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(ship)
    }

    pub(super) async fn cancel_ship_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<ShipTask> {
        let changed = sqlx::query(
            "UPDATE ship_tasks SET status = $1
             WHERE id = $2 AND status IN ('pending', 'ready_to_ship', 'label_printed')",
        )
        .bind(ShipStatus::Cancelled.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        Self::transition_result_tx(
            tx,
            changed,
            "ship_tasks",
            "ship task",
            id,
            "cancel",
            Self::row_to_ship,
            |ship| {
                (
                    "ship_task.cancelled",
                    "ship_task",
                    serde_json::json!({
                        "ship_task_id": ship.id.to_string(),
                        "order_id": ship.order_id.to_string(),
                        "shipment_id": ship.shipment_id.to_string(),
                        "pack_task_id": ship.pack_task_id.to_string(),
                        "status": ship.status.to_string(),
                    }),
                )
            },
        )
        .await
    }

    pub async fn count_ships_async(&self, filter: ShipTaskFilter) -> Result<u64> {
        let mut builder =
            QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM ship_tasks WHERE 1=1");

        if let Some(order_id) = filter.order_id {
            builder.push(" AND order_id = ").push_bind(order_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(carrier) = filter.carrier {
            builder.push(" AND carrier = ").push_bind(carrier);
        }

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    pub async fn create_picks_for_order_async(
        &self,
        order_id: Uuid,
        warehouse_id: i32,
    ) -> Result<Vec<PickTask>> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let picks = Self::create_picks_for_order_tx(&mut tx, order_id, warehouse_id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(picks)
    }

    pub(super) async fn create_picks_for_order_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        order_id: Uuid,
        warehouse_id: i32,
    ) -> Result<Vec<PickTask>> {
        let now = Utc::now();
        let order_ref = order_id.to_string();
        let rows = sqlx::query_as::<_, (Uuid, String, Option<String>, i32, i32)>(
            "SELECT id, sku, name, quantity, shipped_quantity FROM order_items WHERE order_id = $1 ORDER BY id FOR UPDATE",
        )
        .bind(order_id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let mut planned_from_bin: std::collections::HashMap<(i32, String, Uuid), Decimal> =
            std::collections::HashMap::new();
        let mut picks = Vec::new();
        for (item_id, sku, name, qty, shipped) in rows {
            let in_flight = Self::in_flight_pick_quantity_on(tx.as_mut(), item_id).await?;
            let remaining_needed =
                (Decimal::from(qty) - Decimal::from(shipped) - in_flight).max(Decimal::ZERO);
            if remaining_needed <= Decimal::ZERO {
                continue;
            }

            super::stock_placement::materialize(tx, warehouse_id, &sku, now).await?;

            let candidates: Vec<(i32, Uuid, Decimal, Decimal)> = sqlx::query_as(
                "SELECT li.location_id, li.lot_id, li.quantity_on_hand, li.quantity_reserved
                 FROM location_inventory li
                 JOIN locations l ON l.id = li.location_id
                 LEFT JOIN lots lt ON li.lot_id != '00000000-0000-0000-0000-000000000000'::uuid AND lt.id = li.lot_id
                 WHERE l.warehouse_id = $1 AND li.sku = $2 AND l.is_active = TRUE AND l.is_pickable = TRUE
                 ORDER BY lt.expiration_date ASC NULLS LAST,
                          lt.created_at ASC NULLS LAST,
                          li.location_id ASC,
                          li.lot_id ASC",
            )
            .bind(warehouse_id)
            .bind(&sku)
            .fetch_all(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            let mut still_needed = remaining_needed;
            for (location_id, lot_key, on_hand, reserved) in candidates {
                if still_needed <= Decimal::ZERO {
                    break;
                }
                let lot_id = (!lot_key.is_nil()).then_some(lot_key);
                match super::stock_guard::ensure_sellable(
                    tx.as_mut(),
                    &sku,
                    lot_id,
                    None,
                    Some(location_id),
                )
                .await
                {
                    Ok(()) => {}
                    Err(CommerceError::Conflict(_)) | Err(CommerceError::NotPermitted(_)) => {
                        continue;
                    }
                    Err(err) => return Err(err),
                }
                let order_reserved_here: Decimal = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(irs.quantity), 0)
                     FROM inventory_reservation_stock irs
                     JOIN inventory_reservations r ON r.id = irs.reservation_id
                     WHERE r.reference_type = 'order'
                       AND r.reference_id = $1
                       AND r.status IN ('pending', 'confirmed', 'allocated')
                       AND irs.location_id = $2
                       AND irs.lot_id = $3",
                )
                .bind(&order_ref)
                .bind(location_id)
                .bind(lot_key)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;

                let open_picks_here: Decimal = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(quantity_requested), 0) FROM pick_tasks
                     WHERE source_location_id = $1 AND sku = $2
                       AND COALESCE(lot_id, '00000000-0000-0000-0000-000000000000'::uuid) = $3
                       AND status IN ('pending', 'assigned', 'in_progress')",
                )
                .bind(location_id)
                .bind(&sku)
                .bind(lot_key)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;

                let bin_key = (location_id, sku.clone(), lot_key);
                let already_planned =
                    planned_from_bin.get(&bin_key).copied().unwrap_or(Decimal::ZERO);
                let avail = ((on_hand - reserved).max(Decimal::ZERO) + order_reserved_here
                    - open_picks_here
                    - already_planned)
                    .max(Decimal::ZERO);
                let take = still_needed.min(avail);
                if take <= Decimal::ZERO {
                    continue;
                }
                *planned_from_bin.entry(bin_key).or_insert(Decimal::ZERO) += take;
                let pick = Self::insert_pick_on(
                    tx.as_mut(),
                    &CreatePickTask {
                        wave_id: None,
                        order_id: order_id.into(),
                        order_item_id: item_id.into(),
                        warehouse_id,
                        sku: sku.clone(),
                        product_name: name.clone(),
                        source_location_id: location_id,
                        quantity_requested: take,
                        lot_id,
                        serial_number: None,
                        priority: None,
                        notes: None,
                    },
                )
                .await?;
                picks.push(pick);
                still_needed -= take;
            }

            if still_needed > Decimal::ZERO {
                return Err(CommerceError::InsufficientStock {
                    sku,
                    requested: remaining_needed.to_string(),
                    available: (remaining_needed - still_needed).to_string(),
                });
            }
        }

        Ok(picks)
    }

    pub async fn is_order_ready_to_pack_async(&self, order_id: Uuid) -> Result<bool> {
        let row: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM pick_tasks WHERE order_id = $1 AND status NOT IN ('completed', 'short', 'cancelled')",
        )
        .bind(order_id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(row.0 == 0)
    }

    pub async fn is_order_ready_to_ship_async(&self, order_id: Uuid) -> Result<bool> {
        let row: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM pack_tasks WHERE order_id = $1 AND status = 'completed'",
        )
        .bind(order_id)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(row.0 > 0)
    }

    pub async fn create_waves_batch_async(
        &self,
        inputs: Vec<CreateWave>,
    ) -> Result<BatchResult<Wave>> {
        validate_batch_size(&inputs)?;

        let mut result = BatchResult::new();

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_wave_async(input).await {
                Ok(wave) => result.record_success(wave),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    pub async fn get_picks_batch_async(&self, ids: Vec<Uuid>) -> Result<Vec<PickTask>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM pick_tasks WHERE id IN (");
        {
            let mut separated = builder.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        builder.push(")");

        let rows = builder
            .build_query_as::<PickRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_pick).collect::<Result<Vec<_>>>()
    }
}

impl FulfillmentRepository for PgFulfillmentRepository {
    fn create_wave(&self, input: CreateWave) -> Result<Wave> {
        block_on(self.create_wave_async(input))
    }

    fn get_wave(&self, id: FulfillmentId) -> Result<Option<Wave>> {
        block_on(self.get_wave_async(id.into_uuid()))
    }

    fn get_wave_by_number(&self, number: &str) -> Result<Option<Wave>> {
        block_on(self.get_wave_by_number_async(number))
    }

    fn list_waves(&self, filter: WaveFilter) -> Result<Vec<Wave>> {
        block_on(self.list_waves_async(filter))
    }

    fn release_wave(&self, id: FulfillmentId) -> Result<Wave> {
        block_on(self.release_wave_async(id.into_uuid()))
    }

    fn complete_wave(&self, id: FulfillmentId) -> Result<Wave> {
        block_on(self.complete_wave_async(id.into_uuid()))
    }

    fn cancel_wave(&self, id: FulfillmentId) -> Result<Wave> {
        block_on(self.cancel_wave_async(id.into_uuid()))
    }

    fn get_wave_orders(&self, wave_id: FulfillmentId) -> Result<Vec<OrderId>> {
        let order_ids = block_on(self.get_wave_orders_async(wave_id.into_uuid()))?;
        Ok(order_ids.into_iter().map(OrderId::from_uuid).collect())
    }

    fn count_waves(&self, filter: WaveFilter) -> Result<u64> {
        block_on(self.count_waves_async(filter))
    }

    fn create_pick(&self, input: CreatePickTask) -> Result<PickTask> {
        block_on(self.create_pick_async(input))
    }

    fn get_pick(&self, id: Uuid) -> Result<Option<PickTask>> {
        block_on(self.get_pick_async(id))
    }

    fn list_picks(&self, filter: PickTaskFilter) -> Result<Vec<PickTask>> {
        block_on(self.list_picks_async(filter))
    }

    fn assign_pick(&self, id: Uuid, assigned_to: &str) -> Result<PickTask> {
        block_on(self.assign_pick_async(id, assigned_to))
    }

    fn start_pick(&self, id: Uuid) -> Result<PickTask> {
        block_on(self.start_pick_async(id))
    }

    fn complete_pick(&self, input: CompletePick) -> Result<PickTask> {
        block_on(self.complete_pick_async(input))
    }

    fn report_short(&self, id: Uuid, short_qty: Decimal, reason: &str) -> Result<PickTask> {
        block_on(self.report_short_async(id, short_qty, reason))
    }

    fn cancel_pick(&self, id: Uuid) -> Result<PickTask> {
        block_on(self.cancel_pick_async(id))
    }

    fn get_picks_for_order(&self, order_id: OrderId) -> Result<Vec<PickTask>> {
        block_on(self.get_picks_for_order_async(order_id.into_uuid()))
    }

    fn get_picks_for_wave(&self, wave_id: FulfillmentId) -> Result<Vec<PickTask>> {
        block_on(self.get_picks_for_wave_async(wave_id.into_uuid()))
    }

    fn count_picks(&self, filter: PickTaskFilter) -> Result<u64> {
        block_on(self.count_picks_async(filter))
    }

    fn create_pack(&self, input: CreatePackTask) -> Result<PackTask> {
        block_on(self.create_pack_async(input))
    }

    fn get_pack(&self, id: Uuid) -> Result<Option<PackTask>> {
        block_on(self.get_pack_async(id))
    }

    fn list_packs(&self, filter: PackTaskFilter) -> Result<Vec<PackTask>> {
        block_on(self.list_packs_async(filter))
    }

    fn assign_pack(&self, id: Uuid, assigned_to: &str) -> Result<PackTask> {
        block_on(self.assign_pack_async(id, assigned_to))
    }

    fn start_pack(&self, id: Uuid) -> Result<PackTask> {
        block_on(self.start_pack_async(id))
    }

    fn complete_pack(&self, id: Uuid) -> Result<PackTask> {
        block_on(self.complete_pack_async(id))
    }

    fn add_carton(&self, input: AddCarton) -> Result<Carton> {
        block_on(self.add_carton_async(input))
    }

    fn add_carton_item(&self, input: AddCartonItem) -> Result<CartonItem> {
        block_on(self.add_carton_item_async(input))
    }

    fn get_cartons(&self, pack_task_id: Uuid) -> Result<Vec<Carton>> {
        block_on(self.get_cartons_async(pack_task_id))
    }

    fn get_carton_items(&self, carton_id: Uuid) -> Result<Vec<CartonItem>> {
        block_on(self.get_carton_items_async(carton_id))
    }

    fn mark_label_printed(&self, carton_id: Uuid) -> Result<Carton> {
        block_on(self.mark_label_printed_async(carton_id))
    }

    fn cancel_pack(&self, id: Uuid) -> Result<PackTask> {
        block_on(self.cancel_pack_async(id))
    }

    fn count_packs(&self, filter: PackTaskFilter) -> Result<u64> {
        block_on(self.count_packs_async(filter))
    }

    fn create_ship(&self, input: CreateShipTask) -> Result<ShipTask> {
        block_on(self.create_ship_async(input))
    }

    fn get_ship(&self, id: Uuid) -> Result<Option<ShipTask>> {
        block_on(self.get_ship_async(id))
    }

    fn list_ships(&self, filter: ShipTaskFilter) -> Result<Vec<ShipTask>> {
        block_on(self.list_ships_async(filter))
    }

    fn assign_ship(&self, id: Uuid, assigned_to: &str) -> Result<ShipTask> {
        block_on(self.assign_ship_async(id, assigned_to))
    }

    fn print_label(&self, id: Uuid, label_url: &str) -> Result<ShipTask> {
        block_on(self.print_label_async(id, label_url))
    }

    fn complete_ship(&self, input: CompleteShip) -> Result<ShipTask> {
        block_on(self.complete_ship_async(input))
    }

    fn cancel_ship(&self, id: Uuid) -> Result<ShipTask> {
        block_on(self.cancel_ship_async(id))
    }

    fn count_ships(&self, filter: ShipTaskFilter) -> Result<u64> {
        block_on(self.count_ships_async(filter))
    }

    fn create_picks_for_order(
        &self,
        order_id: OrderId,
        warehouse_id: i32,
    ) -> Result<Vec<PickTask>> {
        block_on(self.create_picks_for_order_async(order_id.into_uuid(), warehouse_id))
    }

    fn is_order_ready_to_pack(&self, order_id: OrderId) -> Result<bool> {
        block_on(self.is_order_ready_to_pack_async(order_id.into_uuid()))
    }

    fn is_order_ready_to_ship(&self, order_id: OrderId) -> Result<bool> {
        block_on(self.is_order_ready_to_ship_async(order_id.into_uuid()))
    }

    fn create_waves_batch(&self, inputs: Vec<CreateWave>) -> Result<BatchResult<Wave>> {
        block_on(self.create_waves_batch_async(inputs))
    }

    fn get_picks_batch(&self, ids: Vec<Uuid>) -> Result<Vec<PickTask>> {
        block_on(self.get_picks_batch_async(ids))
    }
}
