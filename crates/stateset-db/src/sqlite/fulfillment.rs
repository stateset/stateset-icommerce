//! SQLite implementation for fulfillment (pick/pack/ship) management

use crate::sqlite::{
    map_db_error, parse_datetime_opt_row, parse_datetime_row, parse_decimal_opt_row,
    parse_decimal_row, parse_enum_row, parse_uuid, parse_uuid_opt_row, parse_uuid_row,
    with_immediate_transaction,
};
use chrono::Utc;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{OptionalExtension, params};
use rust_decimal::Decimal;
use uuid::Uuid;

use stateset_core::{
    AddCarton, AddCartonItem, BatchResult, Carton, CartonItem, CommerceError, CompletePick,
    CompleteShip, CreatePackTask, CreatePickTask, CreateShipTask, CreateWave, FulfillmentId,
    FulfillmentRepository, OrderId, OrderItemId, PackStatus, PackTask, PackTaskFilter, PickStatus,
    PickTask, PickTaskFilter, Result, ShipStatus, ShipTask, ShipTaskFilter, ShipmentId, Wave,
    WaveFilter, WaveStatus, generate_carton_number, generate_wave_number,
};

#[derive(Debug)]
pub struct SqliteFulfillmentRepository {
    pool: Pool<SqliteConnectionManager>,
}

impl SqliteFulfillmentRepository {
    pub(super) fn cancel_pick_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<PickTask> {
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE pick_tasks SET status = ?1
             WHERE id = ?2 AND status IN ('pending', 'assigned', 'in_progress')",
            params![PickStatus::Cancelled.to_string(), id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "pick_tasks",
                "pick task",
                &id_str,
                "cancel",
            ));
        }
        let pick = Self::read_pick_by_id_tx(tx, &id_str)?;
        // A cancelled pick no longer counts toward the wave's workload.
        if let Some(wave_id) = pick.wave_id {
            tx.execute(
                "UPDATE waves SET pick_count = MAX(pick_count - 1, 0) WHERE id = ?1",
                params![wave_id.to_string()],
            )?;
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "pick_task.cancelled",
                aggregate_type: "pick_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pick_task_id": &id_str,
                    "wave_id": pick.wave_id.map(|w| w.to_string()),
                    "order_id": pick.order_id.to_string(),
                    "warehouse_id": pick.warehouse_id,
                    "status": pick.status.to_string(),
                }),
            },
        )?;
        Ok(pick)
    }

    pub(super) fn start_pick_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<PickTask> {
        let now = Utc::now().to_rfc3339();
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE pick_tasks SET status = ?1, started_at = ?2
             WHERE id = ?3 AND status IN ('pending', 'assigned')",
            params![PickStatus::InProgress.to_string(), now, id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(tx, "pick_tasks", "pick task", &id_str, "start"));
        }
        let pick = Self::read_pick_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "pick_task.started",
                aggregate_type: "pick_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pick_task_id": &id_str,
                    "wave_id": pick.wave_id.map(|w| w.to_string()),
                    "order_id": pick.order_id.to_string(),
                    "warehouse_id": pick.warehouse_id,
                    "status": pick.status.to_string(),
                }),
            },
        )?;
        Ok(pick)
    }

    pub(super) fn assign_pick_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        assigned_to: &str,
    ) -> rusqlite::Result<PickTask> {
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE pick_tasks SET assigned_to = ?1, status = ?2
             WHERE id = ?3 AND status IN ('pending', 'assigned')",
            params![assigned_to, PickStatus::Assigned.to_string(), id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "pick_tasks",
                "pick task",
                &id_str,
                "assign",
            ));
        }
        let pick = Self::read_pick_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "pick_task.assigned",
                aggregate_type: "pick_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pick_task_id": &id_str,
                    "wave_id": pick.wave_id.map(|w| w.to_string()),
                    "order_id": pick.order_id.to_string(),
                    "warehouse_id": pick.warehouse_id,
                    "status": pick.status.to_string(),
                }),
            },
        )?;
        Ok(pick)
    }

    pub(super) fn cancel_wave_tx(
        tx: &rusqlite::Transaction<'_>,
        id: FulfillmentId,
    ) -> rusqlite::Result<Wave> {
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE waves SET status = ?1
             WHERE id = ?2 AND status IN ('draft', 'released', 'in_progress')",
            params![WaveStatus::Cancelled.to_string(), id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(tx, "waves", "wave", &id_str, "cancel"));
        }
        let wave = Self::read_wave_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "wave.cancelled",
                aggregate_type: "wave",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "wave_id": &id_str,
                    "wave_number": &wave.wave_number,
                    "warehouse_id": wave.warehouse_id,
                    "status": wave.status.to_string(),
                }),
            },
        )?;
        Ok(wave)
    }

    pub(super) fn complete_wave_tx(
        tx: &rusqlite::Transaction<'_>,
        id: FulfillmentId,
    ) -> rusqlite::Result<Wave> {
        let now = Utc::now().to_rfc3339();
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE waves SET status = ?1, completed_at = ?2
             WHERE id = ?3 AND status IN ('released', 'in_progress')
               AND NOT EXISTS (
                   SELECT 1 FROM pick_tasks
                   WHERE wave_id = waves.id
                     AND status IN ('pending', 'assigned', 'in_progress'))",
            params![WaveStatus::Completed.to_string(), now, id_str],
        )?;
        if changed == 0 {
            let open: i64 = tx.query_row(
                "SELECT COUNT(*) FROM pick_tasks WHERE wave_id = ?1
                 AND status IN ('pending', 'assigned', 'in_progress')",
                params![id_str],
                |row| row.get(0),
            )?;
            let status: Option<String> = tx
                .query_row("SELECT status FROM waves WHERE id = ?1", params![id_str], |row| {
                    row.get(0)
                })
                .ok();
            if open > 0 && matches!(status.as_deref(), Some("released" | "in_progress")) {
                return Err(Self::smuggle(CommerceError::ValidationError(format!(
                    "cannot complete wave {id_str}: {open} pick task(s) still open"
                ))));
            }
            return Err(Self::transition_conflict(tx, "waves", "wave", &id_str, "complete"));
        }
        let wave = Self::read_wave_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "wave.completed",
                aggregate_type: "wave",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "wave_id": &id_str,
                    "wave_number": &wave.wave_number,
                    "warehouse_id": wave.warehouse_id,
                    "status": wave.status.to_string(),
                    "pick_count": wave.pick_count,
                    "completed_pick_count": wave.completed_pick_count,
                }),
            },
        )?;
        Ok(wave)
    }

    pub(super) fn release_wave_tx(
        tx: &rusqlite::Transaction<'_>,
        id: FulfillmentId,
    ) -> rusqlite::Result<Wave> {
        let now = Utc::now().to_rfc3339();
        let id_str = id.to_string();

        let changed = tx.execute(
            "UPDATE waves SET status = ?1, started_at = ?2
             WHERE id = ?3 AND status = 'draft'",
            params![WaveStatus::Released.to_string(), now, id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(tx, "waves", "wave", &id_str, "release"));
        }
        let wave = Self::read_wave_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "wave.released",
                aggregate_type: "wave",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "wave_id": &id_str,
                    "wave_number": &wave.wave_number,
                    "warehouse_id": wave.warehouse_id,
                    "status": wave.status.to_string(),
                }),
            },
        )?;
        Ok(wave)
    }

    pub(super) fn create_wave_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateWave,
    ) -> rusqlite::Result<Wave> {
        let now = Utc::now().to_rfc3339();
        let id = FulfillmentId::new();
        let id_str = id.to_string();
        let wave_number = generate_wave_number();
        let order_count = input.order_ids.len() as i32;

        // The wave header and its `wave_orders` rows are one document: writing
        // them on a bare connection let a mid-loop failure leave a wave whose
        // `order_count` does not match the orders actually attached to it.
        // Every order on the wave must exist; `wave_orders` has no FK to
        // `orders`, so an unknown id would otherwise be accepted and
        // counted. Checked before the header write so nothing lands.
        for order_id in &input.order_ids {
            let exists: Option<i32> = tx
                .query_row(
                    "SELECT 1 FROM orders WHERE id = ?1",
                    params![order_id.to_string()],
                    |row| row.get(0),
                )
                .optional()?;
            if exists.is_none() {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    CommerceError::OrderNotFound(order_id.into_uuid()),
                )));
            }
        }

        tx.execute(
            "INSERT INTO waves (id, wave_number, warehouse_id, status, order_count, priority, notes, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![
                id_str,
                wave_number,
                input.warehouse_id,
                WaveStatus::Draft.to_string(),
                order_count,
                input.priority.unwrap_or(0),
                input.notes,
                input.created_by,
                now,
            ],
        )?;

        // Add order associations
        for order_id in &input.order_ids {
            tx.execute(
                "INSERT INTO wave_orders (wave_id, order_id) VALUES (?1, ?2)",
                params![id_str, order_id.to_string()],
            )?;
        }

        let wave = Self::read_wave_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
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
        )?;
        Ok(wave)
    }

    pub(super) fn complete_pick_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CompletePick,
    ) -> rusqlite::Result<PickTask> {
        let now = Utc::now().to_rfc3339();
        let short_qty = input.quantity_short.unwrap_or(Decimal::ZERO);
        let status =
            if short_qty > Decimal::ZERO { PickStatus::Short } else { PickStatus::Completed };
        let pick_id_str = input.pick_id.to_string();

        let (status_str, requested_str): (String, String) = tx
            .query_row(
                "SELECT status, quantity_requested FROM pick_tasks WHERE id = ?1",
                params![pick_id_str],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => {
                    rusqlite::Error::ToSqlConversionFailure(Box::new(CommerceError::NotFound))
                }
                other => other,
            })?;
        let current_status: PickStatus = parse_enum_row(&status_str, "pick_task", "status")?;
        let requested = parse_decimal_row(&requested_str, "pick_task", "quantity_requested")?;

        if matches!(current_status, PickStatus::Completed | PickStatus::Short) {
            return Self::read_pick_by_id_tx(tx, &pick_id_str);
        }
        if current_status == PickStatus::Cancelled {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                CommerceError::ValidationError("Cannot complete a cancelled pick task".into()),
            )));
        }
        if input.quantity_picked < Decimal::ZERO
            || short_qty < Decimal::ZERO
            || input.quantity_picked > requested
            || short_qty > requested - input.quantity_picked
        {
            return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                CommerceError::ValidationError(format!(
                    "Picked and short quantities must be nonnegative and total at most {} for pick task {}",
                    requested, input.pick_id
                )),
            )));
        }

        tx.execute(
            "UPDATE pick_tasks SET status = ?1, quantity_picked = ?2, quantity_short = ?3,
             lot_id = COALESCE(?4, lot_id), serial_number = COALESCE(?5, serial_number),
             completed_at = ?6 WHERE id = ?7",
            params![
                status.to_string(),
                input.quantity_picked.to_string(),
                short_qty.to_string(),
                input.lot_id.map(|id| id.to_string()),
                &input.serial_number,
                now,
                pick_id_str,
            ],
        )?;

        let pick = Self::read_pick_by_id_tx(tx, &pick_id_str)?;
        super::stock_guard::ensure_pick_location(tx, pick.warehouse_id, pick.source_location_id)
            .map_err(Self::smuggle)?;
        super::stock_guard::ensure_sellable(
            tx,
            &pick.sku,
            pick.lot_id,
            pick.serial_number.as_deref(),
            Some(pick.source_location_id),
        )
        .map_err(Self::smuggle)?;
        if let Some(wave_id) = pick.wave_id {
            tx.execute(
                "UPDATE waves SET completed_pick_count = completed_pick_count + 1 WHERE id = ?1",
                params![wave_id.to_string()],
            )?;
        }
        super::stock_custody::pick(tx, &pick, &now)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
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
        )?;
        Ok(pick)
    }

    pub(super) fn report_short_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        short_qty: Decimal,
        reason: &str,
    ) -> rusqlite::Result<PickTask> {
        let id_str = id.to_string();
        let now = Utc::now().to_rfc3339();

        let (status_raw, requested_raw, picked_raw): (String, String, String) = tx
            .query_row(
                "SELECT status, quantity_requested, quantity_picked FROM pick_tasks WHERE id = ?1",
                params![id_str],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Self::smuggle(CommerceError::NotFound),
                other => other,
            })?;
        if !matches!(status_raw.as_str(), "pending" | "assigned" | "in_progress") {
            return Err(Self::transition_conflict(
                tx,
                "pick_tasks",
                "pick task",
                &id_str,
                "report a shortage on",
            ));
        }
        let requested = parse_decimal_row(&requested_raw, "pick_task", "quantity_requested")?;
        let picked = parse_decimal_row(&picked_raw, "pick_task", "quantity_picked")?;
        if short_qty < Decimal::ZERO
            || picked < Decimal::ZERO
            || picked > requested
            || short_qty > requested - picked
        {
            return Err(Self::smuggle(CommerceError::ValidationError(
                "Short quantity must be nonnegative and fit the unpicked request".into(),
            )));
        }
        let changed = tx.execute(
            "UPDATE pick_tasks SET status = ?1, quantity_short = ?2, notes = ?3,
             completed_at = ?4
             WHERE id = ?5 AND status IN ('pending', 'assigned', 'in_progress')",
            params![PickStatus::Short.to_string(), short_qty.to_string(), reason, now, id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "pick_tasks",
                "pick task",
                &id_str,
                "report a shortage on",
            ));
        }

        let pick = Self::read_pick_by_id_tx(tx, &id_str)?;
        if let Some(wave_id) = pick.wave_id {
            tx.execute(
                "UPDATE waves SET completed_pick_count = completed_pick_count + 1 WHERE id = ?1",
                params![wave_id.to_string()],
            )?;
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "pick_task.short_reported",
                aggregate_type: "pick_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pick_task_id": &id_str,
                    "wave_id": pick.wave_id.map(|w| w.to_string()),
                    "order_id": pick.order_id.to_string(),
                    "warehouse_id": pick.warehouse_id,
                    "sku": &pick.sku,
                    "quantity_short": pick.quantity_short.to_string(),
                    "status": pick.status.to_string(),
                }),
            },
        )?;
        Ok(pick)
    }

    pub(super) fn create_pack_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreatePackTask,
    ) -> rusqlite::Result<PackTask> {
        let now = Utc::now().to_rfc3339();
        let id = Uuid::new_v4();
        let id_str = id.to_string();

        tx.execute(
            "INSERT INTO pack_tasks (id, order_id, status, notes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![
                id_str,
                input.order_id.to_string(),
                PackStatus::Pending.to_string(),
                &input.notes,
                now,
            ],
        )?;

        let pack = Self::read_pack_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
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
        )?;
        Ok(pack)
    }

    pub(super) fn assign_pack_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        assigned_to: &str,
    ) -> rusqlite::Result<PackTask> {
        let id_str = id.to_string();
        let changed = tx.execute(
            "UPDATE pack_tasks SET assigned_to = ?1, status = ?2
             WHERE id = ?3 AND status IN ('pending', 'ready_to_pack', 'assigned')",
            params![assigned_to, PackStatus::Assigned.to_string(), id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "pack_tasks",
                "pack task",
                &id_str,
                "assign",
            ));
        }
        let pack = Self::read_pack_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "pack_task.assigned",
                aggregate_type: "pack_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pack_task_id": &id_str,
                    "order_id": pack.order_id.to_string(),
                    "status": pack.status.to_string(),
                }),
            },
        )?;
        Ok(pack)
    }

    pub(super) fn start_pack_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<PackTask> {
        let now = Utc::now().to_rfc3339();
        let id_str = id.to_string();
        let changed = tx.execute(
            "UPDATE pack_tasks SET status = ?1, started_at = ?2
             WHERE id = ?3 AND status IN ('pending', 'ready_to_pack', 'assigned')",
            params![PackStatus::InProgress.to_string(), now, id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(tx, "pack_tasks", "pack task", &id_str, "start"));
        }
        let pack = Self::read_pack_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "pack_task.started",
                aggregate_type: "pack_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pack_task_id": &id_str,
                    "order_id": pack.order_id.to_string(),
                    "status": pack.status.to_string(),
                }),
            },
        )?;
        Ok(pack)
    }

    pub(super) fn complete_pack_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<PackTask> {
        let now = Utc::now().to_rfc3339();
        let id_str = id.to_string();
        let changed = tx.execute(
            "UPDATE pack_tasks SET status = ?1, completed_at = ?2
             WHERE id = ?3 AND status IN ('pending', 'ready_to_pack', 'assigned', 'in_progress')",
            params![PackStatus::Completed.to_string(), now, id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "pack_tasks",
                "pack task",
                &id_str,
                "complete",
            ));
        }
        let pack = Self::read_pack_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "pack_task.completed",
                aggregate_type: "pack_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pack_task_id": &id_str,
                    "order_id": pack.order_id.to_string(),
                    "carton_count": pack.carton_count,
                    "status": pack.status.to_string(),
                }),
            },
        )?;
        Ok(pack)
    }

    pub(super) fn add_carton_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &AddCarton,
    ) -> rusqlite::Result<Carton> {
        let now = Utc::now().to_rfc3339();
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let pack_task_id = input.pack_task_id.to_string();
        let carton_number = generate_carton_number();

        Self::ensure_pack_open_tx(tx, &pack_task_id, "add a carton to")?;

        tx.execute(
            "INSERT INTO cartons (id, pack_task_id, carton_number, package_type, weight_kg, length_cm, width_cm, height_cm, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id_str,
                pack_task_id,
                carton_number,
                input.package_type.to_string(),
                input.weight_kg.map(|d| d.to_string()),
                input.length_cm.map(|d| d.to_string()),
                input.width_cm.map(|d| d.to_string()),
                input.height_cm.map(|d| d.to_string()),
                now,
            ],
        )?;

        tx.execute(
            "UPDATE pack_tasks SET carton_count = carton_count + 1 WHERE id = ?1",
            params![pack_task_id],
        )?;

        let carton = Self::read_carton_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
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
        )?;
        Ok(carton)
    }

    pub(super) fn add_carton_item_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &AddCartonItem,
    ) -> rusqlite::Result<CartonItem> {
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let carton_id = input.carton_id.to_string();

        let pack_task_id: String = tx
            .query_row(
                "SELECT pack_task_id FROM cartons WHERE id = ?1",
                params![carton_id],
                |row| row.get(0),
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Self::smuggle(CommerceError::NotFound),
                other => other,
            })?;
        Self::ensure_pack_open_tx(tx, &pack_task_id, "add carton items to")?;

        tx.execute(
            "INSERT INTO carton_items (id, carton_id, sku, quantity, lot_id, serial_number)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id_str,
                carton_id,
                &input.sku,
                input.quantity.to_string(),
                input.lot_id.map(|id| id.to_string()),
                &input.serial_number,
            ],
        )?;

        let item = {
            let mut stmt = tx.prepare("SELECT * FROM carton_items WHERE id = ?1")?;
            let mut rows = stmt.query(params![id_str])?;
            match rows.next()? {
                Some(row) => Self::row_to_carton_item(row)?,
                None => {
                    return Err(Self::smuggle(CommerceError::DatabaseError(
                        "Failed to create carton item".into(),
                    )));
                }
            }
        };
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "carton.item_added",
                aggregate_type: "carton",
                aggregate_id: &carton_id,
                payload: serde_json::json!({
                    "carton_item_id": &id_str,
                    "carton_id": &carton_id,
                    "pack_task_id": &pack_task_id,
                    "sku": &item.sku,
                    "quantity": item.quantity.to_string(),
                    "lot_id": item.lot_id.map(|id| id.to_string()),
                }),
            },
        )?;
        Ok(item)
    }

    pub(super) fn mark_label_printed_tx(
        tx: &rusqlite::Transaction<'_>,
        carton_id: Uuid,
    ) -> rusqlite::Result<Carton> {
        let id_str = carton_id.to_string();
        let changed =
            tx.execute("UPDATE cartons SET label_printed = 1 WHERE id = ?1", params![id_str])?;
        if changed == 0 {
            return Err(Self::smuggle(CommerceError::NotFound));
        }
        let carton = Self::read_carton_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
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
        )?;
        Ok(carton)
    }

    pub(super) fn cancel_pack_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<PackTask> {
        let id_str = id.to_string();
        let changed = tx.execute(
            "UPDATE pack_tasks SET status = ?1
             WHERE id = ?2 AND status IN ('pending', 'ready_to_pack', 'assigned', 'in_progress')",
            params![PackStatus::Cancelled.to_string(), id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "pack_tasks",
                "pack task",
                &id_str,
                "cancel",
            ));
        }
        let pack = Self::read_pack_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "pack_task.cancelled",
                aggregate_type: "pack_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pack_task_id": &id_str,
                    "order_id": pack.order_id.to_string(),
                    "status": pack.status.to_string(),
                }),
            },
        )?;
        Ok(pack)
    }

    pub(super) fn create_ship_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreateShipTask,
    ) -> rusqlite::Result<ShipTask> {
        let now = Utc::now().to_rfc3339();
        let id = Uuid::new_v4();
        let id_str = id.to_string();

        tx.execute(
            "INSERT INTO ship_tasks (id, order_id, shipment_id, pack_task_id, status, carrier, service_level, notes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![
                id_str,
                input.order_id.to_string(),
                input.shipment_id.to_string(),
                input.pack_task_id.to_string(),
                ShipStatus::Pending.to_string(),
                &input.carrier,
                &input.service_level,
                &input.notes,
                now,
            ],
        )?;

        let ship = Self::read_ship_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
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
        )?;
        Ok(ship)
    }

    pub(super) fn assign_ship_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        assigned_to: &str,
    ) -> rusqlite::Result<ShipTask> {
        let id_str = id.to_string();
        let changed = tx.execute(
            "UPDATE ship_tasks SET assigned_to = ?1
             WHERE id = ?2 AND status IN ('pending', 'ready_to_ship', 'label_printed')",
            params![assigned_to, id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "ship_tasks",
                "ship task",
                &id_str,
                "assign",
            ));
        }
        let ship = Self::read_ship_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ship_task.assigned",
                aggregate_type: "ship_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "ship_task_id": &id_str,
                    "order_id": ship.order_id.to_string(),
                    "shipment_id": ship.shipment_id.to_string(),
                    "pack_task_id": ship.pack_task_id.to_string(),
                    "status": ship.status.to_string(),
                }),
            },
        )?;
        Ok(ship)
    }

    pub(super) fn print_label_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
        label_url: &str,
    ) -> rusqlite::Result<ShipTask> {
        let id_str = id.to_string();
        let changed = tx.execute(
            "UPDATE ship_tasks SET status = ?1, label_url = ?2
             WHERE id = ?3 AND status IN ('pending', 'ready_to_ship', 'label_printed')",
            params![ShipStatus::LabelPrinted.to_string(), label_url, id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "ship_tasks",
                "ship task",
                &id_str,
                "print a label for",
            ));
        }
        let ship = Self::read_ship_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ship_task.label_printed",
                aggregate_type: "ship_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "ship_task_id": &id_str,
                    "order_id": ship.order_id.to_string(),
                    "shipment_id": ship.shipment_id.to_string(),
                    "pack_task_id": ship.pack_task_id.to_string(),
                    "status": ship.status.to_string(),
                }),
            },
        )?;
        Ok(ship)
    }

    pub(super) fn complete_ship_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CompleteShip,
    ) -> rusqlite::Result<ShipTask> {
        let now = Utc::now().to_rfc3339();
        let id_str = input.ship_task_id.to_string();
        let changed = tx.execute(
            "UPDATE ship_tasks SET status = ?1, tracking_number = ?2, shipping_cost = ?3, shipped_at = ?4
             WHERE id = ?5 AND status IN ('pending', 'ready_to_ship', 'label_printed')",
            params![
                ShipStatus::Shipped.to_string(),
                &input.tracking_number,
                input.shipping_cost.map(|d| d.to_string()),
                now,
                id_str,
            ],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "ship_tasks",
                "ship task",
                &id_str,
                "complete",
            ));
        }
        let ship = Self::read_ship_by_id_tx(tx, &id_str)?;
        super::stock_custody::ship(
            tx,
            ship.id,
            ship.order_id.into(),
            ship.pack_task_id,
            input.shipped_by.as_deref(),
            &now,
        )?;
        // Synchronize linked shipment and order/order_items so the three
        // fulfillment surfaces stay consistent on carrier handoff.
        tx.execute(
            "UPDATE shipments
             SET status = 'shipped',
                 version = version + 1,
                 tracking_number = COALESCE(tracking_number, ?1),
                 shipped_at = COALESCE(shipped_at, ?2),
                 updated_at = ?2
             WHERE id = ?3 AND status NOT IN ('shipped', 'in_transit', 'out_for_delivery', 'delivered', 'cancelled')",
            params![&input.tracking_number, &now, ship.shipment_id.to_string()],
        )?;
        let order_id_str = ship.order_id.to_string();
        let order_status_opt: Option<String> = tx
            .query_row("SELECT status FROM orders WHERE id = ?1", [&order_id_str], |r| r.get(0))
            .optional()?;
        if let Some(order_status) = order_status_opt
            && !matches!(order_status.as_str(), "shipped" | "delivered" | "cancelled" | "refunded")
        {
            let carton_items: Vec<(String, Decimal)> = {
                let mut stmt = tx.prepare(
                    "SELECT ci.sku, ci.quantity FROM carton_items ci
                     JOIN cartons c ON c.id = ci.carton_id
                     WHERE c.pack_task_id = ?1 ORDER BY ci.id",
                )?;
                let rows = stmt.query_map([ship.pack_task_id.to_string()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        parse_decimal_row(&r.get::<_, String>(1)?, "carton_item", "quantity")?,
                    ))
                })?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for (sku, qty) in carton_items {
                let mut rem = qty.trunc().to_string().parse::<i32>().unwrap_or(0);
                if rem <= 0 {
                    continue;
                }
                let lines: Vec<(String, i32, i32)> = {
                    let mut stmt = tx.prepare(
                        "SELECT id, quantity, shipped_quantity FROM order_items
                         WHERE order_id = ?1 AND sku = ?2 AND shipped_quantity < quantity
                         ORDER BY id",
                    )?;
                    let rows = stmt.query_map(params![&order_id_str, &sku], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?;
                    rows.collect::<rusqlite::Result<Vec<_>>>()?
                };
                for (line_id, ordered, shipped_so_far) in lines {
                    if rem <= 0 {
                        break;
                    }
                    let take = rem.min(ordered - shipped_so_far);
                    if take <= 0 {
                        continue;
                    }
                    tx.execute(
                        "UPDATE order_items SET shipped_quantity = shipped_quantity + ?1 WHERE id = ?2",
                        params![take, line_id],
                    )?;
                    rem -= take;
                }
            }
            let (total_ordered, total_shipped): (i64, i64) = tx.query_row(
                "SELECT COALESCE(SUM(quantity), 0), COALESCE(SUM(shipped_quantity), 0)
                 FROM order_items WHERE order_id = ?1",
                [&order_id_str],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if total_ordered > 0 && total_shipped > 0 {
                let (next_status, next_fulfillment) = if total_shipped >= total_ordered {
                    ("shipped", "fulfilled")
                } else {
                    ("partially_shipped", "partially_fulfilled")
                };
                tx.execute(
                    "UPDATE orders
                     SET status = ?1,
                         fulfillment_status = ?2,
                         tracking_number = COALESCE(tracking_number, ?3),
                         updated_at = ?4,
                         version = version + 1
                     WHERE id = ?5",
                    params![
                        next_status,
                        next_fulfillment,
                        &input.tracking_number,
                        &now,
                        &order_id_str
                    ],
                )?;
            }
        }
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ship_task.completed",
                aggregate_type: "ship_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "ship_task_id": &id_str,
                    "order_id": ship.order_id.to_string(),
                    "shipment_id": ship.shipment_id.to_string(),
                    "pack_task_id": ship.pack_task_id.to_string(),
                    "carrier": &ship.carrier,
                    "shipping_cost": ship.shipping_cost.map(|d| d.to_string()),
                    "status": ship.status.to_string(),
                }),
            },
        )?;
        Ok(ship)
    }

    pub(super) fn cancel_ship_tx(
        tx: &rusqlite::Transaction<'_>,
        id: Uuid,
    ) -> rusqlite::Result<ShipTask> {
        let id_str = id.to_string();
        let changed = tx.execute(
            "UPDATE ship_tasks SET status = ?1
             WHERE id = ?2 AND status IN ('pending', 'ready_to_ship', 'label_printed')",
            params![ShipStatus::Cancelled.to_string(), id_str],
        )?;
        if changed == 0 {
            return Err(Self::transition_conflict(
                tx,
                "ship_tasks",
                "ship task",
                &id_str,
                "cancel",
            ));
        }
        let ship = Self::read_ship_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "ship_task.cancelled",
                aggregate_type: "ship_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "ship_task_id": &id_str,
                    "order_id": ship.order_id.to_string(),
                    "shipment_id": ship.shipment_id.to_string(),
                    "pack_task_id": ship.pack_task_id.to_string(),
                    "status": ship.status.to_string(),
                }),
            },
        )?;
        Ok(ship)
    }

    pub(super) fn create_picks_for_order_tx(
        tx: &rusqlite::Transaction<'_>,
        order_id: OrderId,
        warehouse_id: i32,
    ) -> rusqlite::Result<Vec<PickTask>> {
        let now = Utc::now().to_rfc3339();
        let order_id_str = order_id.to_string();
        let mut inputs = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT id, sku, name, quantity, shipped_quantity FROM order_items WHERE order_id = ?1 ORDER BY id",
            )?;
            let order_lines: Vec<(String, String, Option<String>, i32, i32)> = stmt
                .query_map(params![&order_id_str], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            // Track stock committed to earlier lines within this same planning pass.
            let mut planned_from_bin: std::collections::HashMap<(i32, String, String), Decimal> =
                std::collections::HashMap::new();

            for (item_id_str, sku, name, qty, shipped) in order_lines {
                let item_uuid =
                    parse_uuid(&item_id_str, "order_item", "id").map_err(Self::smuggle)?;
                let in_flight = Self::in_flight_pick_quantity_tx(tx, &item_id_str)?;
                let remaining_needed =
                    (Decimal::from(qty) - Decimal::from(shipped) - in_flight).max(Decimal::ZERO);
                if remaining_needed <= Decimal::ZERO {
                    continue;
                }

                // Materialize warehouse-level stock into pickable locations if needed.
                super::stock_placement::materialize(tx, warehouse_id, &sku, &now)?;

                // Find active pickable bins holding this SKU in FEFO order.
                let candidates: Vec<(i32, String, Decimal, Decimal)> = {
                    let mut bstmt = tx.prepare(
                        "SELECT li.location_id, li.lot_id, li.quantity_on_hand, li.quantity_reserved
                         FROM location_inventory li
                         JOIN locations l ON l.id = li.location_id
                         LEFT JOIN lots lt ON li.lot_id != '' AND lt.id = li.lot_id
                         WHERE l.warehouse_id = ?1 AND li.sku = ?2 AND l.is_active = 1 AND l.is_pickable = 1
                         ORDER BY CASE WHEN lt.expiration_date IS NULL THEN 1 ELSE 0 END,
                                  lt.expiration_date ASC,
                                  CASE WHEN lt.created_at IS NULL THEN 1 ELSE 0 END,
                                  lt.created_at ASC,
                                  li.location_id ASC,
                                  li.lot_id ASC",
                    )?;
                    let rows = bstmt.query_map(params![warehouse_id, &sku], |r| {
                        Ok((
                            r.get::<_, i32>(0)?,
                            r.get::<_, String>(1)?,
                            parse_decimal_row(
                                &r.get::<_, String>(2)?,
                                "location_inventory",
                                "quantity_on_hand",
                            )?,
                            parse_decimal_row(
                                &r.get::<_, String>(3)?,
                                "location_inventory",
                                "quantity_reserved",
                            )?,
                        ))
                    })?;
                    rows.collect::<rusqlite::Result<Vec<_>>>()?
                };

                let mut still_needed = remaining_needed;
                for (location_id, lot_key, on_hand, reserved) in candidates {
                    if still_needed <= Decimal::ZERO {
                        break;
                    }
                    let lot_id = if lot_key.is_empty() {
                        None
                    } else {
                        Some(
                            parse_uuid(&lot_key, "location_inventory", "lot_id")
                                .map_err(Self::smuggle)?,
                        )
                    };
                    match super::stock_guard::ensure_sellable(
                        tx,
                        &sku,
                        lot_id,
                        None,
                        Some(location_id),
                    ) {
                        Ok(()) => {}
                        Err(CommerceError::Conflict(_)) | Err(CommerceError::NotPermitted(_)) => {
                            continue;
                        }
                        Err(err) => return Err(Self::smuggle(err)),
                    }
                    // Free stock at this bin plus stock already reserved for THIS order.
                    let order_reserved_here: Decimal = {
                        let mut rstmt = tx.prepare(
                            "SELECT irs.quantity
                             FROM inventory_reservation_stock irs
                             JOIN inventory_reservations r ON r.id = irs.reservation_id
                             WHERE r.reference_type = 'order'
                               AND r.reference_id = ?1
                               AND r.status IN ('pending', 'confirmed', 'allocated')
                               AND irs.location_id = ?2
                               AND irs.lot_id = ?3",
                        )?;
                        let rows = rstmt.query_map(
                            params![&order_id_str, location_id, &lot_key],
                            |r| {
                                parse_decimal_row(
                                    &r.get::<_, String>(0)?,
                                    "inventory_reservation_stock",
                                    "quantity",
                                )
                            },
                        )?;
                        rows.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().sum()
                    };
                    let open_picks_here: Decimal = {
                        let mut pstmt = tx.prepare(
                            "SELECT quantity_requested FROM pick_tasks
                             WHERE source_location_id = ?1 AND sku = ?2
                               AND COALESCE(lot_id, '') = ?3
                               AND status IN ('pending', 'assigned', 'in_progress')",
                        )?;
                        let rows = pstmt.query_map(params![location_id, &sku, &lot_key], |r| {
                            parse_decimal_row(
                                &r.get::<_, String>(0)?,
                                "pick_task",
                                "quantity_requested",
                            )
                        })?;
                        rows.collect::<rusqlite::Result<Vec<_>>>()?.into_iter().sum()
                    };
                    let bin_key = (location_id, sku.clone(), lot_key.clone());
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
                    inputs.push(CreatePickTask {
                        wave_id: None,
                        order_id,
                        order_item_id: OrderItemId::from(item_uuid),
                        warehouse_id,
                        sku: sku.clone(),
                        product_name: name.clone(),
                        source_location_id: location_id,
                        quantity_requested: take,
                        lot_id,
                        serial_number: None,
                        priority: None,
                        notes: None,
                    });
                    still_needed -= take;
                }

                if still_needed > Decimal::ZERO {
                    return Err(Self::smuggle(CommerceError::InsufficientStock {
                        sku,
                        requested: remaining_needed.to_string(),
                        available: (remaining_needed - still_needed).to_string(),
                    }));
                }
            }
        }

        let mut picks = Vec::with_capacity(inputs.len());
        for input in &inputs {
            picks.push(Self::insert_pick_tx(tx, input)?);
        }
        Ok(picks)
    }

    /// Quantity of an order line already covered by open or unshipped-completed
    /// pick tasks (excluding cancelled picks and units already shipped out via
    /// `pick_stock_custody`, which are reflected in `order_items.shipped_quantity`).
    fn in_flight_pick_quantity_tx(
        tx: &rusqlite::Transaction<'_>,
        order_item_id: &str,
    ) -> rusqlite::Result<Decimal> {
        let mut stmt = tx.prepare(
            "SELECT p.status, p.quantity_requested, p.quantity_picked, COALESCE(c.quantity_shipped, '0')
             FROM pick_tasks p
             LEFT JOIN pick_stock_custody c ON c.pick_id = p.id
             WHERE p.order_item_id = ?1 AND p.status != 'cancelled'",
        )?;
        let rows = stmt.query_map([order_item_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                parse_decimal_row(&r.get::<_, String>(1)?, "pick_task", "quantity_requested")?,
                parse_decimal_row(&r.get::<_, String>(2)?, "pick_task", "quantity_picked")?,
                parse_decimal_row(
                    &r.get::<_, String>(3)?,
                    "pick_stock_custody",
                    "quantity_shipped",
                )?,
            ))
        })?;
        let mut total = Decimal::ZERO;
        for row in rows {
            let (status, requested, picked, shipped) = row?;
            if matches!(status.as_str(), "completed" | "short") {
                total += (picked - shipped).max(Decimal::ZERO);
            } else {
                total += requested;
            }
        }
        Ok(total)
    }

    #[must_use]
    pub const fn new(pool: Pool<SqliteConnectionManager>) -> Self {
        Self { pool }
    }

    fn conn(&self) -> Result<r2d2::PooledConnection<SqliteConnectionManager>> {
        self.pool.get().map_err(|e| CommerceError::DatabaseError(e.to_string()))
    }

    fn row_to_wave(row: &rusqlite::Row<'_>) -> rusqlite::Result<Wave> {
        let id_str: String = row.get("id")?;
        let status_str: String = row.get("status")?;
        let started_str: Option<String> = row.get("started_at")?;
        let completed_str: Option<String> = row.get("completed_at")?;

        Ok(Wave {
            id: FulfillmentId::from(parse_uuid_row(&id_str, "wave", "id")?),
            wave_number: row.get("wave_number")?,
            warehouse_id: row.get("warehouse_id")?,
            status: parse_enum_row(&status_str, "wave", "status")?,
            order_count: row.get("order_count")?,
            pick_count: row.get("pick_count")?,
            completed_pick_count: row.get("completed_pick_count")?,
            priority: row.get("priority")?,
            started_at: parse_datetime_opt_row(started_str, "wave", "started_at")?,
            completed_at: parse_datetime_opt_row(completed_str, "wave", "completed_at")?,
            notes: row.get("notes")?,
            created_by: row.get("created_by")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "wave",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "wave",
                "updated_at",
            )?,
        })
    }

    fn row_to_pick(row: &rusqlite::Row<'_>) -> rusqlite::Result<PickTask> {
        let id_str: String = row.get("id")?;
        let wave_id_str: Option<String> = row.get("wave_id")?;
        let order_id_str: String = row.get("order_id")?;
        let order_item_id_str: String = row.get("order_item_id")?;
        let status_str: String = row.get("status")?;
        let qty_req: String = row.get("quantity_requested")?;
        let qty_pick: String = row.get("quantity_picked")?;
        let qty_short: String = row.get("quantity_short")?;
        let lot_id_str: Option<String> = row.get("lot_id")?;
        let started_str: Option<String> = row.get("started_at")?;
        let completed_str: Option<String> = row.get("completed_at")?;

        Ok(PickTask {
            id: parse_uuid_row(&id_str, "pick_task", "id")?,
            wave_id: parse_uuid_opt_row(wave_id_str, "pick_task", "wave_id")?
                .map(FulfillmentId::from),
            order_id: OrderId::from(parse_uuid_row(&order_id_str, "pick_task", "order_id")?),
            order_item_id: OrderItemId::from(parse_uuid_row(
                &order_item_id_str,
                "pick_task",
                "order_item_id",
            )?),
            warehouse_id: row.get("warehouse_id")?,
            status: parse_enum_row(&status_str, "pick_task", "status")?,
            sku: row.get("sku")?,
            product_name: row.get("product_name")?,
            source_location_id: row.get("source_location_id")?,
            source_location_code: row.get("source_location_code")?,
            quantity_requested: parse_decimal_row(&qty_req, "pick_task", "quantity_requested")?,
            quantity_picked: parse_decimal_row(&qty_pick, "pick_task", "quantity_picked")?,
            quantity_short: parse_decimal_row(&qty_short, "pick_task", "quantity_short")?,
            lot_id: parse_uuid_opt_row(lot_id_str, "pick_task", "lot_id")?,
            serial_number: row.get("serial_number")?,
            assigned_to: row.get("assigned_to")?,
            priority: row.get("priority")?,
            pick_sequence: row.get("pick_sequence")?,
            started_at: parse_datetime_opt_row(started_str, "pick_task", "started_at")?,
            completed_at: parse_datetime_opt_row(completed_str, "pick_task", "completed_at")?,
            notes: row.get("notes")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "pick_task",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "pick_task",
                "updated_at",
            )?,
        })
    }

    /// Smuggle a domain error through the `rusqlite` closure boundary so
    /// [`map_db_error`] unwraps it again (and `with_retry` never mistakes it for
    /// a lock error and retries it).
    fn smuggle(e: CommerceError) -> rusqlite::Error {
        rusqlite::Error::ToSqlConversionFailure(Box::new(e))
    }

    /// Error for a status-guarded UPDATE that matched no row: either the row is
    /// gone (`NotFound`) or its current status forbids the transition
    /// (`Conflict`, naming the status that blocked it).
    ///
    /// `table` and `entity` are always in-crate string literals, never caller
    /// input, so interpolating `table` into the SQL is safe.
    fn transition_conflict(
        tx: &rusqlite::Transaction<'_>,
        table: &str,
        entity: &str,
        id: &str,
        action: &str,
    ) -> rusqlite::Error {
        let current: Option<String> = tx
            .query_row(&format!("SELECT status FROM {table} WHERE id = ?1"), params![id], |row| {
                row.get(0)
            })
            .ok();
        current.map_or_else(
            || Self::smuggle(CommerceError::NotFound),
            |status| {
                Self::smuggle(CommerceError::Conflict(format!(
                    "cannot {action} {entity} {id}: status is {status}"
                )))
            },
        )
    }

    /// Read a single pick task by id from within a transaction (returns
    /// `NotFound` smuggled through `rusqlite::Error` if it does not exist).
    fn read_pick_by_id_tx(
        tx: &rusqlite::Transaction<'_>,
        id_str: &str,
    ) -> std::result::Result<PickTask, rusqlite::Error> {
        let mut stmt = tx.prepare("SELECT * FROM pick_tasks WHERE id = ?1")?;
        let mut rows = stmt.query(params![id_str])?;
        match rows.next()? {
            Some(row) => Self::row_to_pick(row),
            None => Err(Self::smuggle(CommerceError::NotFound)),
        }
    }

    /// Read a single wave by id from within a transaction.
    fn read_wave_by_id_tx(
        tx: &rusqlite::Transaction<'_>,
        id_str: &str,
    ) -> std::result::Result<Wave, rusqlite::Error> {
        let mut stmt = tx.prepare("SELECT * FROM waves WHERE id = ?1")?;
        let mut rows = stmt.query(params![id_str])?;
        match rows.next()? {
            Some(row) => Self::row_to_wave(row),
            None => Err(Self::smuggle(CommerceError::NotFound)),
        }
    }

    /// Read a single pack task by id from within a transaction.
    fn read_pack_by_id_tx(
        tx: &rusqlite::Transaction<'_>,
        id_str: &str,
    ) -> std::result::Result<PackTask, rusqlite::Error> {
        let mut stmt = tx.prepare("SELECT * FROM pack_tasks WHERE id = ?1")?;
        let mut rows = stmt.query(params![id_str])?;
        match rows.next()? {
            Some(row) => Self::row_to_pack(row),
            None => Err(Self::smuggle(CommerceError::NotFound)),
        }
    }

    /// Read a single ship task by id from within a transaction.
    fn read_ship_by_id_tx(
        tx: &rusqlite::Transaction<'_>,
        id_str: &str,
    ) -> std::result::Result<ShipTask, rusqlite::Error> {
        let mut stmt = tx.prepare("SELECT * FROM ship_tasks WHERE id = ?1")?;
        let mut rows = stmt.query(params![id_str])?;
        match rows.next()? {
            Some(row) => Self::row_to_ship(row),
            None => Err(Self::smuggle(CommerceError::NotFound)),
        }
    }

    /// Read a single carton by id from within a transaction.
    fn read_carton_by_id_tx(
        tx: &rusqlite::Transaction<'_>,
        id_str: &str,
    ) -> std::result::Result<Carton, rusqlite::Error> {
        let mut stmt = tx.prepare("SELECT * FROM cartons WHERE id = ?1")?;
        let mut rows = stmt.query(params![id_str])?;
        match rows.next()? {
            Some(row) => Self::row_to_carton(row),
            None => Err(Self::smuggle(CommerceError::NotFound)),
        }
    }

    /// Insert one pick task inside a transaction and read it back.
    ///
    /// Shared by `create_pick` and `create_picks_for_order` so a multi-line
    /// order's picks are created by the same statement in one transaction.
    pub(super) fn insert_pick_tx(
        tx: &rusqlite::Transaction<'_>,
        input: &CreatePickTask,
    ) -> std::result::Result<PickTask, rusqlite::Error> {
        if input.quantity_requested <= Decimal::ZERO {
            return Err(Self::smuggle(CommerceError::ValidationError(
                "Pick requested quantity must be greater than zero".into(),
            )));
        }
        let order_item_id_str = input.order_item_id.to_string();
        let order_line: Option<(String, String, i32, i32)> = tx
            .query_row(
                "SELECT order_id, sku, quantity, shipped_quantity FROM order_items WHERE id = ?1",
                [&order_item_id_str],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        if let Some((line_order_id, line_sku, ordered, shipped)) = order_line {
            if line_order_id != input.order_id.to_string() {
                return Err(Self::smuggle(CommerceError::ValidationError(format!(
                    "Order item {} does not belong to order {}",
                    input.order_item_id, input.order_id
                ))));
            }
            if line_sku != input.sku {
                return Err(Self::smuggle(CommerceError::ValidationError(format!(
                    "Pick SKU '{}' does not match order item SKU '{line_sku}'",
                    input.sku
                ))));
            }
            let in_flight = Self::in_flight_pick_quantity_tx(tx, &order_item_id_str)?;
            let remaining =
                (Decimal::from(ordered) - Decimal::from(shipped) - in_flight).max(Decimal::ZERO);
            if input.quantity_requested > remaining {
                return Err(Self::smuggle(CommerceError::ValidationError(format!(
                    "Pick quantity {} exceeds remaining unpicked/unshipped quantity {remaining} for order item {}",
                    input.quantity_requested, input.order_item_id
                ))));
            }
        }
        super::stock_guard::ensure_pick_location(tx, input.warehouse_id, input.source_location_id)
            .map_err(Self::smuggle)?;
        super::stock_guard::ensure_sellable(
            tx,
            &input.sku,
            input.lot_id,
            input.serial_number.as_deref(),
            Some(input.source_location_id),
        )
        .map_err(Self::smuggle)?;
        let now = Utc::now().to_rfc3339();
        let id = Uuid::new_v4();
        let id_str = id.to_string();

        // Count the pick on its wave. A wave that is already completed or
        // cancelled cannot take new picks: they would never be reflected in
        // its counters and `complete_wave` could no longer reconcile them.
        if let Some(wave_id) = input.wave_id {
            let wave_id_str = wave_id.to_string();
            let changed = tx.execute(
                "UPDATE waves SET pick_count = pick_count + 1
                 WHERE id = ?1 AND status IN ('draft', 'released', 'in_progress')",
                params![wave_id_str],
            )?;
            if changed == 0 {
                return Err(Self::transition_conflict(
                    tx,
                    "waves",
                    "wave",
                    &wave_id_str,
                    "add a pick to",
                ));
            }
        }

        tx.execute(
            "INSERT INTO pick_tasks (id, wave_id, order_id, order_item_id, warehouse_id, status, sku, product_name,
             source_location_id, quantity_requested, lot_id, serial_number, priority, notes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
            params![
                id_str,
                input.wave_id.map(|id| id.to_string()),
                input.order_id.to_string(),
                input.order_item_id.to_string(),
                input.warehouse_id,
                PickStatus::Pending.to_string(),
                input.sku,
                input.product_name,
                input.source_location_id,
                input.quantity_requested.to_string(),
                input.lot_id.map(|id| id.to_string()),
                input.serial_number,
                input.priority.unwrap_or(0),
                input.notes,
                now,
            ],
        )?;

        let pick = Self::read_pick_by_id_tx(tx, &id_str)?;
        super::kernel_outbox::record_outbox_fact(
            tx,
            crate::kernel_outbox::RecordedFact {
                event_type: "pick_task.created",
                aggregate_type: "pick_task",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "pick_task_id": id_str,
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
        )?;
        Ok(pick)
    }

    /// Guard that a pack task is still open for carton changes.
    ///
    /// Cartons may only be added while the pack task is in one of
    /// `Pending`/`ReadyToPack`/`Assigned`/`InProgress`; adding one to a
    /// `Completed` or `Cancelled` pack task inflates `pack_tasks.carton_count`
    /// for a sealed shipment.
    fn ensure_pack_open_tx(
        tx: &rusqlite::Transaction<'_>,
        pack_task_id: &str,
        action: &str,
    ) -> std::result::Result<(), rusqlite::Error> {
        let status: Option<String> = tx
            .query_row(
                "SELECT status FROM pack_tasks WHERE id = ?1",
                params![pack_task_id],
                |row| row.get(0),
            )
            .optional()?;
        match status {
            None => Err(Self::smuggle(CommerceError::NotFound)),
            Some(status) if matches!(status.as_str(), "completed" | "cancelled") => {
                Err(Self::smuggle(CommerceError::Conflict(format!(
                    "cannot {action} pack task {pack_task_id}: status is {status}"
                ))))
            }
            Some(_) => Ok(()),
        }
    }

    fn row_to_pack(row: &rusqlite::Row<'_>) -> rusqlite::Result<PackTask> {
        let id_str: String = row.get("id")?;
        let order_id_str: String = row.get("order_id")?;
        let shipment_id_str: Option<String> = row.get("shipment_id")?;
        let status_str: String = row.get("status")?;
        let weight_str: Option<String> = row.get("total_weight_kg")?;
        let started_str: Option<String> = row.get("started_at")?;
        let completed_str: Option<String> = row.get("completed_at")?;

        Ok(PackTask {
            id: parse_uuid_row(&id_str, "pack_task", "id")?,
            order_id: OrderId::from(parse_uuid_row(&order_id_str, "pack_task", "order_id")?),
            shipment_id: parse_uuid_opt_row(shipment_id_str, "pack_task", "shipment_id")?
                .map(ShipmentId::from),
            status: parse_enum_row(&status_str, "pack_task", "status")?,
            carton_count: row.get("carton_count")?,
            total_weight_kg: parse_decimal_opt_row(weight_str, "pack_task", "total_weight_kg")?,
            assigned_to: row.get("assigned_to")?,
            packing_station: row.get("packing_station")?,
            started_at: parse_datetime_opt_row(started_str, "pack_task", "started_at")?,
            completed_at: parse_datetime_opt_row(completed_str, "pack_task", "completed_at")?,
            notes: row.get("notes")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "pack_task",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "pack_task",
                "updated_at",
            )?,
        })
    }

    fn row_to_carton(row: &rusqlite::Row<'_>) -> rusqlite::Result<Carton> {
        let id_str: String = row.get("id")?;
        let pack_task_id_str: String = row.get("pack_task_id")?;
        let pkg_type_str: String = row.get("package_type")?;
        let weight_str: Option<String> = row.get("weight_kg")?;
        let length_str: Option<String> = row.get("length_cm")?;
        let width_str: Option<String> = row.get("width_cm")?;
        let height_str: Option<String> = row.get("height_cm")?;

        Ok(Carton {
            id: parse_uuid_row(&id_str, "carton", "id")?,
            pack_task_id: parse_uuid_row(&pack_task_id_str, "carton", "pack_task_id")?,
            carton_number: row.get("carton_number")?,
            package_type: parse_enum_row(&pkg_type_str, "carton", "package_type")?,
            weight_kg: parse_decimal_opt_row(weight_str, "carton", "weight_kg")?,
            length_cm: parse_decimal_opt_row(length_str, "carton", "length_cm")?,
            width_cm: parse_decimal_opt_row(width_str, "carton", "width_cm")?,
            height_cm: parse_decimal_opt_row(height_str, "carton", "height_cm")?,
            tracking_number: row.get("tracking_number")?,
            label_printed: row.get::<_, i32>("label_printed")? != 0,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "carton",
                "created_at",
            )?,
        })
    }

    fn row_to_carton_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<CartonItem> {
        let id_str: String = row.get("id")?;
        let carton_id_str: String = row.get("carton_id")?;
        let qty_str: String = row.get("quantity")?;
        let lot_id_str: Option<String> = row.get("lot_id")?;

        Ok(CartonItem {
            id: parse_uuid_row(&id_str, "carton_item", "id")?,
            carton_id: parse_uuid_row(&carton_id_str, "carton_item", "carton_id")?,
            sku: row.get("sku")?,
            quantity: parse_decimal_row(&qty_str, "carton_item", "quantity")?,
            lot_id: parse_uuid_opt_row(lot_id_str, "carton_item", "lot_id")?,
            serial_number: row.get("serial_number")?,
        })
    }

    fn row_to_ship(row: &rusqlite::Row<'_>) -> rusqlite::Result<ShipTask> {
        let id_str: String = row.get("id")?;
        let order_id_str: String = row.get("order_id")?;
        let shipment_id_str: String = row.get("shipment_id")?;
        let pack_task_id_str: String = row.get("pack_task_id")?;
        let status_str: String = row.get("status")?;
        let cost_str: Option<String> = row.get("shipping_cost")?;
        let shipped_str: Option<String> = row.get("shipped_at")?;

        Ok(ShipTask {
            id: parse_uuid_row(&id_str, "ship_task", "id")?,
            order_id: OrderId::from(parse_uuid_row(&order_id_str, "ship_task", "order_id")?),
            shipment_id: ShipmentId::from(parse_uuid_row(
                &shipment_id_str,
                "ship_task",
                "shipment_id",
            )?),
            pack_task_id: parse_uuid_row(&pack_task_id_str, "ship_task", "pack_task_id")?,
            status: parse_enum_row(&status_str, "ship_task", "status")?,
            carrier: row.get("carrier")?,
            service_level: row.get("service_level")?,
            tracking_number: row.get("tracking_number")?,
            label_url: row.get("label_url")?,
            shipping_cost: parse_decimal_opt_row(cost_str, "ship_task", "shipping_cost")?,
            assigned_to: row.get("assigned_to")?,
            shipped_at: parse_datetime_opt_row(shipped_str, "ship_task", "shipped_at")?,
            notes: row.get("notes")?,
            created_at: parse_datetime_row(
                &row.get::<_, String>("created_at")?,
                "ship_task",
                "created_at",
            )?,
            updated_at: parse_datetime_row(
                &row.get::<_, String>("updated_at")?,
                "ship_task",
                "updated_at",
            )?,
        })
    }
}

impl FulfillmentRepository for SqliteFulfillmentRepository {
    // ========================================================================
    // Wave Operations
    // ========================================================================

    fn create_wave(&self, input: CreateWave) -> Result<Wave> {
        with_immediate_transaction(&self.pool, |tx| Self::create_wave_tx(tx, &input))
    }

    fn get_wave(&self, id: FulfillmentId) -> Result<Option<Wave>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT * FROM waves WHERE id = ?1").map_err(map_db_error)?;
        let mut rows = stmt.query(params![id.to_string()]).map_err(map_db_error)?;

        if let Some(row) = rows.next().map_err(map_db_error)? {
            Ok(Some(Self::row_to_wave(row).map_err(map_db_error)?))
        } else {
            Ok(None)
        }
    }

    fn get_wave_by_number(&self, number: &str) -> Result<Option<Wave>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT * FROM waves WHERE wave_number = ?1").map_err(map_db_error)?;
        let mut rows = stmt.query(params![number]).map_err(map_db_error)?;

        if let Some(row) = rows.next().map_err(map_db_error)? {
            Ok(Some(Self::row_to_wave(row).map_err(map_db_error)?))
        } else {
            Ok(None)
        }
    }

    fn list_waves(&self, filter: WaveFilter) -> Result<Vec<Wave>> {
        let conn = self.conn()?;
        let mut sql = "SELECT * FROM waves WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(warehouse_id) = filter.warehouse_id {
            sql.push_str(" AND warehouse_id = ?");
            params_vec.push(Box::new(warehouse_id));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(from_date) = filter.from_date {
            sql.push_str(" AND created_at >= ?");
            params_vec.push(Box::new(from_date.to_rfc3339()));
        }

        if let Some(to_date) = filter.to_date {
            sql.push_str(" AND created_at <= ?");
            params_vec.push(Box::new(to_date.to_rfc3339()));
        }

        sql.push_str(" ORDER BY priority DESC, created_at DESC");

        crate::sqlite::append_uncapped_limit_offset(&mut sql, filter.limit, filter.offset);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let mut rows = stmt.query(params_refs.as_slice()).map_err(map_db_error)?;

        let mut waves = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            waves.push(Self::row_to_wave(row).map_err(map_db_error)?);
        }
        Ok(waves)
    }

    /// Release a wave for picking.
    ///
    /// Legal only from [`WaveStatus::Draft`]; the guard used to be a silent
    /// `AND status = 'draft'` that reported success (returning the untouched
    /// wave) when it matched nothing.
    fn release_wave(&self, id: FulfillmentId) -> Result<Wave> {
        with_immediate_transaction(&self.pool, |tx| Self::release_wave_tx(tx, id))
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
    fn complete_wave(&self, id: FulfillmentId) -> Result<Wave> {
        with_immediate_transaction(&self.pool, |tx| Self::complete_wave_tx(tx, id))
    }

    /// Cancel a wave.
    ///
    /// Legal from [`WaveStatus::Draft`], [`WaveStatus::Released`] or
    /// [`WaveStatus::InProgress`]; a `Completed` wave's picks are already
    /// folded into its counters and a `Cancelled` one is terminal.
    fn cancel_wave(&self, id: FulfillmentId) -> Result<Wave> {
        with_immediate_transaction(&self.pool, |tx| Self::cancel_wave_tx(tx, id))
    }

    fn get_wave_orders(&self, wave_id: FulfillmentId) -> Result<Vec<OrderId>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare("SELECT order_id FROM wave_orders WHERE wave_id = ?1")
            .map_err(map_db_error)?;
        let mut rows = stmt.query(params![wave_id.to_string()]).map_err(map_db_error)?;

        let mut orders = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            let id_str: String = row.get(0).map_err(map_db_error)?;
            let id = OrderId::from(parse_uuid(&id_str, "wave_order", "order_id")?);
            orders.push(id);
        }
        Ok(orders)
    }

    /// Count waves matching `filter`.
    ///
    /// Applies exactly the filters `list_waves` applies (and that the Postgres
    /// backend counts on): a count that ignored `warehouse_id` reported another
    /// warehouse's waves as the page total.
    fn count_waves(&self, filter: WaveFilter) -> Result<u64> {
        let conn = self.conn()?;
        let mut sql = "SELECT COUNT(*) FROM waves WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(warehouse_id) = filter.warehouse_id {
            sql.push_str(" AND warehouse_id = ?");
            params_vec.push(Box::new(warehouse_id));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(from_date) = filter.from_date {
            sql.push_str(" AND created_at >= ?");
            params_vec.push(Box::new(from_date.to_rfc3339()));
        }

        if let Some(to_date) = filter.to_date {
            sql.push_str(" AND created_at <= ?");
            params_vec.push(Box::new(to_date.to_rfc3339()));
        }

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let count: i64 =
            conn.query_row(&sql, params_refs.as_slice(), |row| row.get(0)).map_err(map_db_error)?;
        Ok(count as u64)
    }

    // ========================================================================
    // Pick Operations
    // ========================================================================

    fn create_pick(&self, input: CreatePickTask) -> Result<PickTask> {
        with_immediate_transaction(&self.pool, |tx| Self::insert_pick_tx(tx, &input))
    }

    fn get_pick(&self, id: Uuid) -> Result<Option<PickTask>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT * FROM pick_tasks WHERE id = ?1").map_err(map_db_error)?;
        let mut rows = stmt.query(params![id.to_string()]).map_err(map_db_error)?;

        if let Some(row) = rows.next().map_err(map_db_error)? {
            Ok(Some(Self::row_to_pick(row).map_err(map_db_error)?))
        } else {
            Ok(None)
        }
    }

    fn list_picks(&self, filter: PickTaskFilter) -> Result<Vec<PickTask>> {
        let conn = self.conn()?;
        let mut sql = "SELECT * FROM pick_tasks WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(warehouse_id) = filter.warehouse_id {
            sql.push_str(" AND warehouse_id = ?");
            params_vec.push(Box::new(warehouse_id));
        }

        if let Some(wave_id) = filter.wave_id {
            sql.push_str(" AND wave_id = ?");
            params_vec.push(Box::new(wave_id.to_string()));
        }

        if let Some(order_id) = filter.order_id {
            sql.push_str(" AND order_id = ?");
            params_vec.push(Box::new(order_id.to_string()));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(assigned_to) = filter.assigned_to {
            sql.push_str(" AND assigned_to = ?");
            params_vec.push(Box::new(assigned_to));
        }

        sql.push_str(" ORDER BY priority DESC, pick_sequence");

        crate::sqlite::append_uncapped_limit_offset(&mut sql, filter.limit, filter.offset);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let mut rows = stmt.query(params_refs.as_slice()).map_err(map_db_error)?;

        let mut picks = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            picks.push(Self::row_to_pick(row).map_err(map_db_error)?);
        }
        Ok(picks)
    }

    /// Assign (or re-assign) a pick task to a worker.
    ///
    /// Legal from [`PickStatus::Pending`] or [`PickStatus::Assigned`]. It is
    /// refused once the pick has started or finished: the UPDATE also writes
    /// `status = 'assigned'`, so assigning a started pick would rewind it and
    /// assigning a finished one would resurrect it (and a later completion
    /// would double-count it into the wave).
    fn assign_pick(&self, id: Uuid, assigned_to: &str) -> Result<PickTask> {
        with_immediate_transaction(&self.pool, |tx| Self::assign_pick_tx(tx, id, assigned_to))
    }

    /// Start a pick task.
    ///
    /// Legal from [`PickStatus::Pending`] or [`PickStatus::Assigned`]. Starting
    /// an already-started pick would reset `started_at` (destroying the pick's
    /// measured duration); starting a finished or cancelled one is refused.
    fn start_pick(&self, id: Uuid) -> Result<PickTask> {
        with_immediate_transaction(&self.pool, |tx| Self::start_pick_tx(tx, id))
    }

    /// Complete a pick task and take the picked units off the shelf.
    ///
    /// **Stock effect**: `quantity_picked` leaves the source location's on-hand
    /// and becomes `allocated` at warehouse level — the units are on the cart,
    /// committed to the order, no longer sellable but still in the building.
    /// The matching ship task releases exactly that allocation when the package
    /// leaves, so the pick/ship pair is self-balancing. The movement runs on the
    /// same transaction as the status write, and the "already finalized" guard
    /// above returns early, so completing twice never moves stock twice.
    fn complete_pick(&self, input: CompletePick) -> Result<PickTask> {
        with_immediate_transaction(&self.pool, |tx| Self::complete_pick_tx(tx, &input))
    }

    fn report_short(&self, id: Uuid, short_qty: Decimal, reason: &str) -> Result<PickTask> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::report_short_tx(tx, id, short_qty, reason)
        })
    }

    /// Cancel a pick task.
    ///
    /// Legal from `Pending`/`Assigned`/`InProgress` only. Cancelling a finished
    /// pick (`Completed`/`Short`) used to succeed while leaving the wave's
    /// `completed_pick_count` counting a pick that no longer claims to have
    /// happened, so the wave's counters stopped describing reality.
    fn cancel_pick(&self, id: Uuid) -> Result<PickTask> {
        with_immediate_transaction(&self.pool, |tx| Self::cancel_pick_tx(tx, id))
    }

    fn get_picks_for_order(&self, order_id: OrderId) -> Result<Vec<PickTask>> {
        self.list_picks(PickTaskFilter { order_id: Some(order_id), ..Default::default() })
    }

    fn get_picks_for_wave(&self, wave_id: FulfillmentId) -> Result<Vec<PickTask>> {
        self.list_picks(PickTaskFilter { wave_id: Some(wave_id), ..Default::default() })
    }

    /// Count pick tasks matching `filter` (same filters as `list_picks`).
    fn count_picks(&self, filter: PickTaskFilter) -> Result<u64> {
        let conn = self.conn()?;
        let mut sql = "SELECT COUNT(*) FROM pick_tasks WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(warehouse_id) = filter.warehouse_id {
            sql.push_str(" AND warehouse_id = ?");
            params_vec.push(Box::new(warehouse_id));
        }

        if let Some(wave_id) = filter.wave_id {
            sql.push_str(" AND wave_id = ?");
            params_vec.push(Box::new(wave_id.to_string()));
        }

        if let Some(order_id) = filter.order_id {
            sql.push_str(" AND order_id = ?");
            params_vec.push(Box::new(order_id.to_string()));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(assigned_to) = filter.assigned_to {
            sql.push_str(" AND assigned_to = ?");
            params_vec.push(Box::new(assigned_to));
        }

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let count: i64 =
            conn.query_row(&sql, params_refs.as_slice(), |row| row.get(0)).map_err(map_db_error)?;
        Ok(count as u64)
    }

    // ========================================================================
    // Pack Operations
    // ========================================================================

    fn create_pack(&self, input: CreatePackTask) -> Result<PackTask> {
        with_immediate_transaction(&self.pool, |tx| Self::create_pack_tx(tx, &input))
    }

    fn get_pack(&self, id: Uuid) -> Result<Option<PackTask>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT * FROM pack_tasks WHERE id = ?1").map_err(map_db_error)?;
        let mut rows = stmt.query(params![id.to_string()]).map_err(map_db_error)?;

        if let Some(row) = rows.next().map_err(map_db_error)? {
            Ok(Some(Self::row_to_pack(row).map_err(map_db_error)?))
        } else {
            Ok(None)
        }
    }

    fn list_packs(&self, filter: PackTaskFilter) -> Result<Vec<PackTask>> {
        let conn = self.conn()?;
        let mut sql = "SELECT * FROM pack_tasks WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(order_id) = filter.order_id {
            sql.push_str(" AND order_id = ?");
            params_vec.push(Box::new(order_id.to_string()));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(assigned_to) = filter.assigned_to {
            sql.push_str(" AND assigned_to = ?");
            params_vec.push(Box::new(assigned_to));
        }

        sql.push_str(" ORDER BY created_at");

        crate::sqlite::append_uncapped_limit_offset(&mut sql, filter.limit, filter.offset);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let mut rows = stmt.query(params_refs.as_slice()).map_err(map_db_error)?;

        let mut packs = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            packs.push(Self::row_to_pack(row).map_err(map_db_error)?);
        }
        Ok(packs)
    }

    /// Assign (or re-assign) a pack task to a packer.
    ///
    /// Legal from `Pending`/`ReadyToPack`/`Assigned`. Also writes
    /// `status = 'assigned'`, which the Postgres backend already did — SQLite
    /// silently left the status untouched, so the two backends disagreed about
    /// what an assigned pack task looks like.
    fn assign_pack(&self, id: Uuid, assigned_to: &str) -> Result<PackTask> {
        with_immediate_transaction(&self.pool, |tx| Self::assign_pack_tx(tx, id, assigned_to))
    }

    fn start_pack(&self, id: Uuid) -> Result<PackTask> {
        with_immediate_transaction(&self.pool, |tx| Self::start_pack_tx(tx, id))
    }

    fn complete_pack(&self, id: Uuid) -> Result<PackTask> {
        with_immediate_transaction(&self.pool, |tx| Self::complete_pack_tx(tx, id))
    }

    fn add_carton(&self, input: AddCarton) -> Result<Carton> {
        with_immediate_transaction(&self.pool, |tx| Self::add_carton_tx(tx, &input))
    }

    fn add_carton_item(&self, input: AddCartonItem) -> Result<CartonItem> {
        with_immediate_transaction(&self.pool, |tx| Self::add_carton_item_tx(tx, &input))
    }

    fn get_cartons(&self, pack_task_id: Uuid) -> Result<Vec<Carton>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT * FROM cartons WHERE pack_task_id = ?1").map_err(map_db_error)?;
        let mut rows = stmt.query(params![pack_task_id.to_string()]).map_err(map_db_error)?;

        let mut cartons = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            cartons.push(Self::row_to_carton(row).map_err(map_db_error)?);
        }
        Ok(cartons)
    }

    fn get_carton_items(&self, carton_id: Uuid) -> Result<Vec<CartonItem>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare("SELECT * FROM carton_items WHERE carton_id = ?1")
            .map_err(map_db_error)?;
        let mut rows = stmt.query(params![carton_id.to_string()]).map_err(map_db_error)?;

        let mut items = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            items.push(Self::row_to_carton_item(row).map_err(map_db_error)?);
        }
        Ok(items)
    }

    fn mark_label_printed(&self, carton_id: Uuid) -> Result<Carton> {
        with_immediate_transaction(&self.pool, |tx| Self::mark_label_printed_tx(tx, carton_id))
    }

    fn cancel_pack(&self, id: Uuid) -> Result<PackTask> {
        with_immediate_transaction(&self.pool, |tx| Self::cancel_pack_tx(tx, id))
    }

    /// Count pack tasks matching `filter` (same filters as `list_packs`).
    fn count_packs(&self, filter: PackTaskFilter) -> Result<u64> {
        let conn = self.conn()?;
        let mut sql = "SELECT COUNT(*) FROM pack_tasks WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(order_id) = filter.order_id {
            sql.push_str(" AND order_id = ?");
            params_vec.push(Box::new(order_id.to_string()));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(assigned_to) = filter.assigned_to {
            sql.push_str(" AND assigned_to = ?");
            params_vec.push(Box::new(assigned_to));
        }

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let count: i64 =
            conn.query_row(&sql, params_refs.as_slice(), |row| row.get(0)).map_err(map_db_error)?;
        Ok(count as u64)
    }

    // ========================================================================
    // Ship Operations
    // ========================================================================

    fn create_ship(&self, input: CreateShipTask) -> Result<ShipTask> {
        with_immediate_transaction(&self.pool, |tx| Self::create_ship_tx(tx, &input))
    }

    fn get_ship(&self, id: Uuid) -> Result<Option<ShipTask>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT * FROM ship_tasks WHERE id = ?1").map_err(map_db_error)?;
        let mut rows = stmt.query(params![id.to_string()]).map_err(map_db_error)?;

        if let Some(row) = rows.next().map_err(map_db_error)? {
            Ok(Some(Self::row_to_ship(row).map_err(map_db_error)?))
        } else {
            Ok(None)
        }
    }

    fn list_ships(&self, filter: ShipTaskFilter) -> Result<Vec<ShipTask>> {
        let conn = self.conn()?;
        let mut sql = "SELECT * FROM ship_tasks WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(order_id) = filter.order_id {
            sql.push_str(" AND order_id = ?");
            params_vec.push(Box::new(order_id.to_string()));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(carrier) = filter.carrier {
            sql.push_str(" AND carrier = ?");
            params_vec.push(Box::new(carrier));
        }

        sql.push_str(" ORDER BY created_at");

        crate::sqlite::append_uncapped_limit_offset(&mut sql, filter.limit, filter.offset);

        let mut stmt = conn.prepare(&sql).map_err(map_db_error)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let mut rows = stmt.query(params_refs.as_slice()).map_err(map_db_error)?;

        let mut ships = Vec::new();
        while let Some(row) = rows.next().map_err(map_db_error)? {
            ships.push(Self::row_to_ship(row).map_err(map_db_error)?);
        }
        Ok(ships)
    }

    /// Assign (or re-assign) a ship task.
    ///
    /// Legal from `Pending`/`ReadyToShip`/`LabelPrinted`; a shipped or
    /// cancelled task is terminal and cannot change hands.
    fn assign_ship(&self, id: Uuid, assigned_to: &str) -> Result<ShipTask> {
        with_immediate_transaction(&self.pool, |tx| Self::assign_ship_tx(tx, id, assigned_to))
    }

    fn print_label(&self, id: Uuid, label_url: &str) -> Result<ShipTask> {
        with_immediate_transaction(&self.pool, |tx| Self::print_label_tx(tx, id, label_url))
    }

    fn complete_ship(&self, input: CompleteShip) -> Result<ShipTask> {
        with_immediate_transaction(&self.pool, |tx| Self::complete_ship_tx(tx, &input))
    }

    fn cancel_ship(&self, id: Uuid) -> Result<ShipTask> {
        with_immediate_transaction(&self.pool, |tx| Self::cancel_ship_tx(tx, id))
    }

    /// Count ship tasks matching `filter` (same filters as `list_ships`).
    fn count_ships(&self, filter: ShipTaskFilter) -> Result<u64> {
        let conn = self.conn()?;
        let mut sql = "SELECT COUNT(*) FROM ship_tasks WHERE 1=1".to_string();
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(order_id) = filter.order_id {
            sql.push_str(" AND order_id = ?");
            params_vec.push(Box::new(order_id.to_string()));
        }

        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            params_vec.push(Box::new(status.to_string()));
        }

        if let Some(carrier) = filter.carrier {
            sql.push_str(" AND carrier = ?");
            params_vec.push(Box::new(carrier));
        }

        let params_refs: Vec<&dyn rusqlite::ToSql> =
            params_vec.iter().map(std::convert::AsRef::as_ref).collect();
        let count: i64 =
            conn.query_row(&sql, params_refs.as_slice(), |row| row.get(0)).map_err(map_db_error)?;
        Ok(count as u64)
    }

    // ========================================================================
    // Workflow Helpers
    // ========================================================================

    fn create_picks_for_order(
        &self,
        order_id: OrderId,
        warehouse_id: i32,
    ) -> Result<Vec<PickTask>> {
        with_immediate_transaction(&self.pool, |tx| {
            Self::create_picks_for_order_tx(tx, order_id, warehouse_id)
        })
    }

    fn is_order_ready_to_pack(&self, order_id: OrderId) -> Result<bool> {
        let conn = self.conn()?;

        let incomplete: i64 = conn.query_row(
            "SELECT COUNT(*) FROM pick_tasks WHERE order_id = ?1 AND status NOT IN ('completed', 'short', 'cancelled')",
            params![order_id.to_string()],
            |row| row.get(0),
        ).map_err(map_db_error)?;

        Ok(incomplete == 0)
    }

    fn is_order_ready_to_ship(&self, order_id: OrderId) -> Result<bool> {
        let conn = self.conn()?;

        let completed: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pack_tasks WHERE order_id = ?1 AND status = 'completed'",
                params![order_id.to_string()],
                |row| row.get(0),
            )
            .map_err(map_db_error)?;

        Ok(completed > 0)
    }

    // ========================================================================
    // Batch Operations
    // ========================================================================

    fn create_waves_batch(&self, inputs: Vec<CreateWave>) -> Result<BatchResult<Wave>> {
        stateset_core::validate_batch_size(&inputs)?;
        let mut result = BatchResult::new();

        for (index, input) in inputs.into_iter().enumerate() {
            match self.create_wave(input) {
                Ok(wave) => result.record_success(wave),
                Err(e) => result.record_failure(index, None, &e),
            }
        }

        Ok(result)
    }

    fn get_picks_batch(&self, ids: Vec<Uuid>) -> Result<Vec<PickTask>> {
        let mut picks = Vec::new();
        for id in ids {
            if let Some(pick) = self.get_pick(id)? {
                picks.push(pick);
            }
        }
        Ok(picks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteDatabase;
    use rust_decimal_macros::dec;
    use stateset_core::{
        CompletePick, CreatePackTask, CreatePickTask, CreateWave, FulfillmentRepository, OrderId,
        OrderItemId, PickTaskFilter, WarehouseRepository, WaveFilter, WaveStatus,
    };

    /// Build an in-memory DB and bootstrap a warehouse + location.
    /// Returns (fulfillment repo, warehouse id, location id).
    /// Pick tasks FK both warehouses(id) and locations(id) per migration 018.
    fn fresh_setup() -> (SqliteFulfillmentRepository, i32, i32) {
        let (db, wh_id, loc_id) = fresh_setup_db();
        (db.fulfillment(), wh_id, loc_id)
    }

    /// Like [`fresh_setup`] but hands back the database itself, for tests
    /// that also need orders (waves refuse order ids that do not exist).
    fn fresh_setup_db() -> (SqliteDatabase, i32, i32) {
        let db = SqliteDatabase::in_memory().expect("in-memory");
        let wh = db
            .warehouse()
            .create_warehouse(stateset_core::CreateWarehouse {
                code: "WH-FULFIL".into(),
                name: "Fulfillment Test Warehouse".into(),
                warehouse_type: stateset_core::WarehouseType::Distribution,
                address: stateset_core::WarehouseAddress {
                    street1: "1 Test St".into(),
                    street2: None,
                    city: "Test City".into(),
                    state: "TC".into(),
                    postal_code: "00000".into(),
                    country: "US".into(),
                    phone: None,
                },
                timezone: None,
            })
            .expect("create warehouse");
        let loc = db
            .warehouse()
            .create_location(stateset_core::CreateLocation {
                warehouse_id: wh.id,
                code: Some("PICK-1".into()),
                location_type: stateset_core::LocationType::Pick,
                is_pickable: Some(true),
                is_receivable: Some(true),
                ..Default::default()
            })
            .expect("create location");
        (db, wh.id, loc.id)
    }

    /// A real order row (with its customer), since `wave_orders` only accepts
    /// orders that exist.
    fn seed_order(db: &SqliteDatabase) -> OrderId {
        use stateset_core::{
            CreateCustomer, CreateOrder, CreateOrderItem, CustomerRepository, OrderRepository,
            ProductId,
        };
        let customer = db
            .customers()
            .create(CreateCustomer {
                email: format!("wave-{}@example.com", Uuid::new_v4().simple()),
                first_name: "Wave".into(),
                last_name: "Order".into(),
                ..Default::default()
            })
            .expect("create customer");
        db.orders()
            .create(CreateOrder {
                customer_id: customer.id,
                items: vec![CreateOrderItem {
                    product_id: ProductId::new(),
                    sku: "SKU-WAVE".into(),
                    name: "Widget".into(),
                    quantity: 1,
                    unit_price: dec!(10.00),
                    ..Default::default()
                }],
                ..Default::default()
            })
            .expect("create order")
            .id
    }

    fn fresh_repo() -> SqliteFulfillmentRepository {
        fresh_setup().0
    }

    /// Put `qty` units of `sku` on the shelf at `location_id`, at both ledger
    /// levels (bin and warehouse balance).
    ///
    /// Completing a pick now takes the units out of the bin and allocates them
    /// at warehouse level, so a pick test has to stock both first — picking
    /// stock the warehouse does not hold is exactly what the ledger refuses.
    fn seed_location_stock(
        repo: &SqliteFulfillmentRepository,
        warehouse_id: i32,
        location_id: i32,
        sku: &str,
        qty: &str,
    ) {
        let conn = repo.pool.get().expect("conn");
        conn.execute(
            "INSERT INTO location_inventory
             (location_id, sku, lot_id, quantity_on_hand, quantity_reserved, updated_at)
             VALUES (?1, ?2, '', ?3, '0', datetime('now'))
             ON CONFLICT(location_id, sku, lot_id)
             DO UPDATE SET quantity_on_hand = excluded.quantity_on_hand",
            params![location_id, sku, qty],
        )
        .expect("seed location stock");
        conn.execute(
            "INSERT OR IGNORE INTO inventory_items (sku, name) VALUES (?1, ?1)",
            params![sku],
        )
        .expect("seed item");
        conn.execute(
            "INSERT OR IGNORE INTO inventory_locations (id, name, code)
             SELECT id, name, code FROM warehouses WHERE id = ?1",
            params![warehouse_id],
        )
        .expect("seed inventory location");
        conn.execute(
            "INSERT INTO inventory_balances
             (item_id, location_id, quantity_on_hand, quantity_allocated, quantity_available,
              updated_at)
             SELECT id, ?2, ?3, '0', ?3, datetime('now') FROM inventory_items WHERE sku = ?1
             ON CONFLICT(item_id, location_id) DO UPDATE SET
                 quantity_on_hand = excluded.quantity_on_hand,
                 quantity_available = excluded.quantity_available",
            params![sku, warehouse_id, qty],
        )
        .expect("seed warehouse balance");
    }

    fn make_wave(
        repo: &SqliteFulfillmentRepository,
        warehouse_id: i32,
        orders: Vec<OrderId>,
    ) -> Wave {
        repo.create_wave(CreateWave {
            warehouse_id,
            order_ids: orders,
            priority: Some(5),
            notes: Some("test wave".into()),
            created_by: Some("alice".into()),
        })
        .expect("create wave")
    }

    fn make_pick(
        repo: &SqliteFulfillmentRepository,
        warehouse_id: i32,
        location_id: i32,
        wave: Option<FulfillmentId>,
        order: OrderId,
        sku: &str,
    ) -> PickTask {
        repo.create_pick(CreatePickTask {
            wave_id: wave,
            order_id: order,
            order_item_id: OrderItemId::new(),
            warehouse_id,
            sku: sku.into(),
            product_name: Some(format!("Product {sku}")),
            source_location_id: location_id,
            quantity_requested: dec!(5),
            lot_id: None,
            serial_number: None,
            priority: Some(1),
            notes: None,
        })
        .expect("create pick")
    }

    #[test]
    fn binding_create_wave_rejects_unknown_order_and_writes_nothing() {
        // Regression: `wave_orders` rows were inserted for any UUID, so an
        // unknown order id was accepted and counted.
        let (db, wh_id, _) = fresh_setup_db();
        let repo = db.fulfillment();
        let known = seed_order(&db);
        let unknown = OrderId::new();
        let err = repo
            .create_wave(CreateWave {
                warehouse_id: wh_id,
                order_ids: vec![known, unknown],
                priority: None,
                notes: None,
                created_by: None,
            })
            .expect_err("an unknown order must be refused");
        assert!(
            matches!(err, CommerceError::OrderNotFound(id) if id == unknown.into_uuid()),
            "got {err:?}"
        );
        assert!(
            repo.list_waves(WaveFilter::default()).expect("list").is_empty(),
            "no wave header may be written"
        );
        let conn = repo.pool.get().expect("conn");
        let rows: i64 =
            conn.query_row("SELECT COUNT(*) FROM wave_orders", [], |r| r.get(0)).expect("count");
        assert_eq!(rows, 0, "no wave_orders rows may be written");
    }

    #[test]
    fn create_wave_starts_in_draft_with_orders() {
        let (db, wh_id, _) = fresh_setup_db();
        let repo = db.fulfillment();
        let order_a = seed_order(&db);
        let order_b = seed_order(&db);
        let wave = make_wave(&repo, wh_id, vec![order_a, order_b]);
        assert_eq!(wave.warehouse_id, wh_id);
        assert_eq!(wave.status, WaveStatus::Draft);
        assert!(!wave.wave_number.is_empty());

        let orders = repo.get_wave_orders(wave.id).expect("ok");
        assert_eq!(orders.len(), 2);
        assert!(orders.contains(&order_a) && orders.contains(&order_b));
    }

    #[test]
    fn get_wave_and_get_wave_by_number_round_trip() {
        let (db, wh_id, _) = fresh_setup_db();
        let repo = db.fulfillment();
        let wave = make_wave(&repo, wh_id, vec![seed_order(&db)]);
        let by_id = repo.get_wave(wave.id).expect("ok").expect("found");
        assert_eq!(by_id.id, wave.id);
        let by_num = repo.get_wave_by_number(&wave.wave_number).expect("ok").expect("found");
        assert_eq!(by_num.id, wave.id);
        assert!(repo.get_wave_by_number("missing").expect("ok").is_none());
    }

    #[test]
    fn complete_wave_transitions_status() {
        // NOTE: this test used to complete straight from `Draft`. Completing a
        // wave that was never released is no longer a legal transition (only
        // Released/InProgress -> Completed), so the wave is released first;
        // `complete_wave_rejects_draft_wave` pins the new rule.
        let (db, wh_id, _) = fresh_setup_db();
        let repo = db.fulfillment();
        let wave = make_wave(&repo, wh_id, vec![seed_order(&db)]);
        repo.release_wave(wave.id).expect("release");
        let done = repo.complete_wave(wave.id).expect("complete");
        assert_eq!(done.status, WaveStatus::Completed);
    }

    #[test]
    fn complete_wave_rejects_draft_wave() {
        let (db, wh_id, _) = fresh_setup_db();
        let repo = db.fulfillment();
        let wave = make_wave(&repo, wh_id, vec![seed_order(&db)]);
        let err = repo.complete_wave(wave.id).expect_err("a draft wave was never on the floor");
        assert!(matches!(err, CommerceError::Conflict(_)), "got {err:?}");
        let after = repo.get_wave(wave.id).expect("get").expect("exists");
        assert_eq!(after.status, WaveStatus::Draft, "status must be unchanged");
    }

    /// The status guards are expressed as SQL string literals; if an enum's
    /// `Display` ever drifts from those literals the guards would silently stop
    /// matching (allowing everything, or nothing). Pin the mapping.
    #[test]
    fn status_sql_literals_match_enum_display() {
        assert_eq!(WaveStatus::Draft.to_string(), "draft");
        assert_eq!(WaveStatus::Released.to_string(), "released");
        assert_eq!(WaveStatus::InProgress.to_string(), "in_progress");
        assert_eq!(WaveStatus::Completed.to_string(), "completed");
        assert_eq!(WaveStatus::Cancelled.to_string(), "cancelled");

        assert_eq!(PickStatus::Pending.to_string(), "pending");
        assert_eq!(PickStatus::Assigned.to_string(), "assigned");
        assert_eq!(PickStatus::InProgress.to_string(), "in_progress");
        assert_eq!(PickStatus::Completed.to_string(), "completed");
        assert_eq!(PickStatus::Short.to_string(), "short");
        assert_eq!(PickStatus::Cancelled.to_string(), "cancelled");

        assert_eq!(PackStatus::Pending.to_string(), "pending");
        assert_eq!(PackStatus::ReadyToPack.to_string(), "ready_to_pack");
        assert_eq!(PackStatus::Assigned.to_string(), "assigned");
        assert_eq!(PackStatus::InProgress.to_string(), "in_progress");
        assert_eq!(PackStatus::Completed.to_string(), "completed");
        assert_eq!(PackStatus::Cancelled.to_string(), "cancelled");

        assert_eq!(ShipStatus::Pending.to_string(), "pending");
        assert_eq!(ShipStatus::ReadyToShip.to_string(), "ready_to_ship");
        assert_eq!(ShipStatus::LabelPrinted.to_string(), "label_printed");
        assert_eq!(ShipStatus::Shipped.to_string(), "shipped");
        assert_eq!(ShipStatus::Cancelled.to_string(), "cancelled");
    }

    #[test]
    fn cancel_wave_transitions_status() {
        let (db, wh_id, _) = fresh_setup_db();
        let repo = db.fulfillment();
        let wave = make_wave(&repo, wh_id, vec![seed_order(&db)]);
        let cancelled = repo.cancel_wave(wave.id).expect("cancel");
        assert_eq!(cancelled.status, WaveStatus::Cancelled);
    }

    #[test]
    fn list_waves_filters_by_warehouse() {
        let (db, wh_id, _) = fresh_setup_db();
        let repo = db.fulfillment();
        make_wave(&repo, wh_id, vec![seed_order(&db)]);
        make_wave(&repo, wh_id, vec![seed_order(&db)]);
        let waves = repo
            .list_waves(WaveFilter { warehouse_id: Some(wh_id), ..Default::default() })
            .expect("list");
        assert!(waves.len() >= 2);
        assert!(waves.iter().all(|w| w.warehouse_id == wh_id));
    }

    #[test]
    fn create_pick_round_trips_and_lists_for_order() {
        let (repo, wh_id, loc_id) = fresh_setup();
        let order = OrderId::new();
        let pick = make_pick(&repo, wh_id, loc_id, None, order, "SKU-1");
        assert_eq!(pick.order_id, order);
        assert_eq!(pick.quantity_requested, dec!(5));

        let by_id = repo.get_pick(pick.id).expect("ok").expect("found");
        assert_eq!(by_id.id, pick.id);

        let for_order = repo.get_picks_for_order(order).expect("ok");
        assert_eq!(for_order.len(), 1);
    }

    #[test]
    fn start_and_complete_pick_transitions() {
        let (repo, wh_id, loc_id) = fresh_setup();
        let order = OrderId::new();
        seed_location_stock(&repo, wh_id, loc_id, "SKU-START", "5");
        let pick = make_pick(&repo, wh_id, loc_id, None, order, "SKU-START");
        let started = repo.start_pick(pick.id).expect("start");
        assert_ne!(started.status, pick.status, "status should change after start");

        let completed = repo
            .complete_pick(CompletePick {
                pick_id: pick.id,
                quantity_picked: dec!(5),
                quantity_short: None,
                short_reason: None,
                lot_id: None,
                serial_number: None,
                completed_by: Some("alice".into()),
            })
            .expect("complete");
        assert_eq!(completed.id, pick.id);
        assert_eq!(completed.quantity_picked, dec!(5));
    }

    #[test]
    fn pick_quantity_claims_cannot_exceed_or_reverse_the_request() {
        let (repo, wh_id, loc_id) = fresh_setup();
        let pick = make_pick(&repo, wh_id, loc_id, None, OrderId::new(), "SKU-QUANTITY");

        for (picked, short) in
            [(dec!(-1), dec!(0)), (dec!(0), dec!(-1)), (dec!(6), dec!(0)), (dec!(3), dec!(3))]
        {
            assert!(
                repo.complete_pick(CompletePick {
                    pick_id: pick.id,
                    quantity_picked: picked,
                    quantity_short: Some(short),
                    short_reason: None,
                    lot_id: None,
                    serial_number: None,
                    completed_by: None,
                })
                .is_err(),
                "picked={picked}, short={short} must be rejected"
            );
            assert_eq!(repo.get_pick(pick.id).unwrap().unwrap().status, pick.status);
        }

        for short in [dec!(-1), dec!(6)] {
            assert!(repo.report_short(pick.id, short, "invalid").is_err());
            assert_eq!(repo.get_pick(pick.id).unwrap().unwrap().status, pick.status);
        }
        let finalized = repo.report_short(pick.id, dec!(5), "unavailable").unwrap();
        assert_eq!(finalized.quantity_short, dec!(5));

        seed_location_stock(&repo, wh_id, loc_id, "SKU-VALID", "5");
        let valid = make_pick(&repo, wh_id, loc_id, None, OrderId::new(), "SKU-VALID");
        let finalized = repo
            .complete_pick(CompletePick {
                pick_id: valid.id,
                quantity_picked: dec!(2),
                quantity_short: Some(dec!(3)),
                short_reason: Some("only two available".into()),
                lot_id: None,
                serial_number: None,
                completed_by: None,
            })
            .expect("exact boundary is accepted");
        assert_eq!(finalized.quantity_picked + finalized.quantity_short, dec!(5));
    }

    #[test]
    fn cancel_pick_changes_status() {
        let (repo, wh_id, loc_id) = fresh_setup();
        let pick = make_pick(&repo, wh_id, loc_id, None, OrderId::new(), "SKU-CN");
        let cancelled = repo.cancel_pick(pick.id).expect("cancel");
        assert_ne!(cancelled.status, pick.status);
    }

    #[test]
    fn list_picks_filters_by_order() {
        let (repo, wh_id, loc_id) = fresh_setup();
        let order_a = OrderId::new();
        let order_b = OrderId::new();
        make_pick(&repo, wh_id, loc_id, None, order_a, "A1");
        make_pick(&repo, wh_id, loc_id, None, order_a, "A2");
        make_pick(&repo, wh_id, loc_id, None, order_b, "B1");

        let picks_a = repo
            .list_picks(PickTaskFilter { order_id: Some(order_a), ..Default::default() })
            .expect("a");
        assert_eq!(picks_a.len(), 2);
    }

    #[test]
    fn get_picks_for_wave_returns_picks() {
        let (db, wh_id, loc_id) = fresh_setup_db();
        let repo = db.fulfillment();
        let order = seed_order(&db);
        let wave = make_wave(&repo, wh_id, vec![order]);
        make_pick(&repo, wh_id, loc_id, Some(wave.id), order, "WV-1");
        make_pick(&repo, wh_id, loc_id, Some(wave.id), order, "WV-2");
        let picks = repo.get_picks_for_wave(wave.id).expect("ok");
        assert_eq!(picks.len(), 2);
    }

    #[test]
    fn create_pack_task_round_trips() {
        let repo = fresh_repo();
        let order = OrderId::new();
        let pack = repo
            .create_pack(CreatePackTask { order_id: order, notes: Some("ship by tomorrow".into()) })
            .expect("create pack");
        assert_eq!(pack.order_id, order);
        let by_id = repo.get_pack(pack.id).expect("ok").expect("found");
        assert_eq!(by_id.id, pack.id);
    }

    #[test]
    fn get_unknown_wave_returns_none() {
        let repo = fresh_repo();
        assert!(repo.get_wave(stateset_core::FulfillmentId::new()).expect("ok").is_none());
    }

    #[test]
    fn get_unknown_pick_returns_none() {
        let repo = fresh_repo();
        assert!(repo.get_pick(Uuid::new_v4()).expect("ok").is_none());
    }

    // ----- W2: waves.pick_count is maintained and gates completion -----

    #[test]
    fn pick_count_tracks_inserted_and_cancelled_picks() {
        let (db, wh_id, loc_id) = fresh_setup_db();
        let repo = db.fulfillment();
        let order = seed_order(&db);
        let wave = make_wave(&repo, wh_id, vec![order]);
        assert_eq!(wave.pick_count, 0);

        let a = make_pick(&repo, wh_id, loc_id, Some(wave.id), order, "SKU-A");
        let _b = make_pick(&repo, wh_id, loc_id, Some(wave.id), order, "SKU-B");
        let w = repo.get_wave(wave.id).expect("get").expect("exists");
        assert_eq!(w.pick_count, 2);

        repo.cancel_pick(a.id).expect("cancel");
        let w = repo.get_wave(wave.id).expect("get").expect("exists");
        assert_eq!(w.pick_count, 1);

        // Picks without a wave never touch a counter.
        make_pick(&repo, wh_id, loc_id, None, order, "SKU-C");
        let w = repo.get_wave(wave.id).expect("get").expect("exists");
        assert_eq!(w.pick_count, 1);
    }

    #[test]
    fn complete_wave_refuses_while_picks_are_open() {
        let (db, wh_id, loc_id) = fresh_setup_db();
        let repo = db.fulfillment();
        let order = seed_order(&db);
        let wave = make_wave(&repo, wh_id, vec![order]);
        seed_location_stock(&repo, wh_id, loc_id, "SKU-A", "5");
        let p1 = make_pick(&repo, wh_id, loc_id, Some(wave.id), order, "SKU-A");
        let p2 = make_pick(&repo, wh_id, loc_id, Some(wave.id), order, "SKU-B");
        repo.release_wave(wave.id).expect("release");

        let err = repo.complete_wave(wave.id).expect_err("0 of 2 picks done");
        assert!(
            matches!(err, CommerceError::ValidationError(ref m) if m.contains("2 pick task(s) still open")),
            "got {err:?}"
        );
        let w = repo.get_wave(wave.id).expect("get").expect("exists");
        assert_eq!(w.status, WaveStatus::Released, "status must be unchanged");

        repo.complete_pick(CompletePick {
            pick_id: p1.id,
            quantity_picked: dec!(5),
            quantity_short: None,
            short_reason: None,
            lot_id: None,
            serial_number: None,
            completed_by: None,
        })
        .expect("complete p1");
        assert!(repo.complete_wave(wave.id).is_err(), "1 of 2 picks done");

        // A cancelled pick is no longer open, so the wave can complete.
        repo.cancel_pick(p2.id).expect("cancel p2");
        let done = repo.complete_wave(wave.id).expect("all picks finalized");
        assert_eq!(done.status, WaveStatus::Completed);
        assert_eq!(done.pick_count, 1);
        assert_eq!(done.completed_pick_count, 1);
    }

    #[test]
    fn complete_wave_treats_short_picks_as_finalized() {
        let (db, wh_id, loc_id) = fresh_setup_db();
        let repo = db.fulfillment();
        let order = seed_order(&db);
        let wave = make_wave(&repo, wh_id, vec![order]);
        let p = make_pick(&repo, wh_id, loc_id, Some(wave.id), order, "SKU-A");
        repo.release_wave(wave.id).expect("release");
        repo.report_short(p.id, dec!(5), "out of stock").expect("short");
        repo.complete_wave(wave.id).expect("short pick is finalized");
    }

    #[test]
    fn create_pick_rejects_completed_or_cancelled_wave() {
        let (db, wh_id, loc_id) = fresh_setup_db();
        let repo = db.fulfillment();
        let order = seed_order(&db);
        let wave = make_wave(&repo, wh_id, vec![order]);
        repo.release_wave(wave.id).expect("release");
        repo.complete_wave(wave.id).expect("complete empty wave");

        let err = repo
            .create_pick(CreatePickTask {
                wave_id: Some(wave.id),
                order_id: order,
                order_item_id: OrderItemId::new(),
                warehouse_id: wh_id,
                sku: "SKU-LATE".into(),
                product_name: None,
                source_location_id: loc_id,
                quantity_requested: dec!(1),
                lot_id: None,
                serial_number: None,
                priority: None,
                notes: None,
            })
            .expect_err("wave is completed");
        assert!(matches!(err, CommerceError::Conflict(_)), "got {err:?}");
        assert!(repo.get_picks_for_wave(wave.id).expect("picks").is_empty(), "insert rolled back");

        let err = repo
            .create_pick(CreatePickTask {
                wave_id: Some(FulfillmentId::new()),
                order_id: order,
                order_item_id: OrderItemId::new(),
                warehouse_id: wh_id,
                sku: "SKU-NOWAVE".into(),
                product_name: None,
                source_location_id: loc_id,
                quantity_requested: dec!(1),
                lot_id: None,
                serial_number: None,
                priority: None,
                notes: None,
            })
            .expect_err("wave does not exist");
        assert!(matches!(err, CommerceError::NotFound), "got {err:?}");
    }
}
