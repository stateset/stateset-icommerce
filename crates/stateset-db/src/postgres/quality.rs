//! PostgreSQL implementation of Quality Control repository

use super::{PgLotRepository, map_db_error};
use chrono::Utc;
use rust_decimal::Decimal;
use sqlx::FromRow;
use sqlx::Postgres;
use sqlx::postgres::PgPool;
use stateset_core::traits::QualityRepository;
use stateset_core::{
    CommerceError, CreateDefectCode, CreateInspection, CreateNonConformance, CreateQualityHold,
    DefectCode, Inspection, InspectionFilter, InspectionItem, InspectionResult, InspectionStatus,
    InspectionType, Lot, LotStatus, NcrStatus, NonConformance, NonConformanceFilter, QualityHold,
    QualityHoldFilter, RecordInspectionResult, ReleaseQualityHold, Result, UpdateInspection,
    UpdateNonConformance,
};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PgQualityRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct InspectionRow {
    id: Uuid,
    inspection_number: String,
    inspection_type: String,
    reference_type: String,
    reference_id: Uuid,
    status: String,
    inspector_id: Option<String>,
    scheduled_at: Option<chrono::DateTime<Utc>>,
    started_at: Option<chrono::DateTime<Utc>>,
    completed_at: Option<chrono::DateTime<Utc>>,
    notes: Option<String>,
    created_at: chrono::DateTime<Utc>,
    updated_at: chrono::DateTime<Utc>,
}

#[derive(FromRow)]
struct InspectionItemRow {
    id: Uuid,
    inspection_id: Uuid,
    sku: String,
    lot_number: Option<String>,
    serial_number: Option<String>,
    quantity_inspected: Decimal,
    quantity_passed: Decimal,
    quantity_failed: Decimal,
    defect_codes: serde_json::Value,
    measurements: Option<serde_json::Value>,
    result: String,
    notes: Option<String>,
    created_at: chrono::DateTime<Utc>,
}

#[derive(FromRow)]
struct NcrRow {
    id: Uuid,
    ncr_number: String,
    inspection_id: Option<Uuid>,
    source: String,
    severity: String,
    status: String,
    sku: String,
    lot_number: Option<String>,
    serial_number: Option<String>,
    quantity_affected: Decimal,
    description: String,
    root_cause: Option<String>,
    corrective_action: Option<String>,
    preventive_action: Option<String>,
    disposition: Option<String>,
    disposition_quantity: Option<Decimal>,
    assigned_to: Option<String>,
    created_at: chrono::DateTime<Utc>,
    updated_at: chrono::DateTime<Utc>,
    closed_at: Option<chrono::DateTime<Utc>>,
}

#[derive(FromRow)]
struct HoldRow {
    id: Uuid,
    sku: String,
    lot_number: Option<String>,
    serial_number: Option<String>,
    location_id: Option<i32>,
    quantity_held: Decimal,
    reason: String,
    hold_type: String,
    ncr_id: Option<Uuid>,
    inspection_id: Option<Uuid>,
    placed_by: String,
    released_by: Option<String>,
    release_notes: Option<String>,
    placed_at: chrono::DateTime<Utc>,
    released_at: Option<chrono::DateTime<Utc>>,
    expires_at: Option<chrono::DateTime<Utc>>,
}

#[derive(FromRow)]
struct DefectRow {
    id: Uuid,
    code: String,
    name: String,
    description: Option<String>,
    category: String,
    severity: String,
    is_active: bool,
    created_at: chrono::DateTime<Utc>,
}

impl PgQualityRepository {
    async fn read_hold_on(conn: &mut sqlx::PgConnection, id: Uuid) -> Result<Option<QualityHold>> {
        let row = sqlx::query_as::<_, HoldRow>(
            "SELECT id, sku, lot_number, serial_number, location_id, quantity_held, reason, hold_type,
                    ncr_id, inspection_id, placed_by, released_by, release_notes, placed_at, released_at, expires_at
             FROM quality_holds WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_hold).transpose()
    }
    pub(super) async fn create_inspection_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateInspection,
    ) -> Result<Inspection> {
        let id = Uuid::new_v4();
        let inspection_number = Self::generate_inspection_number();
        let now = Utc::now();

        sqlx::query(
            "INSERT INTO inspections (id, inspection_number, inspection_type, reference_type, reference_id,
                status, inspector_id, scheduled_at, notes, created_at, updated_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(&inspection_number)
        .bind(input.inspection_type.to_string())
        .bind(&input.reference_type)
        .bind(input.reference_id)
        .bind(InspectionStatus::Pending.to_string())
        .bind(&input.inspector_id)
        .bind(input.scheduled_at)
        .bind(&input.notes)
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let mut items = Vec::with_capacity(input.items.len());
        for item_input in &input.items {
            let item_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO inspection_items (id, inspection_id, sku, lot_number, serial_number,
                    quantity_inspected, quantity_passed, quantity_failed, defect_codes, result, created_at)
                 VALUES ($1,$2,$3,$4,$5,$6,0,0,$7,$8,$9)",
            )
            .bind(item_id)
            .bind(id)
            .bind(&item_input.sku)
            .bind(&item_input.lot_number)
            .bind(&item_input.serial_number)
            .bind(item_input.quantity_to_inspect)
            .bind(serde_json::json!([]))
            .bind(InspectionResult::Pending.to_string())
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            items.push(InspectionItem {
                id: item_id,
                inspection_id: id,
                sku: item_input.sku.clone(),
                lot_number: item_input.lot_number.clone(),
                serial_number: item_input.serial_number.clone(),
                quantity_inspected: item_input.quantity_to_inspect,
                quantity_passed: Decimal::ZERO,
                quantity_failed: Decimal::ZERO,
                defect_codes: vec![],
                measurements: None,
                result: InspectionResult::Pending,
                notes: None,
                created_at: now,
            });
        }

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "inspection.created",
                aggregate_type: "inspection",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "inspection_id": id_str,
                    "inspection_number": inspection_number,
                    "inspection_type": input.inspection_type.to_string(),
                    "reference_type": input.reference_type,
                    "reference_id": input.reference_id.to_string(),
                    "status": InspectionStatus::Pending.to_string(),
                    "item_count": items.len(),
                }),
            },
        )
        .await?;

        Ok(Inspection {
            id,
            inspection_number,
            inspection_type: input.inspection_type,
            reference_type: input.reference_type,
            reference_id: input.reference_id,
            status: InspectionStatus::Pending,
            inspector_id: input.inspector_id,
            scheduled_at: input.scheduled_at,
            started_at: None,
            completed_at: None,
            notes: input.notes,
            items,
            created_at: now,
            updated_at: now,
        })
    }
    pub(super) async fn start_inspection_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Inspection> {
        let now = Utc::now();

        let inspection =
            Self::load_inspection_for_update(tx, id).await?.ok_or(CommerceError::NotFound)?;
        if !inspection.can_start() {
            return Err(CommerceError::ValidationError(format!(
                "Cannot start inspection {}: status is {} (must be pending or scheduled)",
                inspection.inspection_number, inspection.status
            )));
        }

        // Status-conditional so a concurrent start cannot re-stamp started_at.
        let updated = sqlx::query(
            "UPDATE inspections SET status = $1, started_at = $2, updated_at = $3
             WHERE id = $4 AND status = $5",
        )
        .bind(InspectionStatus::InProgress.to_string())
        .bind(now)
        .bind(now)
        .bind(id)
        .bind(inspection.status.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if updated != 1 {
            return Err(CommerceError::ValidationError(format!(
                "Cannot start inspection {}: status changed concurrently",
                inspection.inspection_number
            )));
        }

        let started =
            Self::load_inspection_for_update(tx, id).await?.ok_or(CommerceError::NotFound)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "inspection.started",
                aggregate_type: "inspection",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "inspection_id": id_str,
                    "inspection_number": started.inspection_number,
                    "previous_status": inspection.status.to_string(),
                    "status": started.status.to_string(),
                }),
            },
        )
        .await?;
        Ok(started)
    }
    pub(super) async fn complete_inspection_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Inspection> {
        let now = Utc::now();

        let inspection =
            Self::load_inspection_for_update(tx, id).await?.ok_or(CommerceError::NotFound)?;
        if !inspection.can_complete() {
            return Err(CommerceError::ValidationError(format!(
                "Cannot complete inspection {}: status is {} (must be in_progress)",
                inspection.inspection_number, inspection.status
            )));
        }
        if !inspection.all_items_inspected() {
            let pending =
                inspection.items.iter().filter(|i| i.result == InspectionResult::Pending).count();
            return Err(CommerceError::ValidationError(format!(
                "Cannot complete inspection {}: {pending} item(s) still pending a result",
                inspection.inspection_number
            )));
        }

        // Every item has a result, so this is Passed / PartialPass / Failed.
        let overall_status = inspection.calculate_overall_result();

        let updated = sqlx::query(
            "UPDATE inspections SET status = $1, completed_at = $2, updated_at = $3
             WHERE id = $4 AND status = $5",
        )
        .bind(overall_status.to_string())
        .bind(now)
        .bind(now)
        .bind(id)
        .bind(InspectionStatus::InProgress.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if updated != 1 {
            return Err(CommerceError::ValidationError(format!(
                "Cannot complete inspection {}: status changed concurrently",
                inspection.inspection_number
            )));
        }

        // A failed inspection blocks the inspected stock atomically with the
        // verdict: the lot(s) go to quarantine in this same transaction.
        Self::quarantine_failed_lots_on(tx, &inspection, overall_status, now).await?;

        let completed =
            Self::load_inspection_for_update(tx, id).await?.ok_or(CommerceError::NotFound)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "inspection.completed",
                aggregate_type: "inspection",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "inspection_id": id_str,
                    "inspection_number": completed.inspection_number,
                    "status": completed.status.to_string(),
                }),
            },
        )
        .await?;
        Ok(completed)
    }
    pub(super) async fn create_ncr_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateNonConformance,
    ) -> Result<NonConformance> {
        let id = Uuid::new_v4();
        let ncr_number = Self::generate_ncr_number();
        let now = Utc::now();

        sqlx::query(
            "INSERT INTO non_conformances (id, ncr_number, inspection_id, source, severity, status, sku,
                lot_number, serial_number, quantity_affected, description, assigned_to, created_at, updated_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(id)
        .bind(&ncr_number)
        .bind(input.inspection_id)
        .bind(input.source.to_string())
        .bind(input.severity.to_string())
        .bind(NcrStatus::Open.to_string())
        .bind(&input.sku)
        .bind(&input.lot_number)
        .bind(&input.serial_number)
        .bind(input.quantity_affected)
        .bind(&input.description)
        .bind(&input.assigned_to)
        .bind(now)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ncr.created",
                aggregate_type: "ncr",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "ncr_id": id_str,
                    "ncr_number": ncr_number,
                    "inspection_id": input.inspection_id.map(|i| i.to_string()),
                    "source": input.source.to_string(),
                    "severity": input.severity.to_string(),
                    "status": NcrStatus::Open.to_string(),
                    "sku": input.sku,
                    "lot_number": input.lot_number,
                    "quantity_affected": input.quantity_affected.to_string(),
                }),
            },
        )
        .await?;
        let created = Self::load_ncr_on(tx, id).await?;
        Ok(created)
    }
    pub(super) async fn update_ncr_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        input: UpdateNonConformance,
    ) -> Result<NonConformance> {
        let now = Utc::now();

        let existing = Self::load_ncr_on(tx, id).await?;
        Self::ensure_ncr_open(&existing, "update")?;
        // Judge the NCR as this update leaves it: an update that sets the
        // disposition may also close.
        if input.status == Some(NcrStatus::Closed) && input.disposition.is_none() {
            existing.ensure_closable()?;
        }

        let updated = sqlx::query(
            r#"
            UPDATE non_conformances SET
                status = COALESCE($1, status),
                severity = COALESCE($2, severity),
                root_cause = COALESCE($3, root_cause),
                corrective_action = COALESCE($4, corrective_action),
                preventive_action = COALESCE($5, preventive_action),
                disposition = COALESCE($6, disposition),
                disposition_quantity = COALESCE($7, disposition_quantity),
                assigned_to = COALESCE($8, assigned_to),
                updated_at = $9,
                closed_at = COALESCE($12, closed_at)
            WHERE id = $10 AND status = $11
            "#,
        )
        .bind(input.status.map(|s| s.to_string()))
        .bind(input.severity.map(|s| s.to_string()))
        .bind(input.root_cause)
        .bind(input.corrective_action)
        .bind(input.preventive_action)
        .bind(input.disposition.map(|d| d.to_string()))
        .bind(input.disposition_quantity)
        .bind(input.assigned_to)
        .bind(now)
        .bind(id)
        .bind(existing.status.to_string())
        // Closing through update records the close time, as close_ncr does.
        .bind((input.status == Some(NcrStatus::Closed)).then_some(now))
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if updated.rows_affected() != 1 {
            return Err(CommerceError::ValidationError(format!(
                "Cannot update NCR {} ({}): status changed concurrently",
                existing.ncr_number, existing.id
            )));
        }

        let result = Self::load_ncr_on(tx, id).await?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "ncr.updated",
                aggregate_type: "ncr",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "ncr_id": id_str,
                    "ncr_number": result.ncr_number,
                    "sku": result.sku,
                    "previous_status": existing.status.to_string(),
                    "status": result.status.to_string(),
                    "severity": result.severity.to_string(),
                    "disposition": result.disposition.map(|d| d.to_string()),
                    "disposition_quantity": result.disposition_quantity.map(|q| q.to_string()),
                }),
            },
        )
        .await?;
        Ok(result)
    }
    pub(super) async fn finish_ncr_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        to: NcrStatus,
    ) -> Result<NonConformance> {
        let now = Utc::now();

        let ncr = Self::load_ncr_on(tx, id).await?;
        if ncr.status == to {
            return Ok(ncr); // Idempotent.
        }
        Self::ensure_ncr_open(&ncr, if to == NcrStatus::Closed { "close" } else { "cancel" })?;
        if to == NcrStatus::Closed {
            ncr.ensure_closable()?;
        }

        let closed_at = (to == NcrStatus::Closed).then_some(now);
        let updated = sqlx::query(
            "UPDATE non_conformances
             SET status = $1, closed_at = COALESCE($2, closed_at), updated_at = $3
             WHERE id = $4 AND status = $5",
        )
        .bind(to.to_string())
        .bind(closed_at)
        .bind(now)
        .bind(id)
        .bind(ncr.status.to_string())
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if updated.rows_affected() != 1 {
            return Err(CommerceError::ValidationError(format!(
                "Cannot move NCR {} ({}) to {to}: status changed concurrently",
                ncr.ncr_number, ncr.id
            )));
        }

        let result = Self::load_ncr_on(tx, id).await?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: if to == NcrStatus::Closed { "ncr.closed" } else { "ncr.cancelled" },
                aggregate_type: "ncr",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "ncr_id": id_str,
                    "ncr_number": result.ncr_number,
                    "sku": result.sku,
                    "previous_status": ncr.status.to_string(),
                    "status": result.status.to_string(),
                    "disposition": result.disposition.map(|d| d.to_string()),
                }),
            },
        )
        .await?;
        Ok(result)
    }
    pub(super) async fn create_hold_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateQualityHold,
    ) -> Result<QualityHold> {
        super::stock_guard::lock_hold_scope(tx.as_mut(), &input.sku).await?;
        let id = Uuid::new_v4();
        let now = Utc::now();

        sqlx::query(
            "INSERT INTO quality_holds (id, sku, lot_number, serial_number, location_id, quantity_held, reason,
                hold_type, ncr_id, inspection_id, placed_by, placed_at, expires_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        )
        .bind(id)
        .bind(&input.sku)
        .bind(&input.lot_number)
        .bind(&input.serial_number)
        .bind(input.location_id)
        .bind(input.quantity)
        .bind(&input.reason)
        .bind(input.hold_type.to_string())
        .bind(input.ncr_id)
        .bind(input.inspection_id)
        .bind(&input.placed_by)
        .bind(now)
        .bind(input.expires_at)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "quality_hold.created",
                aggregate_type: "quality_hold",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "hold_id": id_str,
                    "sku": input.sku,
                    "lot_number": input.lot_number,
                    "location_id": input.location_id,
                    "quantity_held": input.quantity.to_string(),
                    "hold_type": input.hold_type.to_string(),
                    "ncr_id": input.ncr_id.map(|i| i.to_string()),
                    "inspection_id": input.inspection_id.map(|i| i.to_string()),
                }),
            },
        )
        .await?;
        Self::read_hold_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }
    pub(super) async fn release_hold_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        input: ReleaseQualityHold,
    ) -> Result<QualityHold> {
        let now = Utc::now();
        // Only an unreleased hold can be released: the first release's
        // audit trail (who / when / notes) must never be overwritten.
        let updated = sqlx::query(
            "UPDATE quality_holds SET released_by = $1, release_notes = $2, released_at = $3
             WHERE id = $4 AND released_at IS NULL",
        )
        .bind(&input.released_by)
        .bind(&input.release_notes)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();

        let row = sqlx::query_as::<_, HoldRow>(
            "SELECT id, sku, lot_number, serial_number, location_id, quantity_held, reason, hold_type,
                    ncr_id, inspection_id, placed_by, released_by, release_notes, placed_at, released_at, expires_at
             FROM quality_holds WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        let hold = Self::row_to_hold(row)?;
        if updated != 1 {
            return Err(CommerceError::ValidationError(format!(
                "Quality hold {id} was already released at {}",
                hold.released_at.map(|d| d.to_rfc3339()).unwrap_or_default()
            )));
        }
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "quality_hold.released",
                aggregate_type: "quality_hold",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "hold_id": id_str,
                    "sku": hold.sku,
                    "lot_number": hold.lot_number,
                    "location_id": hold.location_id,
                    "quantity_held": hold.quantity_held.to_string(),
                    "hold_type": hold.hold_type.to_string(),
                }),
            },
        )
        .await?;
        Ok(hold)
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn generate_inspection_number() -> String {
        // Millisecond timestamp + UUID suffix so concurrent inspection creation
        // cannot collide on the UNIQUE constraint (mirrors the SQLite backend).
        let suffix = &Uuid::new_v4().simple().to_string()[..8];
        format!("INS-{}-{suffix}", Utc::now().format("%Y%m%d%H%M%S%3f"))
    }

    fn generate_ncr_number() -> String {
        let suffix = &Uuid::new_v4().simple().to_string()[..8];
        format!("NCR-{}-{suffix}", Utc::now().format("%Y%m%d%H%M%S%3f"))
    }

    fn row_to_inspection(row: InspectionRow, items: Vec<InspectionItem>) -> Result<Inspection> {
        let InspectionRow {
            id,
            inspection_number,
            inspection_type,
            reference_type,
            reference_id,
            status,
            inspector_id,
            scheduled_at,
            started_at,
            completed_at,
            notes,
            created_at,
            updated_at,
        } = row;

        let inspection_type: InspectionType = inspection_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid inspection.inspection_type '{}': {}",
                inspection_type, e
            ))
        })?;
        let status: InspectionStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid inspection.status '{}': {}", status, e))
        })?;

        Ok(Inspection {
            id,
            inspection_number,
            inspection_type,
            reference_type,
            reference_id,
            status,
            inspector_id,
            scheduled_at,
            started_at,
            completed_at,
            notes,
            items,
            created_at,
            updated_at,
        })
    }

    fn row_to_inspection_item(row: InspectionItemRow) -> Result<InspectionItem> {
        let InspectionItemRow {
            id,
            inspection_id,
            sku,
            lot_number,
            serial_number,
            quantity_inspected,
            quantity_passed,
            quantity_failed,
            defect_codes,
            measurements,
            result,
            notes,
            created_at,
        } = row;

        let defect_codes: Vec<String> = serde_json::from_value(defect_codes).map_err(|e| {
            CommerceError::DatabaseError(format!("Invalid inspection_item.defect_codes: {}", e))
        })?;
        let measurements = match measurements {
            Some(value) => Some(serde_json::from_value(value).map_err(|e| {
                CommerceError::DatabaseError(format!("Invalid inspection_item.measurements: {}", e))
            })?),
            None => None,
        };
        let result: InspectionResult = result.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid inspection_item.result '{}': {}",
                result, e
            ))
        })?;

        Ok(InspectionItem {
            id,
            inspection_id,
            sku,
            lot_number,
            serial_number,
            quantity_inspected,
            quantity_passed,
            quantity_failed,
            defect_codes,
            measurements,
            result,
            notes,
            created_at,
        })
    }

    fn row_to_ncr(row: NcrRow) -> Result<NonConformance> {
        let NcrRow {
            id,
            ncr_number,
            inspection_id,
            source,
            severity,
            status,
            sku,
            lot_number,
            serial_number,
            quantity_affected,
            description,
            root_cause,
            corrective_action,
            preventive_action,
            disposition,
            disposition_quantity,
            assigned_to,
            created_at,
            updated_at,
            closed_at,
        } = row;

        let source = source.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid non_conformance.source '{}': {}",
                source, e
            ))
        })?;
        let severity = severity.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid non_conformance.severity '{}': {}",
                severity, e
            ))
        })?;
        let status: NcrStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid non_conformance.status '{}': {}",
                status, e
            ))
        })?;
        let disposition = match disposition {
            Some(value) => Some(value.parse().map_err(|e| {
                CommerceError::DatabaseError(format!(
                    "Invalid non_conformance.disposition '{}': {}",
                    value, e
                ))
            })?),
            None => None,
        };

        Ok(NonConformance {
            id,
            ncr_number,
            inspection_id,
            source,
            severity,
            status,
            sku,
            lot_number,
            serial_number,
            quantity_affected,
            description,
            root_cause,
            corrective_action,
            preventive_action,
            disposition,
            disposition_quantity,
            assigned_to,
            created_at,
            updated_at,
            closed_at,
        })
    }

    fn row_to_hold(row: HoldRow) -> Result<QualityHold> {
        let HoldRow {
            id,
            sku,
            lot_number,
            serial_number,
            location_id,
            quantity_held,
            reason,
            hold_type,
            ncr_id,
            inspection_id,
            placed_by,
            released_by,
            release_notes,
            placed_at,
            released_at,
            expires_at,
        } = row;

        let hold_type = hold_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid quality_hold.hold_type '{}': {}",
                hold_type, e
            ))
        })?;

        Ok(QualityHold {
            id,
            sku,
            lot_number,
            serial_number,
            location_id,
            quantity_held,
            reason,
            hold_type,
            ncr_id,
            inspection_id,
            placed_by,
            released_by,
            release_notes,
            placed_at,
            released_at,
            expires_at,
        })
    }

    fn row_to_defect_code(row: DefectRow) -> Result<DefectCode> {
        let DefectRow { id, code, name, description, category, severity, is_active, created_at } =
            row;

        let severity = severity.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid defect_code.severity '{}': {}",
                severity, e
            ))
        })?;

        Ok(DefectCode { id, code, name, description, category, severity, is_active, created_at })
    }

    async fn load_inspection_items_async(
        &self,
        inspection_id: Uuid,
    ) -> Result<Vec<InspectionItem>> {
        let rows = sqlx::query_as::<_, InspectionItemRow>(
            "SELECT id, inspection_id, sku, lot_number, serial_number, quantity_inspected, quantity_passed,
                    quantity_failed, defect_codes, measurements, result, notes, created_at
             FROM inspection_items WHERE inspection_id = $1",
        )
        .bind(inspection_id)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_inspection_item).collect::<Result<Vec<_>>>()
    }

    async fn load_inspection_items_batch_async(
        &self,
        ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, Vec<InspectionItem>>> {
        let mut map: std::collections::HashMap<Uuid, Vec<InspectionItem>> =
            std::collections::HashMap::with_capacity(ids.len());
        if ids.is_empty() {
            return Ok(map);
        }
        let rows = sqlx::query_as::<_, InspectionItemRow>(
            "SELECT id, inspection_id, sku, lot_number, serial_number, quantity_inspected, quantity_passed,
                    quantity_failed, defect_codes, measurements, result, notes, created_at
             FROM inspection_items WHERE inspection_id = ANY($1)",
        )
        .bind(ids.to_vec())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;
        for row in rows {
            let parent = row.inspection_id;
            map.entry(parent).or_default().push(Self::row_to_inspection_item(row)?);
        }
        Ok(map)
    }

    pub async fn get_inspection_items_async(
        &self,
        inspection_id: Uuid,
    ) -> Result<Vec<InspectionItem>> {
        self.load_inspection_items_async(inspection_id).await
    }

    /// Load the inspection header (row-locked) + items on `tx`.
    async fn load_inspection_for_update(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<Option<Inspection>> {
        let row = sqlx::query_as::<_, InspectionRow>(
            "SELECT id, inspection_number, inspection_type, reference_type, reference_id, status, inspector_id,
                    scheduled_at, started_at, completed_at, notes, created_at, updated_at
             FROM inspections WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let Some(row) = row else { return Ok(None) };
        let items = sqlx::query_as::<_, InspectionItemRow>(
            "SELECT id, inspection_id, sku, lot_number, serial_number, quantity_inspected, quantity_passed,
                    quantity_failed, defect_codes, measurements, result, notes, created_at
             FROM inspection_items WHERE inspection_id = $1",
        )
        .bind(id)
        .fetch_all(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .into_iter()
        .map(Self::row_to_inspection_item)
        .collect::<Result<Vec<_>>>()?;
        Ok(Some(Self::row_to_inspection(row, items)?))
    }

    /// Quarantine `lot` on the caller's transaction if it can still be
    /// quarantined. Mirrors `PgLotRepository::quarantine_async` exactly (same
    /// helper): the status flips, unreserved units are held, the lot's serials
    /// are quarantined and the linked inventory balance holds the units — all
    /// in this transaction. Lots that are already quarantined or terminal are
    /// left untouched: a failed inspection must never fail to complete
    /// because the lot has already been dealt with.
    async fn quarantine_lot_on(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        lot: Option<Lot>,
        reason: &str,
        now: chrono::DateTime<Utc>,
    ) -> Result<()> {
        let Some(lot) = lot else { return Ok(()) };
        if !lot.status.can_transition_to(LotStatus::Quarantine) {
            return Ok(());
        }
        PgLotRepository::quarantine_lot_on(tx, &lot, reason, now).await.map(|_| ())
    }

    /// Quarantine every lot a failed/partially-failed inspection implicates:
    /// the header's lot when `reference_type = "lot"`, plus each lot named on
    /// an item whose result is `Fail`. Item lots are resolved by
    /// `(sku, lot_number)` — an item's lot number that exists under a
    /// different SKU is a `Conflict`, never a silent match on the wrong stock.
    async fn quarantine_failed_lots_on(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        inspection: &Inspection,
        overall: InspectionStatus,
        now: chrono::DateTime<Utc>,
    ) -> Result<()> {
        let reason = format!("Inspection {} completed as {overall}", inspection.inspection_number);
        if overall == InspectionStatus::Failed && inspection.reference_type == "lot" {
            let lot = PgLotRepository::load_lot_on(tx, inspection.reference_id).await?;
            Self::quarantine_lot_on(tx, lot, &reason, now).await?;
        }
        if matches!(overall, InspectionStatus::Failed | InspectionStatus::PartialPass) {
            let mut seen = std::collections::HashSet::new();
            for item in &inspection.items {
                if item.result != InspectionResult::Fail {
                    continue;
                }
                if let Some(lot_number) = &item.lot_number {
                    let sku = Some(item.sku.trim()).filter(|s| !s.is_empty());
                    if seen.insert((sku.map(str::to_owned), lot_number.clone())) {
                        let lot =
                            PgLotRepository::load_lot_by_number_on(tx, lot_number, sku).await?;
                        Self::quarantine_lot_on(tx, lot, &reason, now).await?;
                    }
                }
            }
        }
        Ok(())
    }

    // ========================================================================
    // Inspection operations
    // ========================================================================

    pub async fn create_inspection_async(&self, input: CreateInspection) -> Result<Inspection> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_inspection_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub async fn get_inspection_async(&self, id: Uuid) -> Result<Option<Inspection>> {
        let row = sqlx::query_as::<_, InspectionRow>(
            "SELECT id, inspection_number, inspection_type, reference_type, reference_id, status, inspector_id,
                    scheduled_at, started_at, completed_at, notes, created_at, updated_at
             FROM inspections WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        if let Some(row) = row {
            let items = self.load_inspection_items_async(id).await?;
            Ok(Some(Self::row_to_inspection(row, items)?))
        } else {
            Ok(None)
        }
    }

    pub async fn get_inspection_by_number_async(&self, number: &str) -> Result<Option<Inspection>> {
        let row = sqlx::query_as::<_, InspectionRow>(
            "SELECT id, inspection_number, inspection_type, reference_type, reference_id, status, inspector_id,
                    scheduled_at, started_at, completed_at, notes, created_at, updated_at
             FROM inspections WHERE inspection_number = $1",
        )
        .bind(number)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        if let Some(row) = row {
            let items = self.load_inspection_items_async(row.id).await?;
            Ok(Some(Self::row_to_inspection(row, items)?))
        } else {
            Ok(None)
        }
    }

    pub async fn update_inspection_async(
        &self,
        id: Uuid,
        input: UpdateInspection,
    ) -> Result<Inspection> {
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        let res = sqlx::query(
            "UPDATE inspections SET status = COALESCE($1, status), inspector_id = COALESCE($2, inspector_id),
                scheduled_at = COALESCE($3, scheduled_at), notes = COALESCE($4, notes), updated_at = $5
             WHERE id = $6",
        )
        .bind(input.status.map(|s| s.to_string()))
        .bind(input.inspector_id)
        .bind(input.scheduled_at)
        .bind(input.notes)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if res.rows_affected() == 0 {
            return Err(CommerceError::NotFound);
        }

        let updated =
            Self::load_inspection_for_update(&mut tx, id).await?.ok_or(CommerceError::NotFound)?;
        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "inspection.updated",
                aggregate_type: "inspection",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "inspection_id": id_str,
                    "inspection_number": updated.inspection_number,
                    "status": updated.status.to_string(),
                }),
            },
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(updated)
    }

    pub async fn list_inspections_async(
        &self,
        filter: InspectionFilter,
    ) -> Result<Vec<Inspection>> {
        let mut sql = "SELECT id, inspection_number, inspection_type, reference_type, reference_id, status, inspector_id,
                scheduled_at, started_at, completed_at, notes, created_at, updated_at
            FROM inspections WHERE 1=1".to_string();
        let mut param_idx = 1;

        if filter.inspection_type.is_some() {
            sql.push_str(&format!(" AND inspection_type = ${}", param_idx));
            param_idx += 1;
        }
        if filter.status.is_some() {
            sql.push_str(&format!(" AND status = ${}", param_idx));
            param_idx += 1;
        }
        if filter.reference_type.is_some() {
            sql.push_str(&format!(" AND reference_type = ${}", param_idx));
            param_idx += 1;
        }
        if filter.reference_id.is_some() {
            sql.push_str(&format!(" AND reference_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.inspector_id.is_some() {
            sql.push_str(&format!(" AND inspector_id = ${}", param_idx));
            param_idx += 1;
        }
        if filter.from_date.is_some() {
            sql.push_str(&format!(" AND created_at >= ${}", param_idx));
            param_idx += 1;
        }
        if filter.to_date.is_some() {
            sql.push_str(&format!(" AND created_at <= ${}", param_idx));
            param_idx += 1;
        }
        let after_cursor = super::parse_after_cursor(filter.after_cursor.as_ref())?;
        if after_cursor.is_some() {
            // Keyset cursor: (created_at, id) for stable DESC ordering
            sql.push_str(&format!(
                " AND (created_at < ${param_idx} OR (created_at = ${param_idx} AND id < ${}))",
                param_idx + 1
            ));
        }

        sql.push_str(" ORDER BY created_at DESC, id DESC");

        sql.push_str(&format!(" LIMIT {}", super::effective_limit(filter.limit)));
        // Offset pagination applies only in non-cursor mode.
        let offset = if after_cursor.is_none() { filter.offset } else { Some(0) };
        if let Some(offset) = offset {
            sql.push_str(&format!(" OFFSET {}", offset));
        }

        let mut q = sqlx::query_as::<_, InspectionRow>(&sql);

        if let Some(inspection_type) = filter.inspection_type {
            q = q.bind(inspection_type.to_string());
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }
        if let Some(reference_type) = filter.reference_type {
            q = q.bind(reference_type);
        }
        if let Some(reference_id) = filter.reference_id {
            q = q.bind(reference_id);
        }
        if let Some(inspector_id) = filter.inspector_id {
            q = q.bind(inspector_id);
        }
        if let Some(from_date) = filter.from_date {
            q = q.bind(from_date);
        }
        if let Some(to_date) = filter.to_date {
            q = q.bind(to_date);
        }
        if let Some((cursor_created, cursor_id)) = after_cursor {
            q = q.bind(cursor_created).bind(cursor_id);
        }

        let rows = q.fetch_all(&self.pool).await.map_err(map_db_error)?;
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        let mut items_by_id = self.load_inspection_items_batch_async(&ids).await?;
        let mut inspections = Vec::new();
        for row in rows {
            let items = items_by_id.remove(&row.id).unwrap_or_default();
            inspections.push(Self::row_to_inspection(row, items)?);
        }

        Ok(inspections)
    }

    pub async fn delete_inspection_async(&self, id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let res = sqlx::query("DELETE FROM inspections WHERE id = $1")
            .bind(id)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        if res.rows_affected() > 0 {
            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "inspection.deleted",
                    aggregate_type: "inspection",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({ "inspection_id": id_str }),
                },
            )
            .await?;
        }
        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }

    pub async fn start_inspection_async(&self, id: Uuid) -> Result<Inspection> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::start_inspection_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub async fn complete_inspection_async(&self, id: Uuid) -> Result<Inspection> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::complete_inspection_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub async fn record_inspection_result_async(
        &self,
        input: RecordInspectionResult,
    ) -> Result<InspectionItem> {
        if input.quantity_passed < Decimal::ZERO || input.quantity_failed < Decimal::ZERO {
            return Err(CommerceError::ValidationError(
                "Inspection passed/failed quantities must not be negative".to_string(),
            ));
        }

        let mut tx = self.pool.begin().await.map_err(map_db_error)?;

        // The passed + failed counts cannot exceed the quantity inspected.
        // Read, validate and write happen on one transaction with the item
        // row locked, so a concurrent edit cannot slip between them.
        let quantity_inspected: Decimal = sqlx::query_scalar(
            "SELECT quantity_inspected FROM inspection_items WHERE id = $1 FOR UPDATE",
        )
        .bind(input.item_id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .ok_or(CommerceError::NotFound)?;
        if input.quantity_passed + input.quantity_failed > quantity_inspected {
            return Err(CommerceError::ValidationError(format!(
                "Inspection result exceeds inspected quantity: {} passed + {} failed > {} inspected",
                input.quantity_passed, input.quantity_failed, quantity_inspected
            )));
        }

        let defect_codes = serde_json::to_value(&input.defect_codes).unwrap_or_default();
        let measurements = input
            .measurements
            .map(serde_json::to_value)
            .transpose()
            .map_err(|e| CommerceError::DatabaseError(e.to_string()))?;

        sqlx::query(
            "UPDATE inspection_items SET quantity_passed = $1, quantity_failed = $2, result = $3,
                defect_codes = $4, measurements = $5, notes = $6
             WHERE id = $7",
        )
        .bind(input.quantity_passed)
        .bind(input.quantity_failed)
        .bind(input.result.to_string())
        .bind(defect_codes)
        .bind(measurements)
        .bind(input.notes)
        .bind(input.item_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        sqlx::query(
            "UPDATE inspections SET updated_at = $1
             WHERE id = (SELECT inspection_id FROM inspection_items WHERE id = $2)",
        )
        .bind(Utc::now())
        .bind(input.item_id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let row = sqlx::query_as::<_, InspectionItemRow>(
            "SELECT id, inspection_id, sku, lot_number, serial_number, quantity_inspected, quantity_passed,
                    quantity_failed, defect_codes, measurements, result, notes, created_at
             FROM inspection_items WHERE id = $1",
        )
        .bind(input.item_id)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        let item = Self::row_to_inspection_item(row)?;
        let inspection_id_str = item.inspection_id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "inspection.result_recorded",
                aggregate_type: "inspection",
                aggregate_id: &inspection_id_str,
                payload: serde_json::json!({
                    "inspection_id": inspection_id_str,
                    "item_id": item.id.to_string(),
                    "sku": item.sku,
                    "quantity_inspected": item.quantity_inspected.to_string(),
                    "quantity_passed": item.quantity_passed.to_string(),
                    "quantity_failed": item.quantity_failed.to_string(),
                    "result": item.result.to_string(),
                    "defect_codes": item.defect_codes,
                }),
            },
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;

        Ok(item)
    }

    pub async fn count_inspections_async(&self, filter: InspectionFilter) -> Result<u64> {
        let mut sql = "SELECT COUNT(*) FROM inspections WHERE 1=1".to_string();
        let mut param_idx = 1;

        if filter.status.is_some() {
            sql.push_str(&format!(" AND status = ${}", param_idx));
            param_idx += 1;
        }
        if filter.inspector_id.is_some() {
            sql.push_str(&format!(" AND inspector_id = ${}", param_idx));
        }

        let mut q = sqlx::query_scalar::<_, i64>(&sql);
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }
        if let Some(inspector_id) = filter.inspector_id {
            q = q.bind(inspector_id);
        }

        let count = q.fetch_one(&self.pool).await.map_err(map_db_error)?;
        Ok(count as u64)
    }

    // ========================================================================
    // NCR operations
    // ========================================================================

    pub async fn create_ncr_async(&self, input: CreateNonConformance) -> Result<NonConformance> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_ncr_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub async fn get_ncr_async(&self, id: Uuid) -> Result<Option<NonConformance>> {
        let row = sqlx::query_as::<_, NcrRow>(
            "SELECT id, ncr_number, inspection_id, source, severity, status, sku, lot_number, serial_number,
                    quantity_affected, description, root_cause, corrective_action, preventive_action, disposition,
                    disposition_quantity, assigned_to, created_at, updated_at, closed_at
             FROM non_conformances WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_ncr).transpose()
    }

    pub async fn get_ncr_by_number_async(&self, number: &str) -> Result<Option<NonConformance>> {
        let row = sqlx::query_as::<_, NcrRow>(
            "SELECT id, ncr_number, inspection_id, source, severity, status, sku, lot_number, serial_number,
                    quantity_affected, description, root_cause, corrective_action, preventive_action, disposition,
                    disposition_quantity, assigned_to, created_at, updated_at, closed_at
             FROM non_conformances WHERE ncr_number = $1",
        )
        .bind(number)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_ncr).transpose()
    }

    /// Load an NCR `FOR UPDATE` on the caller's transaction, mapping a
    /// missing row to `NotFound`.
    async fn load_ncr_on(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        id: Uuid,
    ) -> Result<NonConformance> {
        let row = sqlx::query_as::<_, NcrRow>(
            "SELECT id, ncr_number, inspection_id, source, severity, status, sku, lot_number, serial_number,
                    quantity_affected, description, root_cause, corrective_action, preventive_action, disposition,
                    disposition_quantity, assigned_to, created_at, updated_at, closed_at
             FROM non_conformances WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        row.map(Self::row_to_ncr).transpose()?.ok_or(CommerceError::NotFound)
    }

    /// Refuse to edit or re-status a finished NCR: a `Closed` record is
    /// evidence and a `Cancelled` one was opened in error, so neither may be
    /// resurrected (a `Cancelled` NCR being "closed" would silently turn a
    /// mistake into a quality record).
    fn ensure_ncr_open(ncr: &NonConformance, operation: &str) -> Result<()> {
        if ncr.status.is_terminal() {
            return Err(CommerceError::ValidationError(format!(
                "Cannot {operation} NCR {} ({}): status is {} (open a new NCR instead)",
                ncr.ncr_number, ncr.id, ncr.status
            )));
        }
        Ok(())
    }

    /// Update an open NCR.
    ///
    /// The row is locked and the write is conditional on the status that was
    /// read, so a concurrent `close_ncr` / `cancel_ncr` cannot be overwritten;
    /// a finished NCR is refused outright.
    pub async fn update_ncr_async(
        &self,
        id: Uuid,
        input: UpdateNonConformance,
    ) -> Result<NonConformance> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::update_ncr_tx(&mut tx, id, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    /// Shared body of [`close_ncr_async`](Self::close_ncr_async) and
    /// [`cancel_ncr_async`](Self::cancel_ncr_async): move an open NCR to a
    /// terminal status in one transaction, conditional on the status that was
    /// read.
    ///
    /// Re-applying the same terminal status is a no-op; moving between the two
    /// terminal statuses is refused.
    async fn finish_ncr_async(&self, id: Uuid, to: NcrStatus) -> Result<NonConformance> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::finish_ncr_tx(&mut tx, id, to).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub async fn list_ncrs_async(
        &self,
        filter: NonConformanceFilter,
    ) -> Result<Vec<NonConformance>> {
        let mut sql = "SELECT id, ncr_number, inspection_id, source, severity, status, sku, lot_number, serial_number,
                quantity_affected, description, root_cause, corrective_action, preventive_action, disposition,
                disposition_quantity, assigned_to, created_at, updated_at, closed_at
            FROM non_conformances WHERE 1=1".to_string();
        let mut param_idx = 1;

        if filter.source.is_some() {
            sql.push_str(&format!(" AND source = ${}", param_idx));
            param_idx += 1;
        }
        if filter.severity.is_some() {
            sql.push_str(&format!(" AND severity = ${}", param_idx));
            param_idx += 1;
        }
        if filter.status.is_some() {
            sql.push_str(&format!(" AND status = ${}", param_idx));
            param_idx += 1;
        }
        if filter.sku.is_some() {
            sql.push_str(&format!(" AND sku = ${}", param_idx));
            param_idx += 1;
        }
        if filter.lot_number.is_some() {
            sql.push_str(&format!(" AND lot_number = ${}", param_idx));
            param_idx += 1;
        }
        if filter.assigned_to.is_some() {
            sql.push_str(&format!(" AND assigned_to = ${}", param_idx));
            param_idx += 1;
        }
        if filter.from_date.is_some() {
            sql.push_str(&format!(" AND created_at >= ${}", param_idx));
            param_idx += 1;
        }
        if filter.to_date.is_some() {
            sql.push_str(&format!(" AND created_at <= ${}", param_idx));
            param_idx += 1;
        }
        let after_cursor = super::parse_after_cursor(filter.after_cursor.as_ref())?;
        if after_cursor.is_some() {
            // Keyset cursor: (created_at, id) for stable DESC ordering
            sql.push_str(&format!(
                " AND (created_at < ${param_idx} OR (created_at = ${param_idx} AND id < ${}))",
                param_idx + 1
            ));
        }

        sql.push_str(" ORDER BY created_at DESC, id DESC");

        sql.push_str(&format!(" LIMIT {}", super::effective_limit(filter.limit)));
        // Offset pagination applies only in non-cursor mode.
        let offset = if after_cursor.is_none() { filter.offset } else { Some(0) };
        if let Some(offset) = offset {
            sql.push_str(&format!(" OFFSET {}", offset));
        }

        let mut q = sqlx::query_as::<_, NcrRow>(&sql);

        if let Some(source) = filter.source {
            q = q.bind(source.to_string());
        }
        if let Some(severity) = filter.severity {
            q = q.bind(severity.to_string());
        }
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }
        if let Some(sku) = filter.sku {
            q = q.bind(sku);
        }
        if let Some(lot_number) = filter.lot_number {
            q = q.bind(lot_number);
        }
        if let Some(assigned_to) = filter.assigned_to {
            q = q.bind(assigned_to);
        }
        if let Some(from_date) = filter.from_date {
            q = q.bind(from_date);
        }
        if let Some(to_date) = filter.to_date {
            q = q.bind(to_date);
        }
        if let Some((cursor_created, cursor_id)) = after_cursor {
            q = q.bind(cursor_created).bind(cursor_id);
        }

        let rows = q.fetch_all(&self.pool).await.map_err(map_db_error)?;
        rows.into_iter().map(Self::row_to_ncr).collect::<Result<Vec<_>>>()
    }

    /// Close an NCR. Idempotent for an already-closed one; a `Cancelled` NCR
    /// is refused (cancelling means it was opened in error, so it must not
    /// become a closed quality record).
    pub async fn close_ncr_async(&self, id: Uuid) -> Result<NonConformance> {
        self.finish_ncr_async(id, NcrStatus::Closed).await
    }

    /// Cancel an NCR opened in error. Idempotent for an already-cancelled one;
    /// a `Closed` NCR is refused — the record stands.
    pub async fn cancel_ncr_async(&self, id: Uuid) -> Result<NonConformance> {
        self.finish_ncr_async(id, NcrStatus::Cancelled).await
    }

    pub async fn count_ncrs_async(&self, filter: NonConformanceFilter) -> Result<u64> {
        let mut sql = "SELECT COUNT(*) FROM non_conformances WHERE 1=1".to_string();
        let mut param_idx = 1;

        if filter.status.is_some() {
            sql.push_str(&format!(" AND status = ${}", param_idx));
            param_idx += 1;
        }
        if filter.severity.is_some() {
            sql.push_str(&format!(" AND severity = ${}", param_idx));
        }

        let mut q = sqlx::query_scalar::<_, i64>(&sql);
        if let Some(status) = filter.status {
            q = q.bind(status.to_string());
        }
        if let Some(severity) = filter.severity {
            q = q.bind(severity.to_string());
        }

        let count = q.fetch_one(&self.pool).await.map_err(map_db_error)?;
        Ok(count as u64)
    }

    // ========================================================================
    // Quality hold operations
    // ========================================================================

    pub async fn create_hold_async(&self, input: CreateQualityHold) -> Result<QualityHold> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::create_hold_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub async fn get_hold_async(&self, id: Uuid) -> Result<Option<QualityHold>> {
        let mut conn = self.pool.acquire().await.map_err(map_db_error)?;
        Self::read_hold_on(&mut conn, id).await
    }

    pub async fn list_holds_async(&self, filter: QualityHoldFilter) -> Result<Vec<QualityHold>> {
        let mut sql = "SELECT id, sku, lot_number, serial_number, location_id, quantity_held, reason, hold_type,
                ncr_id, inspection_id, placed_by, released_by, release_notes, placed_at, released_at, expires_at
            FROM quality_holds WHERE 1=1".to_string();
        let mut param_idx = 1;

        if filter.sku.is_some() {
            sql.push_str(&format!(" AND sku = ${}", param_idx));
            param_idx += 1;
        }
        if filter.lot_number.is_some() {
            sql.push_str(&format!(" AND lot_number = ${}", param_idx));
            param_idx += 1;
        }
        if filter.hold_type.is_some() {
            sql.push_str(&format!(" AND hold_type = ${}", param_idx));
        }
        if filter.active_only.unwrap_or(false) {
            sql.push_str(" AND released_at IS NULL");
        }

        sql.push_str(" ORDER BY placed_at DESC");

        sql.push_str(&format!(" LIMIT {}", super::effective_limit(filter.limit)));
        if let Some(offset) = filter.offset {
            sql.push_str(&format!(" OFFSET {}", offset));
        }

        let mut q = sqlx::query_as::<_, HoldRow>(&sql);

        if let Some(sku) = filter.sku {
            q = q.bind(sku);
        }
        if let Some(lot_number) = filter.lot_number {
            q = q.bind(lot_number);
        }
        if let Some(hold_type) = filter.hold_type {
            q = q.bind(hold_type.to_string());
        }

        let rows = q.fetch_all(&self.pool).await.map_err(map_db_error)?;
        rows.into_iter().map(Self::row_to_hold).collect::<Result<Vec<_>>>()
    }

    pub async fn release_hold_async(
        &self,
        id: Uuid,
        input: ReleaseQualityHold,
    ) -> Result<QualityHold> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::release_hold_tx(&mut tx, id, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub async fn get_active_holds_for_sku_async(&self, sku: &str) -> Result<Vec<QualityHold>> {
        let rows = sqlx::query_as::<_, HoldRow>(
            "SELECT id, sku, lot_number, serial_number, location_id, quantity_held, reason, hold_type,
                    ncr_id, inspection_id, placed_by, released_by, release_notes, placed_at, released_at, expires_at
             FROM quality_holds WHERE sku = $1 AND released_at IS NULL",
        )
        .bind(sku)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_hold).collect::<Result<Vec<_>>>()
    }

    pub async fn get_active_holds_for_lot_async(
        &self,
        lot_number: &str,
    ) -> Result<Vec<QualityHold>> {
        let rows = sqlx::query_as::<_, HoldRow>(
            "SELECT id, sku, lot_number, serial_number, location_id, quantity_held, reason, hold_type,
                    ncr_id, inspection_id, placed_by, released_by, release_notes, placed_at, released_at, expires_at
             FROM quality_holds WHERE lot_number = $1 AND released_at IS NULL",
        )
        .bind(lot_number)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_hold).collect::<Result<Vec<_>>>()
    }

    pub async fn count_active_holds_async(&self) -> Result<u64> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM quality_holds WHERE released_at IS NULL",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;
        Ok(count as u64)
    }

    // ========================================================================
    // Defect code operations
    // ========================================================================

    pub async fn create_defect_code_async(&self, input: CreateDefectCode) -> Result<DefectCode> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let id = Uuid::new_v4();
        let now = Utc::now();

        sqlx::query(
            "INSERT INTO defect_codes (id, code, name, description, category, severity, is_active, created_at)
             VALUES ($1,$2,$3,$4,$5,$6,true,$7)",
        )
        .bind(id)
        .bind(&input.code)
        .bind(&input.name)
        .bind(&input.description)
        .bind(&input.category)
        .bind(input.severity.to_string())
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "defect_code.created",
                aggregate_type: "defect_code",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "defect_code_id": id_str,
                    "code": input.code,
                    "category": input.category,
                    "severity": input.severity.to_string(),
                }),
            },
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;

        self.get_defect_code_async(&input.code).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn get_defect_code_async(&self, code: &str) -> Result<Option<DefectCode>> {
        let row = sqlx::query_as::<_, DefectRow>(
            "SELECT id, code, name, description, category, severity, is_active, created_at
             FROM defect_codes WHERE code = $1",
        )
        .bind(code)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_defect_code).transpose()
    }

    pub async fn list_defect_codes_async(&self, category: Option<&str>) -> Result<Vec<DefectCode>> {
        let mut sql =
            "SELECT id, code, name, description, category, severity, is_active, created_at
            FROM defect_codes WHERE is_active = true"
                .to_string();
        let param_idx = 1;

        if category.is_some() {
            sql.push_str(&format!(" AND category = ${}", param_idx));
        }

        sql.push_str(" ORDER BY code");

        let mut q = sqlx::query_as::<_, DefectRow>(&sql);
        if let Some(category) = category {
            q = q.bind(category);
        }

        let rows = q.fetch_all(&self.pool).await.map_err(map_db_error)?;
        rows.into_iter().map(Self::row_to_defect_code).collect::<Result<Vec<_>>>()
    }

    pub async fn deactivate_defect_code_async(&self, id: Uuid) -> Result<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let res = sqlx::query(
            "UPDATE defect_codes SET is_active = false WHERE id = $1 AND is_active = true",
        )
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;
        if res.rows_affected() > 0 {
            let id_str = id.to_string();
            super::kernel_outbox::record_outbox_fact(
                tx.as_mut(),
                crate::kernel_outbox::RecordedFact {
                    event_type: "defect_code.deactivated",
                    aggregate_type: "defect_code",
                    aggregate_id: &id_str,
                    payload: serde_json::json!({ "defect_code_id": id_str }),
                },
            )
            .await?;
        }
        tx.commit().await.map_err(map_db_error)?;
        Ok(())
    }
}

impl QualityRepository for PgQualityRepository {
    fn create_inspection(&self, input: CreateInspection) -> Result<Inspection> {
        super::block_on(self.create_inspection_async(input))
    }

    fn get_inspection(&self, id: Uuid) -> Result<Option<Inspection>> {
        super::block_on(self.get_inspection_async(id))
    }

    fn get_inspection_by_number(&self, number: &str) -> Result<Option<Inspection>> {
        super::block_on(self.get_inspection_by_number_async(number))
    }

    fn update_inspection(&self, id: Uuid, input: UpdateInspection) -> Result<Inspection> {
        super::block_on(self.update_inspection_async(id, input))
    }

    fn list_inspections(&self, filter: InspectionFilter) -> Result<Vec<Inspection>> {
        super::block_on(self.list_inspections_async(filter))
    }

    fn delete_inspection(&self, id: Uuid) -> Result<()> {
        super::block_on(self.delete_inspection_async(id))
    }

    fn start_inspection(&self, id: Uuid) -> Result<Inspection> {
        super::block_on(self.start_inspection_async(id))
    }

    fn complete_inspection(&self, id: Uuid) -> Result<Inspection> {
        super::block_on(self.complete_inspection_async(id))
    }

    fn record_inspection_result(&self, input: RecordInspectionResult) -> Result<InspectionItem> {
        super::block_on(self.record_inspection_result_async(input))
    }

    fn get_inspection_items(&self, inspection_id: Uuid) -> Result<Vec<InspectionItem>> {
        super::block_on(self.load_inspection_items_async(inspection_id))
    }

    fn count_inspections(&self, filter: InspectionFilter) -> Result<u64> {
        super::block_on(self.count_inspections_async(filter))
    }

    fn create_ncr(&self, input: CreateNonConformance) -> Result<NonConformance> {
        super::block_on(self.create_ncr_async(input))
    }

    fn get_ncr(&self, id: Uuid) -> Result<Option<NonConformance>> {
        super::block_on(self.get_ncr_async(id))
    }

    fn get_ncr_by_number(&self, number: &str) -> Result<Option<NonConformance>> {
        super::block_on(self.get_ncr_by_number_async(number))
    }

    fn update_ncr(&self, id: Uuid, input: UpdateNonConformance) -> Result<NonConformance> {
        super::block_on(self.update_ncr_async(id, input))
    }

    fn list_ncrs(&self, filter: NonConformanceFilter) -> Result<Vec<NonConformance>> {
        super::block_on(self.list_ncrs_async(filter))
    }

    fn close_ncr(&self, id: Uuid) -> Result<NonConformance> {
        super::block_on(self.close_ncr_async(id))
    }

    fn cancel_ncr(&self, id: Uuid) -> Result<NonConformance> {
        super::block_on(self.cancel_ncr_async(id))
    }

    fn count_ncrs(&self, filter: NonConformanceFilter) -> Result<u64> {
        super::block_on(self.count_ncrs_async(filter))
    }

    fn create_hold(&self, input: CreateQualityHold) -> Result<QualityHold> {
        super::block_on(self.create_hold_async(input))
    }

    fn get_hold(&self, id: Uuid) -> Result<Option<QualityHold>> {
        super::block_on(self.get_hold_async(id))
    }

    fn list_holds(&self, filter: QualityHoldFilter) -> Result<Vec<QualityHold>> {
        super::block_on(self.list_holds_async(filter))
    }

    fn release_hold(&self, id: Uuid, input: ReleaseQualityHold) -> Result<QualityHold> {
        super::block_on(self.release_hold_async(id, input))
    }

    fn get_active_holds_for_sku(&self, sku: &str) -> Result<Vec<QualityHold>> {
        super::block_on(self.get_active_holds_for_sku_async(sku))
    }

    fn get_active_holds_for_lot(&self, lot_number: &str) -> Result<Vec<QualityHold>> {
        super::block_on(self.get_active_holds_for_lot_async(lot_number))
    }

    fn count_active_holds(&self) -> Result<u64> {
        super::block_on(self.count_active_holds_async())
    }

    fn create_defect_code(&self, input: CreateDefectCode) -> Result<DefectCode> {
        super::block_on(self.create_defect_code_async(input))
    }

    fn get_defect_code(&self, code: &str) -> Result<Option<DefectCode>> {
        super::block_on(self.get_defect_code_async(code))
    }

    fn list_defect_codes(&self, category: Option<&str>) -> Result<Vec<DefectCode>> {
        super::block_on(self.list_defect_codes_async(category))
    }

    fn deactivate_defect_code(&self, id: Uuid) -> Result<()> {
        super::block_on(self.deactivate_defect_code_async(id))
    }
}
