//! PostgreSQL implementation for warehouse management

use super::{block_on, map_db_error};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::postgres::PgPool;
use sqlx::{FromRow, Postgres, QueryBuilder};
use stateset_core::{
    AdjustLocationInventory, BatchResult, CommerceError, CreateCycleCount, CreateLocation,
    CreateWarehouse, CreateZone, CycleCount, CycleCountFilter, CycleCountLine, CycleCountStatus,
    Location, LocationFilter, LocationInventory, LocationInventoryFilter, LocationMovement,
    LocationType, MoveInventory, MovementFilter, MovementType, RecordCycleCountLine, Result,
    UpdateLocation, UpdateWarehouse, UpdateZone, Warehouse, WarehouseAddress, WarehouseFilter,
    WarehouseRepository, WarehouseType, Zone, validate_batch_size,
};
use uuid::Uuid;

// ============================================================================
// WMS stock ledger (shared by receiving and fulfillment)
// ============================================================================
//
// Mirrors `crate::sqlite::warehouse`'s helpers exactly; see that module for the
// rationale. Every helper runs on the caller's connection — the same
// transaction that writes the document's status — so the movement and the
// status flip commit or roll back together.

/// The warehouse a location belongs to.
pub(crate) async fn warehouse_of_location_pg(
    conn: &mut sqlx::PgConnection,
    location_id: i32,
) -> Result<i32> {
    sqlx::query_scalar::<_, i32>("SELECT warehouse_id FROM locations WHERE id = $1")
        .bind(location_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(map_db_error)?
        .ok_or_else(|| {
            CommerceError::ValidationError(format!("Location {location_id} does not exist"))
        })
}

/// Ensure an `inventory_items` master row exists for `sku`; a receipt
/// legitimately introduces a SKU the item master has never seen.
pub(crate) async fn ensure_inventory_item_pg(
    conn: &mut sqlx::PgConnection,
    sku: &str,
) -> Result<()> {
    sqlx::query("INSERT INTO inventory_items (sku, name) VALUES ($1, $1) ON CONFLICT DO NOTHING")
        .bind(sku)
        .execute(&mut *conn)
        .await
        .map_err(map_db_error)?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct PgWarehouseRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct WarehouseRow {
    id: i32,
    code: String,
    name: String,
    warehouse_type: String,
    address_json: serde_json::Value,
    timezone: Option<String>,
    is_active: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct ZoneRow {
    id: i32,
    warehouse_id: i32,
    code: String,
    name: String,
    description: Option<String>,
    is_active: bool,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct LocationRow {
    id: i32,
    warehouse_id: i32,
    code: String,
    location_type: String,
    zone: Option<String>,
    aisle: Option<String>,
    rack: Option<String>,
    level: Option<String>,
    bin: Option<String>,
    max_weight_kg: Option<Decimal>,
    max_volume_m3: Option<Decimal>,
    current_weight_kg: Option<Decimal>,
    current_volume_m3: Option<Decimal>,
    is_pickable: bool,
    is_receivable: bool,
    is_active: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct LocationInventoryRow {
    location_id: i32,
    sku: String,
    lot_id: Uuid,
    quantity_on_hand: Decimal,
    quantity_reserved: Decimal,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct CycleCountRow {
    id: Uuid,
    warehouse_id: i32,
    location_id: Option<i32>,
    status: String,
    scheduled_date: Option<DateTime<Utc>>,
    counted_by: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct CycleCountLineRow {
    id: Uuid,
    cycle_count_id: Uuid,
    sku: String,
    lot_id: Uuid,
    expected_quantity: Decimal,
    counted_quantity: Option<Decimal>,
    variance: Option<Decimal>,
}

#[derive(FromRow)]
struct LocationMovementRow {
    id: Uuid,
    movement_type: String,
    from_location_id: Option<i32>,
    to_location_id: Option<i32>,
    sku: String,
    lot_id: Option<Uuid>,
    quantity: Decimal,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    reason: Option<String>,
    performed_by: Option<String>,
    created_at: DateTime<Utc>,
}

/// Append the predicates of a [`LocationFilter`], shared by
/// `list_locations_async` and `count_locations_async`.
fn push_location_filters(builder: &mut QueryBuilder<'_, Postgres>, filter: &LocationFilter) {
    if let Some(warehouse_id) = filter.warehouse_id {
        builder.push(" AND warehouse_id = ").push_bind(warehouse_id);
    }
    if let Some(location_type) = &filter.location_type {
        builder.push(" AND location_type = ").push_bind(location_type.to_string());
    }
    if let Some(zone) = &filter.zone {
        builder.push(" AND zone = ").push_bind(zone.clone());
    }
    if let Some(aisle) = &filter.aisle {
        builder.push(" AND aisle = ").push_bind(aisle.clone());
    }
    if let Some(pickable) = filter.is_pickable {
        builder.push(" AND is_pickable = ").push_bind(pickable);
    }
    if let Some(receivable) = filter.is_receivable {
        builder.push(" AND is_receivable = ").push_bind(receivable);
    }
    if let Some(active) = filter.is_active {
        builder.push(" AND is_active = ").push_bind(active);
    }
    // A location has capacity unless a maximum it declares is already reached
    // by its recorded load. An unrecorded load counts as zero and an
    // undeclared maximum never fills. Mirrors SQLite's `location_has_capacity`.
    if let Some(has_capacity) = filter.has_capacity {
        builder
            .push(
                " AND (NOT ((max_weight_kg IS NOT NULL \
                 AND COALESCE(current_weight_kg, 0) >= max_weight_kg) \
                 OR (max_volume_m3 IS NOT NULL \
                 AND COALESCE(current_volume_m3, 0) >= max_volume_m3))) = ",
            )
            .push_bind(has_capacity);
    }
}

/// `SELECT <select> FROM inventory_movements m ...` with the predicates of a
/// [`MovementFilter`]. `get_movements_async` and `count_movements_async` both
/// build their query from this, so a filtered count always describes the
/// filtered list.
fn movement_query<'a>(select: &'static str, filter: &MovementFilter) -> QueryBuilder<'a, Postgres> {
    let mut builder =
        QueryBuilder::<Postgres>::new(format!("SELECT {select} FROM inventory_movements m"));

    if filter.warehouse_id.is_some() {
        builder.push(
            " LEFT JOIN locations l_from ON m.from_location_id = l_from.id
              LEFT JOIN locations l_to ON m.to_location_id = l_to.id",
        );
    }

    builder.push(" WHERE 1=1");

    if let Some(warehouse_id) = filter.warehouse_id {
        builder.push(" AND (l_from.warehouse_id = ").push_bind(warehouse_id);
        builder.push(" OR l_to.warehouse_id = ").push_bind(warehouse_id);
        builder.push(")");
    }
    if let Some(location_id) = filter.location_id {
        builder.push(" AND (m.from_location_id = ").push_bind(location_id);
        builder.push(" OR m.to_location_id = ").push_bind(location_id);
        builder.push(")");
    }
    if let Some(sku) = &filter.sku {
        builder.push(" AND m.sku = ").push_bind(sku.clone());
    }
    if let Some(lot_id) = filter.lot_id {
        builder.push(" AND m.lot_id = ").push_bind(lot_id);
    }
    if let Some(movement_type) = &filter.movement_type {
        builder.push(" AND m.movement_type = ").push_bind(movement_type.to_string());
    }
    if let Some(from_date) = filter.from_date {
        builder.push(" AND m.created_at >= ").push_bind(from_date);
    }
    if let Some(to_date) = filter.to_date {
        builder.push(" AND m.created_at <= ").push_bind(to_date);
    }
    builder
}

impl PgWarehouseRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_warehouse(row: WarehouseRow) -> Result<Warehouse> {
        let WarehouseRow {
            id,
            code,
            name,
            warehouse_type,
            address_json,
            timezone,
            is_active,
            created_at,
            updated_at,
        } = row;

        let warehouse_type: WarehouseType = warehouse_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid warehouse.warehouse_type '{}': {}",
                warehouse_type, e
            ))
        })?;
        let address: WarehouseAddress = serde_json::from_value(address_json).map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid warehouse.address_json: {}", e))
        })?;

        Ok(Warehouse {
            id,
            code,
            name,
            warehouse_type,
            address,
            timezone,
            is_active,
            created_at,
            updated_at,
        })
    }

    fn row_to_zone(row: ZoneRow) -> Zone {
        Zone {
            id: row.id,
            warehouse_id: row.warehouse_id,
            code: row.code,
            name: row.name,
            description: row.description,
            is_active: row.is_active,
            created_at: row.created_at,
        }
    }

    fn row_to_location(row: LocationRow) -> Result<Location> {
        let LocationRow {
            id,
            warehouse_id,
            code,
            location_type,
            zone,
            aisle,
            rack,
            level,
            bin,
            max_weight_kg,
            max_volume_m3,
            current_weight_kg,
            current_volume_m3,
            is_pickable,
            is_receivable,
            is_active,
            created_at,
            updated_at,
        } = row;

        let location_type: LocationType = location_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid location.location_type '{}': {}",
                location_type, e
            ))
        })?;

        Ok(Location {
            id,
            warehouse_id,
            code,
            location_type,
            zone,
            aisle,
            rack,
            level,
            bin,
            max_weight_kg,
            max_volume_m3,
            current_weight_kg,
            current_volume_m3,
            is_pickable,
            is_receivable,
            is_active,
            created_at,
            updated_at,
        })
    }

    fn row_to_location_inventory(row: LocationInventoryRow) -> LocationInventory {
        let lot_id = if row.lot_id == Uuid::nil() { None } else { Some(row.lot_id) };
        let available = row.quantity_on_hand - row.quantity_reserved;
        LocationInventory {
            location_id: row.location_id,
            sku: row.sku,
            lot_id,
            quantity_on_hand: row.quantity_on_hand,
            quantity_reserved: row.quantity_reserved,
            quantity_available: available,
            updated_at: row.updated_at,
        }
    }

    fn row_to_movement(row: LocationMovementRow) -> Result<LocationMovement> {
        let LocationMovementRow {
            id,
            movement_type,
            from_location_id,
            to_location_id,
            sku,
            lot_id,
            quantity,
            reference_type,
            reference_id,
            reason,
            performed_by,
            created_at,
        } = row;

        let movement_type: MovementType = movement_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid inventory_movement.movement_type '{}': {}",
                movement_type, e
            ))
        })?;

        Ok(LocationMovement {
            id,
            movement_type,
            from_location_id,
            to_location_id,
            sku,
            lot_id,
            quantity,
            reference_type,
            reference_id,
            reason,
            performed_by,
            created_at,
        })
    }

    fn generate_location_code(input: &CreateLocation) -> String {
        let parts: Vec<&str> = [
            input.zone.as_deref(),
            input.aisle.as_deref(),
            input.rack.as_deref(),
            input.level.as_deref(),
            input.bin.as_deref(),
        ]
        .iter()
        .filter_map(|p| *p)
        .collect();

        if parts.is_empty() {
            format!("LOC-{}", &Uuid::new_v4().to_string()[..8].to_uppercase())
        } else {
            parts.join("-")
        }
    }

    fn lot_key(lot_id: Option<Uuid>) -> Uuid {
        lot_id.unwrap_or_else(Uuid::nil)
    }

    pub async fn create_warehouse_async(&self, input: CreateWarehouse) -> Result<Warehouse> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::create_warehouse_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn create_warehouse_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateWarehouse,
    ) -> Result<Warehouse> {
        let now = Utc::now();
        let address_json = serde_json::to_value(&input.address).unwrap_or_default();

        let row: (i32,) = sqlx::query_as(
            r#"
            INSERT INTO warehouses (code, name, warehouse_type, address_json, timezone, is_active, created_at, updated_at)
            VALUES ($1,$2,$3,$4,$5,true,$6,$6)
            RETURNING id
            "#,
        )
        .bind(&input.code)
        .bind(&input.name)
        .bind(input.warehouse_type.to_string())
        .bind(address_json)
        .bind(&input.timezone)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "warehouse.created",
                aggregate_type: "warehouse",
                aggregate_id: &row.0.to_string(),
                payload: serde_json::json!({
                    "id": row.0,
                    "code": &input.code,
                    "warehouse_type": input.warehouse_type.to_string(),
                    "is_active": true,
                }),
            },
        )
        .await?;

        Ok(Warehouse {
            id: row.0,
            code: input.code,
            name: input.name,
            warehouse_type: input.warehouse_type,
            address: input.address,
            timezone: input.timezone,
            is_active: true,
            created_at: now,
            updated_at: now,
        })
    }

    pub async fn get_warehouse_async(&self, id: i32) -> Result<Option<Warehouse>> {
        let row = sqlx::query_as::<_, WarehouseRow>("SELECT * FROM warehouses WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_warehouse).transpose()
    }

    pub async fn get_warehouse_by_code_async(&self, code: &str) -> Result<Option<Warehouse>> {
        let row = sqlx::query_as::<_, WarehouseRow>("SELECT * FROM warehouses WHERE code = $1")
            .bind(code)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_warehouse).transpose()
    }

    pub(super) async fn update_warehouse_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: i32,
        input: UpdateWarehouse,
    ) -> Result<Warehouse> {
        let now = Utc::now();
        let address_json =
            input.address.as_ref().map(|address| serde_json::to_value(address).unwrap_or_default());

        let row = sqlx::query_as::<_, WarehouseRow>(
            r#"
            UPDATE warehouses SET
                name = COALESCE($1, name),
                warehouse_type = COALESCE($2, warehouse_type),
                address_json = COALESCE($3, address_json),
                timezone = COALESCE($4, timezone),
                is_active = COALESCE($5, is_active),
                updated_at = $6
            WHERE id = $7
            RETURNING *
            "#,
        )
        .bind(input.name)
        .bind(input.warehouse_type.map(|t| t.to_string()))
        .bind(address_json)
        .bind(input.timezone)
        .bind(input.is_active)
        .bind(now)
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;

        let updated = Self::row_to_warehouse(row)?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "warehouse.updated",
                aggregate_type: "warehouse",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": updated.id,
                    "code": &updated.code,
                    "warehouse_type": updated.warehouse_type.to_string(),
                    "is_active": updated.is_active,
                }),
            },
        )
        .await?;
        Ok(updated)
    }

    pub async fn update_warehouse_async(
        &self,
        id: i32,
        input: UpdateWarehouse,
    ) -> Result<Warehouse> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let updated = Self::update_warehouse_tx(&mut tx, id, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(updated)
    }

    pub async fn list_warehouses_async(&self, filter: WarehouseFilter) -> Result<Vec<Warehouse>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM warehouses WHERE 1=1");

        if let Some(warehouse_type) = filter.warehouse_type {
            builder.push(" AND warehouse_type = ").push_bind(warehouse_type.to_string());
        }
        if let Some(active) = filter.is_active {
            builder.push(" AND is_active = ").push_bind(active);
        }

        builder.push(" ORDER BY name");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<WarehouseRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_warehouse).collect::<Result<Vec<_>>>()
    }

    pub async fn delete_warehouse_async(&self, id: i32) -> Result<()> {
        // Check-then-delete: the guard and the DELETE share one transaction, so
        // a location created between them cannot be orphaned by a delete that
        // had already read a count of zero.
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        let count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM locations WHERE warehouse_id = $1")
                .bind(id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;

        if count.0 > 0 {
            return Err(CommerceError::ValidationError(
                "Cannot delete warehouse with existing locations".into(),
            ));
        }

        let deleted = sqlx::query("DELETE FROM warehouses WHERE id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        if deleted.rows_affected() > 0 {
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "warehouse.deleted",
                    aggregate_type: "warehouse",
                    aggregate_id: &id.to_string(),
                    payload: serde_json::json!({
                        "id": id,
                    }),
                },
            )
            .await?;
        }

        tx.commit().await.map_err(map_db_error)?;

        Ok(())
    }

    pub async fn count_warehouses_async(&self, filter: WarehouseFilter) -> Result<u64> {
        let mut builder =
            QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM warehouses WHERE 1=1");

        if let Some(warehouse_type) = filter.warehouse_type {
            builder.push(" AND warehouse_type = ").push_bind(warehouse_type.to_string());
        }
        if let Some(active) = filter.is_active {
            builder.push(" AND is_active = ").push_bind(active);
        }

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    pub(super) async fn create_zone_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateZone,
    ) -> Result<Zone> {
        let now = Utc::now();
        let row: (i32,) = sqlx::query_as(
            r#"
            INSERT INTO warehouse_zones (warehouse_id, code, name, description, is_active, created_at)
            VALUES ($1,$2,$3,$4,true,$5)
            RETURNING id
            "#,
        )
        .bind(input.warehouse_id)
        .bind(&input.code)
        .bind(&input.name)
        .bind(&input.description)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "warehouse_zone.created",
                aggregate_type: "warehouse_zone",
                aggregate_id: &row.0.to_string(),
                payload: serde_json::json!({
                    "id": row.0,
                    "warehouse_id": input.warehouse_id,
                    "code": &input.code,
                }),
            },
        )
        .await?;

        Ok(Zone {
            id: row.0,
            warehouse_id: input.warehouse_id,
            code: input.code,
            name: input.name,
            description: input.description,
            is_active: true,
            created_at: now,
        })
    }

    pub async fn create_zone_async(&self, input: CreateZone) -> Result<Zone> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let zone = Self::create_zone_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(zone)
    }

    pub async fn get_zone_async(&self, id: i32) -> Result<Option<Zone>> {
        let row = sqlx::query_as::<_, ZoneRow>("SELECT * FROM warehouse_zones WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        Ok(row.map(Self::row_to_zone))
    }

    pub async fn get_zones_async(&self, warehouse_id: i32) -> Result<Vec<Zone>> {
        let rows = sqlx::query_as::<_, ZoneRow>(
            "SELECT * FROM warehouse_zones WHERE warehouse_id = $1 ORDER BY code",
        )
        .bind(warehouse_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(rows.into_iter().map(Self::row_to_zone).collect())
    }

    pub(super) async fn update_zone_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: i32,
        input: UpdateZone,
    ) -> Result<Zone> {
        let row = sqlx::query_as::<_, ZoneRow>(
            r#"
            UPDATE warehouse_zones SET
                name = COALESCE($1, name),
                description = COALESCE($2, description),
                is_active = COALESCE($3, is_active)
            WHERE id = $4
            RETURNING *
            "#,
        )
        .bind(input.name)
        .bind(input.description)
        .bind(input.is_active)
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;

        let updated = Self::row_to_zone(row);
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "warehouse_zone.updated",
                aggregate_type: "warehouse_zone",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": updated.id,
                    "warehouse_id": updated.warehouse_id,
                    "code": &updated.code,
                    "is_active": updated.is_active,
                }),
            },
        )
        .await?;
        Ok(updated)
    }

    pub async fn update_zone_async(&self, id: i32, input: UpdateZone) -> Result<Zone> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let updated = Self::update_zone_tx(&mut tx, id, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(updated)
    }

    pub async fn delete_zone_async(&self, id: i32) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let deleted = sqlx::query("DELETE FROM warehouse_zones WHERE id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        if deleted.rows_affected() > 0 {
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "warehouse_zone.deleted",
                    aggregate_type: "warehouse_zone",
                    aggregate_id: &id.to_string(),
                    payload: serde_json::json!({
                        "id": id,
                    }),
                },
            )
            .await?;
        }
        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    pub async fn create_location_async(&self, input: CreateLocation) -> Result<Location> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::create_location_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn create_location_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateLocation,
    ) -> Result<Location> {
        let now = Utc::now();
        let code = input.code.clone().unwrap_or_else(|| Self::generate_location_code(&input));
        let is_pickable = input.is_pickable.unwrap_or(true);
        let is_receivable = input.is_receivable.unwrap_or(true);

        let row: (i32,) = sqlx::query_as(
            r#"
            INSERT INTO locations (
                warehouse_id, code, location_type, zone, aisle, rack, level, bin,
                max_weight_kg, max_volume_m3, is_pickable, is_receivable, is_active,
                created_at, updated_at
            ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,true,$13,$13)
            RETURNING id
            "#,
        )
        .bind(input.warehouse_id)
        .bind(&code)
        .bind(input.location_type.to_string())
        .bind(&input.zone)
        .bind(&input.aisle)
        .bind(&input.rack)
        .bind(&input.level)
        .bind(&input.bin)
        .bind(input.max_weight_kg)
        .bind(input.max_volume_m3)
        .bind(is_pickable)
        .bind(is_receivable)
        .bind(now)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "warehouse_location.created",
                aggregate_type: "warehouse_location",
                aggregate_id: &row.0.to_string(),
                payload: serde_json::json!({
                    "id": row.0,
                    "warehouse_id": input.warehouse_id,
                    "code": &code,
                    "location_type": input.location_type.to_string(),
                    "is_pickable": is_pickable,
                    "is_receivable": is_receivable,
                }),
            },
        )
        .await?;

        Ok(Location {
            id: row.0,
            warehouse_id: input.warehouse_id,
            code,
            location_type: input.location_type,
            zone: input.zone,
            aisle: input.aisle,
            rack: input.rack,
            level: input.level,
            bin: input.bin,
            max_weight_kg: input.max_weight_kg,
            max_volume_m3: input.max_volume_m3,
            current_weight_kg: None,
            current_volume_m3: None,
            is_pickable,
            is_receivable,
            is_active: true,
            created_at: now,
            updated_at: now,
        })
    }

    pub async fn get_location_async(&self, id: i32) -> Result<Option<Location>> {
        let row = sqlx::query_as::<_, LocationRow>("SELECT * FROM locations WHERE id = $1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_error)?;

        row.map(Self::row_to_location).transpose()
    }

    pub async fn get_location_by_code_async(
        &self,
        warehouse_id: i32,
        code: &str,
    ) -> Result<Option<Location>> {
        let row = sqlx::query_as::<_, LocationRow>(
            "SELECT * FROM locations WHERE warehouse_id = $1 AND code = $2",
        )
        .bind(warehouse_id)
        .bind(code)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_location).transpose()
    }

    pub(super) async fn update_location_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: i32,
        input: UpdateLocation,
    ) -> Result<Location> {
        let now = Utc::now();
        let row = sqlx::query_as::<_, LocationRow>(
            r#"
            UPDATE locations SET
                location_type = COALESCE($1, location_type),
                zone = COALESCE($2, zone),
                aisle = COALESCE($3, aisle),
                rack = COALESCE($4, rack),
                level = COALESCE($5, level),
                bin = COALESCE($6, bin),
                max_weight_kg = COALESCE($7, max_weight_kg),
                max_volume_m3 = COALESCE($8, max_volume_m3),
                is_pickable = COALESCE($9, is_pickable),
                is_receivable = COALESCE($10, is_receivable),
                is_active = COALESCE($11, is_active),
                updated_at = $12
            WHERE id = $13
            RETURNING *
            "#,
        )
        .bind(input.location_type.map(|t| t.to_string()))
        .bind(input.zone)
        .bind(input.aisle)
        .bind(input.rack)
        .bind(input.level)
        .bind(input.bin)
        .bind(input.max_weight_kg)
        .bind(input.max_volume_m3)
        .bind(input.is_pickable)
        .bind(input.is_receivable)
        .bind(input.is_active)
        .bind(now)
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;

        let updated = Self::row_to_location(row)?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "warehouse_location.updated",
                aggregate_type: "warehouse_location",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": updated.id,
                    "warehouse_id": updated.warehouse_id,
                    "code": &updated.code,
                    "location_type": updated.location_type.to_string(),
                    "is_pickable": updated.is_pickable,
                    "is_receivable": updated.is_receivable,
                    "is_active": updated.is_active,
                }),
            },
        )
        .await?;
        Ok(updated)
    }

    pub async fn update_location_async(&self, id: i32, input: UpdateLocation) -> Result<Location> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let updated = Self::update_location_tx(&mut tx, id, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(updated)
    }

    pub async fn list_locations_async(&self, filter: LocationFilter) -> Result<Vec<Location>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM locations WHERE 1=1");
        push_location_filters(&mut builder, &filter);

        builder.push(" ORDER BY code");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<LocationRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_location).collect::<Result<Vec<_>>>()
    }

    /// Delete a location.
    ///
    /// Refused (`ValidationError`) while the location holds on-hand or
    /// reserved stock, or while any `inventory_movements`, pick task, put-away
    /// or cycle count still references it — those rows are the audit trail
    /// and would otherwise fail on the foreign key as an opaque database
    /// error. Such a location should be deactivated instead. A missing id is
    /// `NotFound`.
    ///
    /// The guards and the DELETE share one transaction *and one row lock*: the
    /// `locations` row is taken `FOR UPDATE` first, and every writer that can
    /// create stock at a location ([`Self::adjust_inventory_async`],
    /// [`Self::move_inventory_async`]) takes the same row `FOR SHARE`. Locking
    /// only `location_inventory` was not enough — `FOR UPDATE` cannot lock a
    /// row that does not exist yet, so a concurrent first adjustment for a new
    /// SKU inserted its row after the zero-stock read and had it silently
    /// cascaded away by the DELETE, with both calls reporting success.
    pub async fn delete_location_async(&self, id: i32) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        // Serialize against concurrent stock writers for this location.
        let exists: Option<(i32,)> =
            sqlx::query_as("SELECT id FROM locations WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?;
        if exists.is_none() {
            return Err(CommerceError::NotFound);
        }

        let (on_hand, reserved): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*) FILTER (WHERE quantity_on_hand > 0),
                    COUNT(*) FILTER (WHERE quantity_reserved > 0)
             FROM (SELECT quantity_on_hand, quantity_reserved FROM location_inventory
                   WHERE location_id = $1 FOR UPDATE) locked",
        )
        .bind(id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if on_hand > 0 {
            return Err(CommerceError::ValidationError(
                "Cannot delete location with inventory".into(),
            ));
        }
        if reserved > 0 {
            return Err(CommerceError::ValidationError(
                "Cannot delete location with reserved inventory".into(),
            ));
        }

        let history: [(&str, &str); 4] = [
            (
                "movement history",
                "SELECT COUNT(*) FROM inventory_movements WHERE from_location_id = $1 OR to_location_id = $1",
            ),
            ("pick tasks", "SELECT COUNT(*) FROM pick_tasks WHERE source_location_id = $1"),
            (
                "put-aways",
                "SELECT COUNT(*) FROM put_aways WHERE from_location_id = $1 OR to_location_id = $1",
            ),
            ("cycle counts", "SELECT COUNT(*) FROM cycle_counts WHERE location_id = $1"),
        ];
        for (what, sql) in history {
            let (count,): (i64,) =
                sqlx::query_as(sql).bind(id).fetch_one(tx.as_mut()).await.map_err(map_db_error)?;
            if count > 0 {
                return Err(CommerceError::ValidationError(format!(
                    "Cannot delete location {id}: it has {what}; deactivate it instead"
                )));
            }
        }

        let deleted = sqlx::query("DELETE FROM locations WHERE id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .rows_affected();
        if deleted == 0 {
            return Err(CommerceError::NotFound);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "warehouse_location.deleted",
                aggregate_type: "warehouse_location",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id,
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(map_db_error)?;

        Ok(())
    }

    pub async fn count_locations_async(&self, filter: LocationFilter) -> Result<u64> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM locations WHERE 1=1");
        push_location_filters(&mut builder, &filter);

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    pub async fn get_locations_for_warehouse_async(
        &self,
        warehouse_id: i32,
    ) -> Result<Vec<Location>> {
        self.list_locations_async(LocationFilter {
            warehouse_id: Some(warehouse_id),
            ..Default::default()
        })
        .await
    }

    pub async fn get_pickable_locations_async(
        &self,
        warehouse_id: i32,
        sku: &str,
    ) -> Result<Vec<Location>> {
        let rows = sqlx::query_as::<_, LocationRow>(
            r#"
            SELECT l.* FROM locations l
            JOIN location_inventory li ON l.id = li.location_id
            WHERE l.warehouse_id = $1 AND l.is_pickable = true AND l.is_active = true
              AND li.sku = $2 AND li.quantity_on_hand > li.quantity_reserved
            ORDER BY l.code
            "#,
        )
        .bind(warehouse_id)
        .bind(sku)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_location).collect::<Result<Vec<_>>>()
    }

    pub async fn get_receivable_locations_async(&self, warehouse_id: i32) -> Result<Vec<Location>> {
        self.list_locations_async(LocationFilter {
            warehouse_id: Some(warehouse_id),
            is_receivable: Some(true),
            is_active: Some(true),
            ..Default::default()
        })
        .await
    }

    pub async fn get_location_inventory_async(
        &self,
        location_id: i32,
    ) -> Result<Vec<LocationInventory>> {
        let rows = sqlx::query_as::<_, LocationInventoryRow>(
            "SELECT * FROM location_inventory WHERE location_id = $1 AND quantity_on_hand > 0",
        )
        .bind(location_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(rows.into_iter().map(Self::row_to_location_inventory).collect())
    }

    pub async fn get_inventory_for_sku_async(
        &self,
        warehouse_id: i32,
        sku: &str,
    ) -> Result<Vec<LocationInventory>> {
        let rows = sqlx::query_as::<_, LocationInventoryRow>(
            r#"
            SELECT li.* FROM location_inventory li
            JOIN locations l ON li.location_id = l.id
            WHERE l.warehouse_id = $1 AND li.sku = $2 AND li.quantity_on_hand > 0
            ORDER BY l.code
            "#,
        )
        .bind(warehouse_id)
        .bind(sku)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(rows.into_iter().map(Self::row_to_location_inventory).collect())
    }

    pub(super) async fn adjust_inventory_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: AdjustLocationInventory,
    ) -> Result<LocationInventory> {
        let now = Utc::now();
        if input.quantity < Decimal::ZERO {
            let on_hand: Option<Decimal> = sqlx::query_scalar(
                "SELECT quantity_on_hand FROM location_inventory WHERE location_id = $1 AND sku = $2 AND lot_id = $3 FOR UPDATE",
            )
            .bind(input.location_id)
            .bind(&input.sku)
            .bind(Self::lot_key(input.lot_id))
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            let Some(on_hand) = on_hand else {
                return Err(CommerceError::ValidationError(
                    "Cannot create negative inventory".into(),
                ));
            };
            if on_hand + input.quantity < Decimal::ZERO {
                return Err(CommerceError::ValidationError(
                    "Adjustment would result in negative inventory".into(),
                ));
            }
        }
        super::stock_move::post(
            tx,
            &crate::stock_move::StockMove {
                id: Uuid::new_v4(),
                sku: &input.sku,
                lot_id: input.lot_id,
                from: (input.quantity < Decimal::ZERO).then_some(input.location_id),
                to: (input.quantity > Decimal::ZERO).then_some(input.location_id),
                quantity: input.quantity.abs(),
                release_reserved: Decimal::ZERO,
                reserve_received: Decimal::ZERO,
                movement_type: stateset_core::MovementType::Adjustment,
                lot_effect: crate::stock_move::LotEffect::Track,
                check_sellable: false,
                reference_type: input.reference_type.as_deref(),
                reference_id: input.reference_id,
                reference_label: None,
                reason: Some(&input.reason),
                performed_by: input.performed_by.as_deref(),
            },
            now,
        )
        .await?;
        let row = sqlx::query_as::<_, LocationInventoryRow>(
            "SELECT * FROM location_inventory WHERE location_id = $1 AND sku = $2 AND lot_id = $3",
        )
        .bind(input.location_id)
        .bind(&input.sku)
        .bind(Self::lot_key(input.lot_id))
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let inv = Self::row_to_location_inventory(row);
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "warehouse_inventory.adjusted",
                aggregate_type: "warehouse_location",
                aggregate_id: &input.location_id.to_string(),
                payload: serde_json::json!({
                    "location_id": input.location_id,
                    "sku": &input.sku,
                    "lot_id": input.lot_id.map(|l| l.to_string()),
                    "delta": input.quantity.to_string(),
                    "quantity_on_hand": inv.quantity_on_hand.to_string(),
                    "reference_type": &input.reference_type,
                    "reference_id": input.reference_id.map(|r| r.to_string()),
                }),
            },
        )
        .await?;
        Ok(inv)
    }

    pub async fn adjust_inventory_async(
        &self,
        input: AdjustLocationInventory,
    ) -> Result<LocationInventory> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let inv = Self::adjust_inventory_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(inv)
    }

    pub(super) async fn move_inventory_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: MoveInventory,
    ) -> Result<LocationMovement> {
        let now = Utc::now();
        let movement_id = Uuid::new_v4();
        super::stock_move::post(
            tx,
            &crate::stock_move::StockMove {
                id: movement_id,
                sku: &input.sku,
                lot_id: input.lot_id,
                from: Some(input.from_location_id),
                to: Some(input.to_location_id),
                quantity: input.quantity,
                release_reserved: Decimal::ZERO,
                reserve_received: Decimal::ZERO,
                movement_type: stateset_core::MovementType::Transfer,
                lot_effect: crate::stock_move::LotEffect::Track,
                check_sellable: true,
                reference_type: None,
                reference_id: None,
                reference_label: None,
                reason: input.reason.as_deref(),
                performed_by: input.performed_by.as_deref(),
            },
            now,
        )
        .await?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "warehouse_inventory.moved",
                aggregate_type: "warehouse_movement",
                aggregate_id: &movement_id.to_string(),
                payload: serde_json::json!({
                    "movement_id": movement_id.to_string(),
                    "from_location_id": input.from_location_id,
                    "to_location_id": input.to_location_id,
                    "sku": &input.sku,
                    "lot_id": input.lot_id.map(|l| l.to_string()),
                    "quantity": input.quantity.to_string(),
                }),
            },
        )
        .await?;
        Ok(LocationMovement {
            id: movement_id,
            movement_type: MovementType::Transfer,
            from_location_id: Some(input.from_location_id),
            to_location_id: Some(input.to_location_id),
            sku: input.sku,
            lot_id: input.lot_id,
            quantity: input.quantity,
            reference_type: None,
            reference_id: None,
            reason: input.reason,
            performed_by: input.performed_by,
            created_at: now,
        })
    }

    pub async fn move_inventory_async(&self, input: MoveInventory) -> Result<LocationMovement> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let movement = Self::move_inventory_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(movement)
    }
    pub async fn list_location_inventory_async(
        &self,
        filter: LocationInventoryFilter,
    ) -> Result<Vec<LocationInventory>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT li.* FROM location_inventory li");

        if filter.warehouse_id.is_some() {
            builder.push(" JOIN locations l ON li.location_id = l.id");
        }

        builder.push(" WHERE 1=1");

        if let Some(location_id) = filter.location_id {
            builder.push(" AND li.location_id = ").push_bind(location_id);
        }
        if let Some(warehouse_id) = filter.warehouse_id {
            builder.push(" AND l.warehouse_id = ").push_bind(warehouse_id);
        }
        if let Some(sku) = filter.sku {
            builder.push(" AND li.sku = ").push_bind(sku);
        }
        if let Some(lot_id) = filter.lot_id {
            builder.push(" AND li.lot_id = ").push_bind(lot_id);
        }
        if filter.has_quantity == Some(true) {
            builder.push(" AND li.quantity_on_hand > 0");
        }

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<LocationInventoryRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        Ok(rows.into_iter().map(Self::row_to_location_inventory).collect())
    }

    pub async fn get_movements_async(
        &self,
        filter: MovementFilter,
    ) -> Result<Vec<LocationMovement>> {
        let mut builder = movement_query("m.*", &filter);

        builder.push(" ORDER BY m.created_at DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<LocationMovementRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_movement).collect::<Result<Vec<_>>>()
    }

    pub async fn count_movements_async(&self, filter: MovementFilter) -> Result<u64> {
        let mut builder = movement_query("COUNT(*)", &filter);

        let row =
            builder.build_query_as::<(i64,)>().fetch_one(&self.pool).await.map_err(map_db_error)?;

        Ok(row.0 as u64)
    }

    pub async fn create_locations_batch_async(
        &self,
        inputs: Vec<CreateLocation>,
    ) -> Result<BatchResult<Location>> {
        validate_batch_size(&inputs)?;

        let mut result = BatchResult::new();

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_location_async(input).await {
                Ok(location) => result.record_success(location),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    pub async fn get_locations_batch_async(&self, ids: Vec<i32>) -> Result<Vec<Location>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM locations WHERE id IN (");
        {
            let mut separated = builder.separated(", ");
            for id in ids {
                separated.push_bind(id);
            }
        }
        builder.push(")");

        let rows = builder
            .build_query_as::<LocationRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_location).collect::<Result<Vec<_>>>()
    }

    // ========================================================================
    // Cycle counts
    // ========================================================================

    /// Parse a stored `cycle_counts.status` value.
    fn parse_cycle_count_status(raw: &str) -> Result<CycleCountStatus> {
        raw.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid cycle_count.status '{raw}': {e}"))
        })
    }

    fn row_to_cycle_count(row: CycleCountRow) -> Result<CycleCount> {
        let status = Self::parse_cycle_count_status(&row.status)?;
        Ok(CycleCount {
            id: row.id,
            warehouse_id: row.warehouse_id,
            location_id: row.location_id,
            status,
            scheduled_date: row.scheduled_date,
            counted_by: row.counted_by,
            lines: Vec::new(),
            created_at: row.created_at,
            updated_at: row.updated_at,
            completed_at: row.completed_at,
        })
    }

    fn row_to_cycle_count_line(row: CycleCountLineRow) -> CycleCountLine {
        let lot_id = if row.lot_id == Uuid::nil() { None } else { Some(row.lot_id) };
        CycleCountLine {
            id: row.id,
            cycle_count_id: row.cycle_count_id,
            sku: row.sku,
            lot_id,
            expected_quantity: row.expected_quantity,
            counted_quantity: row.counted_quantity,
            variance: row.variance,
        }
    }

    async fn load_cycle_count_lines<'e, E>(executor: E, id: Uuid) -> Result<Vec<CycleCountLine>>
    where
        E: sqlx::Executor<'e, Database = Postgres>,
    {
        let rows = sqlx::query_as::<_, CycleCountLineRow>(
            "SELECT * FROM cycle_count_lines WHERE cycle_count_id = $1 ORDER BY sku, lot_id",
        )
        .bind(id)
        .fetch_all(executor)
        .await
        .map_err(map_db_error)?;
        Ok(rows.into_iter().map(Self::row_to_cycle_count_line).collect())
    }

    pub async fn get_cycle_count_async(&self, id: Uuid) -> Result<Option<CycleCount>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::read_cycle_count_on(&mut conn, id).await
    }

    async fn read_cycle_count_on(
        conn: &mut sqlx::PgConnection,
        id: Uuid,
    ) -> Result<Option<CycleCount>> {
        let row = sqlx::query_as::<_, CycleCountRow>("SELECT * FROM cycle_counts WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(map_db_error)?;
        let Some(row) = row else { return Ok(None) };
        let mut cc = Self::row_to_cycle_count(row)?;
        cc.lines = Self::load_cycle_count_lines(conn, id).await?;
        Ok(Some(cc))
    }

    pub async fn create_cycle_count_async(&self, input: CreateCycleCount) -> Result<CycleCount> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::create_cycle_count_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn create_cycle_count_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateCycleCount,
    ) -> Result<CycleCount> {
        input.validate()?;
        let id = Uuid::new_v4();
        let now = Utc::now();

        sqlx::query(
            "INSERT INTO cycle_counts (id, warehouse_id, location_id, status, scheduled_date, counted_by, created_at, updated_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$7)",
        )
        .bind(id)
        .bind(input.warehouse_id)
        .bind(input.location_id)
        .bind(CycleCountStatus::Draft.to_string())
        .bind(input.scheduled_date)
        .bind(&input.counted_by)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        if let Some(location) = input.location_id
            && warehouse_of_location_pg(tx.as_mut(), location).await? != input.warehouse_id
        {
            return Err(CommerceError::ValidationError(
                "Cycle count location belongs to another warehouse".into(),
            ));
        }
        for line in &input.lines {
            let expected: Decimal = sqlx::query_scalar(
                "SELECT COALESCE(SUM(li.quantity_on_hand), 0) FROM location_inventory li
                 JOIN locations l ON l.id = li.location_id
                 WHERE l.warehouse_id = $1 AND ($2::integer IS NULL OR li.location_id = $2)
                   AND li.sku = $3 AND li.lot_id = $4",
            )
            .bind(input.warehouse_id)
            .bind(input.location_id)
            .bind(&line.sku)
            .bind(Self::lot_key(line.lot_id))
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            sqlx::query(
                "INSERT INTO cycle_count_lines (id, cycle_count_id, sku, lot_id, expected_quantity)
                 VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(id)
            .bind(&line.sku)
            .bind(Self::lot_key(line.lot_id))
            .bind(expected)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cycle_count.created",
                aggregate_type: "cycle_count",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "warehouse_id": input.warehouse_id,
                    "location_id": input.location_id,
                    "status": CycleCountStatus::Draft.to_string(),
                    "line_count": input.lines.len(),
                }),
            },
        )
        .await?;

        Self::read_cycle_count_on(tx.as_mut(), id).await?.ok_or_else(|| {
            CommerceError::DatabaseError("Failed to retrieve created cycle count".into())
        })
    }

    pub async fn list_cycle_counts_async(
        &self,
        filter: CycleCountFilter,
    ) -> Result<Vec<CycleCount>> {
        let mut builder = QueryBuilder::<Postgres>::new("SELECT * FROM cycle_counts WHERE 1=1");
        if let Some(warehouse_id) = filter.warehouse_id {
            builder.push(" AND warehouse_id = ").push_bind(warehouse_id);
        }
        if let Some(location_id) = filter.location_id {
            builder.push(" AND location_id = ").push_bind(location_id);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        let after_cursor = super::parse_after_cursor(filter.after_cursor.as_ref())?;
        if let Some((cursor_created, cursor_id)) = after_cursor {
            // Keyset cursor: (created_at, id) for stable DESC ordering
            builder
                .push(" AND (created_at < ")
                .push_bind(cursor_created)
                .push(" OR (created_at = ")
                .push_bind(cursor_created)
                .push(" AND id < ")
                .push_bind(cursor_id)
                .push("))");
        }
        builder.push(" ORDER BY created_at DESC, id DESC");
        builder
            .push(" LIMIT ")
            .push_bind(i64::from(filter.limit.unwrap_or(50).min(super::MAX_LIST_LIMIT)));
        // Offset pagination applies only in non-cursor mode.
        let offset = if after_cursor.is_none() { i64::from(filter.offset.unwrap_or(0)) } else { 0 };
        builder.push(" OFFSET ").push_bind(offset);

        let rows = builder
            .build_query_as::<CycleCountRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        let mut counts =
            rows.into_iter().map(Self::row_to_cycle_count).collect::<Result<Vec<_>>>()?;
        for cc in &mut counts {
            cc.lines = Self::load_cycle_count_lines(&self.pool, cc.id).await?;
        }
        Ok(counts)
    }

    /// Update a cycle count's status after verifying the transition is legal.
    ///
    /// The status read locks the header row (`FOR UPDATE`) inside the same
    /// transaction as the write, and the `UPDATE` re-asserts the observed
    /// status: without both, two concurrent `start_cycle_count` calls (or a
    /// `cancel` racing a `complete`) each read `draft`, each passed
    /// `can_transition_to` and each wrote a status. SQLite gets the same
    /// guarantee from an IMMEDIATE write transaction.
    async fn transition_cycle_count_async(
        &self,
        id: Uuid,
        next: CycleCountStatus,
    ) -> Result<CycleCount> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::transition_cycle_count_tx(&mut tx, id, next).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn transition_cycle_count_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        next: CycleCountStatus,
    ) -> Result<CycleCount> {
        let current_status: String =
            sqlx::query_scalar("SELECT status FROM cycle_counts WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let current = Self::parse_cycle_count_status(&current_status)?;
        if !current.can_transition_to(next) {
            return Err(CommerceError::ValidationError(format!(
                "cannot transition cycle count from {current} to {next}"
            )));
        }
        let changed = sqlx::query(
            "UPDATE cycle_counts SET status = $1, updated_at = $2 WHERE id = $3 AND status = $4",
        )
        .bind(next.to_string())
        .bind(Utc::now())
        .bind(id)
        .bind(current_status)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if changed == 0 {
            return Err(CommerceError::Conflict(format!(
                "cycle count {id} is no longer in status {current}"
            )));
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cycle_count.status_changed",
                aggregate_type: "cycle_count",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "from_status": current.to_string(),
                    "to_status": next.to_string(),
                }),
            },
        )
        .await?;

        Self::read_cycle_count_on(tx.as_mut(), id).await?.ok_or_else(|| {
            CommerceError::DatabaseError("Failed to retrieve updated cycle count".into())
        })
    }

    /// Start a draft cycle count (`draft` → `in_progress`) (async).
    pub async fn start_cycle_count_async(&self, id: Uuid) -> Result<CycleCount> {
        self.transition_cycle_count_async(id, CycleCountStatus::InProgress).await
    }

    /// Cancel a draft or in-progress cycle count (async). No adjustments are applied.
    pub async fn cancel_cycle_count_async(&self, id: Uuid) -> Result<CycleCount> {
        self.transition_cycle_count_async(id, CycleCountStatus::Cancelled).await
    }

    pub async fn record_cycle_counts_async(
        &self,
        id: Uuid,
        counts: Vec<RecordCycleCountLine>,
    ) -> Result<CycleCount> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::record_cycle_counts_tx(&mut tx, id, &counts).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn record_cycle_counts_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        counts: &[RecordCycleCountLine],
    ) -> Result<CycleCount> {
        for count in counts {
            count.validate()?;
        }

        // The status guard is read INSIDE the transaction, under a header row
        // lock, and the header touch re-asserts `in_progress`: reading the
        // status on a pooled connection and only then opening the transaction
        // let a concurrent `complete_cycle_count` land in between, so counts
        // were recorded onto an already-completed count whose variances had
        // already been applied to stock.
        let current_status: String =
            sqlx::query_scalar("SELECT status FROM cycle_counts WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        if Self::parse_cycle_count_status(&current_status)? != CycleCountStatus::InProgress {
            return Err(CommerceError::ValidationError(format!(
                "counts can only be recorded on an in_progress cycle count (status: {current_status})"
            )));
        }
        let lines = Self::load_cycle_count_lines(tx.as_mut(), id).await?;

        for count in counts {
            let line = lines
                .iter()
                .find(|l| l.sku == count.sku && l.lot_id == count.lot_id)
                .ok_or_else(|| {
                    CommerceError::ValidationError(format!(
                        "cycle count has no line for sku {} (lot: {:?})",
                        count.sku, count.lot_id
                    ))
                })?;
            let variance = count.counted_quantity - line.expected_quantity;
            sqlx::query(
                "UPDATE cycle_count_lines SET counted_quantity = $1, variance = $2
                 WHERE cycle_count_id = $3 AND sku = $4 AND lot_id = $5",
            )
            .bind(count.counted_quantity)
            .bind(variance)
            .bind(id)
            .bind(&count.sku)
            .bind(Self::lot_key(count.lot_id))
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }
        let changed =
            sqlx::query("UPDATE cycle_counts SET updated_at = $1 WHERE id = $2 AND status = $3")
                .bind(Utc::now())
                .bind(id)
                .bind(CycleCountStatus::InProgress.to_string())
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .rows_affected();
        if changed == 0 {
            return Err(CommerceError::Conflict(format!(
                "cycle count {id} is no longer in status {}",
                CycleCountStatus::InProgress
            )));
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cycle_count.counts_recorded",
                aggregate_type: "cycle_count",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "line_count": counts.len(),
                }),
            },
        )
        .await?;

        Self::read_cycle_count_on(tx.as_mut(), id).await?.ok_or_else(|| {
            CommerceError::DatabaseError("Failed to retrieve updated cycle count".into())
        })
    }

    pub async fn complete_cycle_count_async(&self, id: Uuid) -> Result<CycleCount> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let value = Self::complete_cycle_count_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(value)
    }

    pub(super) async fn complete_cycle_count_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<CycleCount> {
        let now = Utc::now();

        // The status guard, the variance adjustments and the status flip all
        // live in ONE transaction, with the header row locked `FOR UPDATE`
        // before the guard and the status re-asserted on the final `UPDATE`.
        // Reading the status outside the transaction let every racing caller
        // pass `can_transition_to` and each apply the same variance adjustment,
        // multiplying stock. SQLite already read the status inside its
        // IMMEDIATE transaction; this brings Postgres to parity.

        let current_status: String =
            sqlx::query_scalar("SELECT status FROM cycle_counts WHERE id = $1 FOR UPDATE")
                .bind(id)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .ok_or(CommerceError::NotFound)?;
        let current = Self::parse_cycle_count_status(&current_status)?;
        if !current.can_transition_to(CycleCountStatus::Completed) {
            return Err(CommerceError::ValidationError(format!(
                "cannot complete cycle count in status {current}"
            )));
        }

        let header = sqlx::query_as::<_, CycleCountRow>("SELECT * FROM cycle_counts WHERE id = $1")
            .bind(id)
            .fetch_optional(tx.as_mut())
            .await
            .map_err(map_db_error)?
            .ok_or(CommerceError::NotFound)?;
        let mut existing = Self::row_to_cycle_count(header)?;
        existing.lines = Self::load_cycle_count_lines(tx.as_mut(), id).await?;

        for line in &existing.lines {
            let counted = line.counted_quantity.ok_or_else(|| {
                CommerceError::ValidationError(format!(
                    "cycle count line for sku {} has no recorded count",
                    line.sku
                ))
            })?;
            let location_id = existing.location_id.ok_or_else(|| {
                CommerceError::ValidationError(
                    "Completing a cycle count requires a single location".into(),
                )
            })?;
            if warehouse_of_location_pg(tx.as_mut(), location_id).await? != existing.warehouse_id {
                return Err(CommerceError::ValidationError(
                    "Cycle count location belongs to another warehouse".into(),
                ));
            }
            // Lock even the first balance for this location/SKU/lot.
            sqlx::query("INSERT INTO location_inventory (location_id, sku, lot_id, quantity_on_hand, quantity_reserved, updated_at)
                VALUES ($1, $2, $3, 0, 0, $4) ON CONFLICT (location_id, sku, lot_id) DO NOTHING")
                .bind(location_id).bind(&line.sku).bind(Self::lot_key(line.lot_id)).bind(now)
                .execute(tx.as_mut()).await.map_err(map_db_error)?;
            let current: Decimal = sqlx::query_scalar(
                "SELECT quantity_on_hand FROM location_inventory WHERE location_id = $1 AND sku = $2 AND lot_id = $3 FOR UPDATE"
            ).bind(location_id).bind(&line.sku).bind(Self::lot_key(line.lot_id))
                .fetch_one(tx.as_mut()).await.map_err(map_db_error)?;
            let variance = counted - current;
            sqlx::query("UPDATE cycle_count_lines SET variance = $1 WHERE id = $2")
                .bind(variance)
                .bind(line.id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;
            if variance.is_zero() {
                continue;
            }
            super::stock_move::post(
                tx,
                &crate::stock_move::StockMove {
                    id: Uuid::new_v4(),
                    sku: &line.sku,
                    lot_id: line.lot_id,
                    from: (variance < Decimal::ZERO).then_some(location_id),
                    to: (variance > Decimal::ZERO).then_some(location_id),
                    quantity: variance.abs(),
                    release_reserved: Decimal::ZERO,
                    reserve_received: Decimal::ZERO,
                    movement_type: stateset_core::MovementType::CycleCount,
                    lot_effect: crate::stock_move::LotEffect::Track,
                    check_sellable: false,
                    reference_type: Some("cycle_count"),
                    reference_id: Some(id),
                    reference_label: None,
                    reason: Some("Cycle count variance"),
                    performed_by: existing.counted_by.as_deref(),
                },
                now,
            )
            .await?;
        }

        let changed = sqlx::query(
            "UPDATE cycle_counts SET status = $1, updated_at = $2, completed_at = $2
             WHERE id = $3 AND status = $4",
        )
        .bind(CycleCountStatus::Completed.to_string())
        .bind(now)
        .bind(id)
        .bind(current_status)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if changed == 0 {
            return Err(CommerceError::Conflict(format!(
                "cycle count {id} is no longer in status {current}"
            )));
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cycle_count.completed",
                aggregate_type: "cycle_count",
                aggregate_id: &id.to_string(),
                payload: serde_json::json!({
                    "id": id.to_string(),
                    "warehouse_id": existing.warehouse_id,
                    "location_id": existing.location_id,
                    "status": CycleCountStatus::Completed.to_string(),
                    "line_count": existing.lines.len(),
                }),
            },
        )
        .await?;

        Self::read_cycle_count_on(tx.as_mut(), id).await?.ok_or_else(|| {
            CommerceError::DatabaseError("Failed to retrieve completed cycle count".into())
        })
    }
}

impl WarehouseRepository for PgWarehouseRepository {
    fn create_warehouse(&self, input: CreateWarehouse) -> Result<Warehouse> {
        block_on(self.create_warehouse_async(input))
    }

    fn get_warehouse(&self, id: i32) -> Result<Option<Warehouse>> {
        block_on(self.get_warehouse_async(id))
    }

    fn get_warehouse_by_code(&self, code: &str) -> Result<Option<Warehouse>> {
        block_on(self.get_warehouse_by_code_async(code))
    }

    fn update_warehouse(&self, id: i32, input: UpdateWarehouse) -> Result<Warehouse> {
        block_on(self.update_warehouse_async(id, input))
    }

    fn list_warehouses(&self, filter: WarehouseFilter) -> Result<Vec<Warehouse>> {
        block_on(self.list_warehouses_async(filter))
    }

    fn delete_warehouse(&self, id: i32) -> Result<()> {
        block_on(self.delete_warehouse_async(id))
    }

    fn count_warehouses(&self, filter: WarehouseFilter) -> Result<u64> {
        block_on(self.count_warehouses_async(filter))
    }

    fn create_zone(&self, input: CreateZone) -> Result<Zone> {
        block_on(self.create_zone_async(input))
    }

    fn get_zone(&self, id: i32) -> Result<Option<Zone>> {
        block_on(self.get_zone_async(id))
    }

    fn get_zones(&self, warehouse_id: i32) -> Result<Vec<Zone>> {
        block_on(self.get_zones_async(warehouse_id))
    }

    fn update_zone(&self, id: i32, input: UpdateZone) -> Result<Zone> {
        block_on(self.update_zone_async(id, input))
    }

    fn delete_zone(&self, id: i32) -> Result<()> {
        block_on(self.delete_zone_async(id))
    }

    fn create_location(&self, input: CreateLocation) -> Result<Location> {
        block_on(self.create_location_async(input))
    }

    fn get_location(&self, id: i32) -> Result<Option<Location>> {
        block_on(self.get_location_async(id))
    }

    fn get_location_by_code(&self, warehouse_id: i32, code: &str) -> Result<Option<Location>> {
        block_on(self.get_location_by_code_async(warehouse_id, code))
    }

    fn update_location(&self, id: i32, input: UpdateLocation) -> Result<Location> {
        block_on(self.update_location_async(id, input))
    }

    fn list_locations(&self, filter: LocationFilter) -> Result<Vec<Location>> {
        block_on(self.list_locations_async(filter))
    }

    fn delete_location(&self, id: i32) -> Result<()> {
        block_on(self.delete_location_async(id))
    }

    fn count_locations(&self, filter: LocationFilter) -> Result<u64> {
        block_on(self.count_locations_async(filter))
    }

    fn get_locations_for_warehouse(&self, warehouse_id: i32) -> Result<Vec<Location>> {
        block_on(self.get_locations_for_warehouse_async(warehouse_id))
    }

    fn get_pickable_locations(&self, warehouse_id: i32, sku: &str) -> Result<Vec<Location>> {
        block_on(self.get_pickable_locations_async(warehouse_id, sku))
    }

    fn get_receivable_locations(&self, warehouse_id: i32) -> Result<Vec<Location>> {
        block_on(self.get_receivable_locations_async(warehouse_id))
    }

    fn get_location_inventory(&self, location_id: i32) -> Result<Vec<LocationInventory>> {
        block_on(self.get_location_inventory_async(location_id))
    }

    fn get_inventory_for_sku(
        &self,
        warehouse_id: i32,
        sku: &str,
    ) -> Result<Vec<LocationInventory>> {
        block_on(self.get_inventory_for_sku_async(warehouse_id, sku))
    }

    fn adjust_inventory(&self, input: AdjustLocationInventory) -> Result<LocationInventory> {
        block_on(self.adjust_inventory_async(input))
    }

    fn move_inventory(&self, input: MoveInventory) -> Result<LocationMovement> {
        block_on(self.move_inventory_async(input))
    }

    fn list_location_inventory(
        &self,
        filter: LocationInventoryFilter,
    ) -> Result<Vec<LocationInventory>> {
        block_on(self.list_location_inventory_async(filter))
    }

    fn get_movements(&self, filter: MovementFilter) -> Result<Vec<LocationMovement>> {
        block_on(self.get_movements_async(filter))
    }

    fn count_movements(&self, filter: MovementFilter) -> Result<u64> {
        block_on(self.count_movements_async(filter))
    }

    fn create_locations_batch(&self, inputs: Vec<CreateLocation>) -> Result<BatchResult<Location>> {
        block_on(self.create_locations_batch_async(inputs))
    }

    fn get_locations_batch(&self, ids: Vec<i32>) -> Result<Vec<Location>> {
        block_on(self.get_locations_batch_async(ids))
    }

    fn create_cycle_count(&self, input: CreateCycleCount) -> Result<CycleCount> {
        block_on(self.create_cycle_count_async(input))
    }

    fn get_cycle_count(&self, id: Uuid) -> Result<Option<CycleCount>> {
        block_on(self.get_cycle_count_async(id))
    }

    fn list_cycle_counts(&self, filter: CycleCountFilter) -> Result<Vec<CycleCount>> {
        block_on(self.list_cycle_counts_async(filter))
    }

    fn start_cycle_count(&self, id: Uuid) -> Result<CycleCount> {
        block_on(self.start_cycle_count_async(id))
    }

    fn record_cycle_counts(
        &self,
        id: Uuid,
        counts: Vec<RecordCycleCountLine>,
    ) -> Result<CycleCount> {
        block_on(self.record_cycle_counts_async(id, counts))
    }

    fn complete_cycle_count(&self, id: Uuid) -> Result<CycleCount> {
        block_on(self.complete_cycle_count_async(id))
    }

    fn cancel_cycle_count(&self, id: Uuid) -> Result<CycleCount> {
        block_on(self.cancel_cycle_count_async(id))
    }
}
