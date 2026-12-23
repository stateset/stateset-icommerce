//! PostgreSQL implementation of cost accounting repository

use super::resolve_currency_with_executor;
use super::{block_on, map_db_error};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use rust_decimal::Decimal;
use sqlx::postgres::PgPool;
use sqlx::{FromRow, Postgres, QueryBuilder};
use stateset_core::{
    CommerceError, CostAccountingRepository, CostAdjustment, CostAdjustmentFilter,
    CostAdjustmentStatus, CostAdjustmentType, CostLayer, CostLayerFilter, CostLayerSource,
    CostMethod, CostRollup, CostTransaction, CostTransactionFilter, CostTransactionType,
    CostVariance, CostVarianceFilter, CreateCostAdjustment, CreateCostLayer, CurrencyCode,
    InventoryValuation, IssueCostLayers, ItemCost, ItemCostFilter, RecordCostVariance, Result,
    SetItemCost, SkuCostSummary, VarianceType, generate_cost_adjustment_number,
};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct PgCostAccountingRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct ItemCostRow {
    id: Uuid,
    sku: String,
    cost_method: String,
    standard_cost: Decimal,
    average_cost: Decimal,
    last_cost: Decimal,
    material_cost: Decimal,
    labor_cost: Decimal,
    overhead_cost: Decimal,
    currency: CurrencyCode,
    effective_date: NaiveDate,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct CostLayerRow {
    id: Uuid,
    sku: String,
    layer_date: DateTime<Utc>,
    quantity: Decimal,
    remaining_quantity: Decimal,
    unit_cost: Decimal,
    total_cost: Decimal,
    source_type: String,
    source_id: Option<Uuid>,
    lot_id: Option<Uuid>,
    location_id: Option<i32>,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct CostTransactionRow {
    id: Uuid,
    sku: String,
    transaction_type: String,
    quantity: Decimal,
    unit_cost: Decimal,
    total_cost: Decimal,
    layer_id: Option<Uuid>,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct CostVarianceRow {
    id: Uuid,
    sku: String,
    variance_type: String,
    variance_date: DateTime<Utc>,
    standard_cost: Decimal,
    actual_cost: Decimal,
    variance_amount: Decimal,
    variance_percent: Decimal,
    quantity: Decimal,
    total_variance: Decimal,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    notes: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct CostAdjustmentRow {
    id: Uuid,
    adjustment_number: String,
    sku: String,
    adjustment_type: String,
    previous_cost: Decimal,
    new_cost: Decimal,
    adjustment_amount: Decimal,
    reason: String,
    approved_by: Option<String>,
    approved_at: Option<DateTime<Utc>>,
    status: String,
    created_by: Option<String>,
    created_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct CostRollupRow {
    id: Uuid,
    sku: String,
    bom_id: Option<Uuid>,
    rollup_date: NaiveDate,
    material_cost: Decimal,
    labor_cost: Decimal,
    overhead_cost: Decimal,
    total_cost: Decimal,
    previous_cost: Decimal,
    cost_change: Decimal,
    created_at: DateTime<Utc>,
}

impl PgCostAccountingRepository {
    pub(super) async fn get_item_cost_on<'e>(
        conn: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
        sku: &str,
    ) -> Result<Option<ItemCost>> {
        let row = sqlx::query_as::<_, ItemCostRow>(
            "SELECT id, sku, cost_method, standard_cost, average_cost, last_cost,
                    material_cost, labor_cost, overhead_cost, currency, effective_date,
                    created_at, updated_at
             FROM item_costs WHERE sku = $1",
        )
        .bind(sku)
        .fetch_optional(conn)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_item_cost).transpose()
    }

    pub(super) async fn set_item_cost_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: SetItemCost,
    ) -> Result<ItemCost> {
        let now = Utc::now();
        let sku = input.sku.clone();
        // The existence check and the write share one transaction (the row is
        // locked FOR UPDATE): on separate pool acquisitions two concurrent
        // callers both observed "absent" and raced on the UNIQUE sku INSERT.
        super::stock_cost::guard_master(tx, &input, false).await?;
        Self::set_item_cost_tx(tx, input, now).await?;

        Self::get_item_cost_on(tx.as_mut(), &sku).await?.ok_or(CommerceError::NotFound)
    }

    pub(super) async fn update_average_cost_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        sku: &str,
        quantity: Decimal,
        unit_cost: Decimal,
    ) -> Result<ItemCost> {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(sku)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        Self::validate_sku(sku)?;
        Self::validate_cost("unit_cost", unit_cost)?;
        let now = Utc::now();

        if Self::get_item_cost_on(tx.as_mut(), sku).await?.is_none() {
            Self::set_item_cost_in_tx(
                tx,
                SetItemCost {
                    sku: sku.to_string(),
                    standard_cost: Some(unit_cost),
                    ..Default::default()
                },
            )
            .await?;
        }

        // Lock the item_costs row and compute the new weighted average inside one
        // transaction, so two concurrent receipts for the same SKU serialize
        // instead of both reading the same `average_cost` and one clobbering the
        // other — a lost update that corrupts the weighted-average cost.

        let (current_avg,): (Decimal,) = sqlx::query_as(
            "SELECT COALESCE(average_cost, 0) FROM item_costs WHERE sku = $1 FOR UPDATE",
        )
        .bind(sku)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        // On-hand quantity lives in `inventory_balances` (per location), keyed by
        // `item_id`; `inventory_items` has no `quantity_on_hand` column, so the
        // previous query errored on every call. Sum the balances for the SKU.
        let (current_qty,): (Decimal,) = sqlx::query_as(
            "SELECT COALESCE(SUM(b.quantity_on_hand), 0) FROM inventory_balances b
             JOIN inventory_items i ON b.item_id = i.id WHERE i.sku = $1",
        )
        .bind(sku)
        .fetch_one(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let total_qty = current_qty + quantity;
        let new_avg = if total_qty > Decimal::ZERO {
            ((current_avg * current_qty) + (unit_cost * quantity)) / total_qty
        } else {
            unit_cost
        };

        sqlx::query(
            "UPDATE item_costs SET average_cost = $1, last_cost = $2, updated_at = $3 WHERE sku = $4",
        )
        .bind(new_avg)
        .bind(unit_cost)
        .bind(now)
        .bind(sku)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "item_cost.average_updated",
                aggregate_type: "item_cost",
                aggregate_id: sku,
                payload: serde_json::json!({
                    "sku": sku,
                    "quantity": quantity.to_string(),
                    "unit_cost": unit_cost.to_string(),
                    "previous_average_cost": current_avg.to_string(),
                    "new_average_cost": new_avg.to_string(),
                }),
            },
        )
        .await?;

        Self::get_item_cost_on(tx.as_mut(), sku).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn transaction_cogs_async(
        &self,
        from: chrono::NaiveDate,
        to: chrono::NaiveDate,
    ) -> Result<stateset_core::TransactionCogsReport> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let result = super::cost_reports::transaction_cogs(&mut tx, from, to).await?;
        tx.rollback().await.map_err(map_db_error)?;
        Ok(result)
    }
    pub async fn close_books_check_async(&self) -> Result<stateset_core::CloseBooksReport> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let result = super::cost_reports::close_books_check(&mut tx).await?;
        tx.rollback().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub(super) async fn get_cost_layer_on<'e>(
        conn: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Option<CostLayer>> {
        let row = sqlx::query_as::<_, CostLayerRow>(
            "SELECT id, sku, layer_date, quantity, remaining_quantity, unit_cost, total_cost,
                    source_type, source_id, lot_id, location_id, created_at
             FROM cost_layers WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_cost_layer).transpose()
    }

    pub(super) async fn get_adjustment_on<'e>(
        conn: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
        id: Uuid,
    ) -> Result<Option<CostAdjustment>> {
        let row = sqlx::query_as::<_, CostAdjustmentRow>(
            "SELECT id, adjustment_number, sku, adjustment_type, previous_cost, new_cost,
                    adjustment_amount, reason, approved_by, approved_at, status, created_by, created_at
             FROM cost_adjustments WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(map_db_error)?;

        row.map(Self::row_to_cost_adjustment).transpose()
    }

    async fn adjustment_conflict_on<'e>(
        conn: impl sqlx::Executor<'e, Database = sqlx::Postgres>,
        id: Uuid,
        attempted: &str,
    ) -> CommerceError {
        match sqlx::query_scalar::<_, String>("SELECT status FROM cost_adjustments WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await
        {
            Ok(Some(status)) => CommerceError::Conflict(format!(
                "Cost adjustment {id} cannot be {attempted}: it is already {status}"
            )),
            Ok(None) => CommerceError::NotFound,
            Err(e) => map_db_error(e),
        }
    }

    pub(super) async fn create_cost_layer_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateCostLayer,
    ) -> Result<CostLayer> {
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let now = Utc::now();
        let total_cost = input.quantity * input.unit_cost;
        let source_type_str = input.source_type.to_string();

        sqlx::query(
            "INSERT INTO cost_layers (id, sku, layer_date, quantity, remaining_quantity,
                unit_cost, total_cost, source_type, source_id, lot_id, location_id, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(&input.sku)
        .bind(now)
        .bind(input.quantity)
        .bind(input.quantity)
        .bind(input.unit_cost)
        .bind(total_cost)
        .bind(&source_type_str)
        .bind(input.source_id)
        .bind(input.lot_id)
        .bind(input.location_id)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_layer.created",
                aggregate_type: "cost_layer",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "layer_id": &id_str,
                    "sku": &input.sku,
                    "quantity": input.quantity.to_string(),
                    "unit_cost": input.unit_cost.to_string(),
                    "total_cost": total_cost.to_string(),
                    "source_type": &source_type_str,
                    "source_id": input.source_id.map(|id| id.to_string()),
                    "lot_id": input.lot_id.map(|id| id.to_string()),
                    "location_id": input.location_id,
                }),
            },
        )
        .await?;

        Self::get_cost_layer_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub(super) async fn record_variance_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: RecordCostVariance,
    ) -> Result<CostVariance> {
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let now = Utc::now();
        let variance_type_str = input.variance_type.to_string();

        let variance_amount = input.actual_cost - input.standard_cost;
        let variance_percent = if input.standard_cost != Decimal::ZERO {
            (variance_amount / input.standard_cost) * Decimal::from(100)
        } else {
            Decimal::ZERO
        };
        let total_variance = variance_amount * input.quantity;

        sqlx::query(
            "INSERT INTO cost_variances (id, sku, variance_type, variance_date, standard_cost,
                actual_cost, variance_amount, variance_percent, quantity, total_variance,
                reference_type, reference_id, notes, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(id)
        .bind(&input.sku)
        .bind(&variance_type_str)
        .bind(now)
        .bind(input.standard_cost)
        .bind(input.actual_cost)
        .bind(variance_amount)
        .bind(variance_percent)
        .bind(input.quantity)
        .bind(total_variance)
        .bind(input.reference_type.clone())
        .bind(input.reference_id)
        .bind(input.notes.clone())
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_variance.recorded",
                aggregate_type: "cost_variance",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "variance_id": &id_str,
                    "sku": &input.sku,
                    "variance_type": &variance_type_str,
                    "standard_cost": input.standard_cost.to_string(),
                    "actual_cost": input.actual_cost.to_string(),
                    "variance_amount": variance_amount.to_string(),
                    "variance_percent": variance_percent.to_string(),
                    "quantity": input.quantity.to_string(),
                    "total_variance": total_variance.to_string(),
                    "reference_type": &input.reference_type,
                    "reference_id": input.reference_id.map(|id| id.to_string()),
                }),
            },
        )
        .await?;

        Ok(CostVariance {
            id,
            sku: input.sku,
            variance_type: input.variance_type,
            variance_date: now,
            standard_cost: input.standard_cost,
            actual_cost: input.actual_cost,
            variance_amount,
            variance_percent,
            quantity: input.quantity,
            total_variance,
            reference_type: input.reference_type,
            reference_id: input.reference_id,
            notes: input.notes,
            created_at: now,
        })
    }

    pub(super) async fn create_adjustment_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: CreateCostAdjustment,
    ) -> Result<CostAdjustment> {
        Self::validate_sku(&input.sku)?;
        Self::validate_cost("new cost", input.new_cost)?;
        let id = Uuid::new_v4();
        let id_str = id.to_string();
        let now = Utc::now();
        let adjustment_number = generate_cost_adjustment_number();
        let adjustment_type_str = input.adjustment_type.to_string();

        let current_cost: Decimal =
            sqlx::query_scalar("SELECT standard_cost FROM item_costs WHERE sku = $1")
                .bind(&input.sku)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .unwrap_or_default();

        let adjustment_amount = input.new_cost - current_cost;

        sqlx::query(
            "INSERT INTO cost_adjustments (id, adjustment_number, sku, adjustment_type,
                previous_cost, new_cost, adjustment_amount, reason, status, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(&adjustment_number)
        .bind(&input.sku)
        .bind(&adjustment_type_str)
        .bind(current_cost)
        .bind(input.new_cost)
        .bind(adjustment_amount)
        .bind(&input.reason)
        .bind(CostAdjustmentStatus::Pending.to_string())
        .bind(input.created_by)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_adjustment.created",
                aggregate_type: "cost_adjustment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "adjustment_id": &id_str,
                    "adjustment_number": &adjustment_number,
                    "sku": &input.sku,
                    "adjustment_type": &adjustment_type_str,
                    "previous_cost": current_cost.to_string(),
                    "new_cost": input.new_cost.to_string(),
                    "adjustment_amount": adjustment_amount.to_string(),
                    "status": "pending",
                }),
            },
        )
        .await?;

        Self::get_adjustment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub(super) async fn approve_adjustment_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        approved_by: &str,
    ) -> Result<CostAdjustment> {
        let id_str = id.to_string();
        let now = Utc::now();

        let rows = sqlx::query(
            "UPDATE cost_adjustments SET status = $1, approved_by = $2, approved_at = $3
             WHERE id = $4 AND status = 'pending'",
        )
        .bind(CostAdjustmentStatus::Approved.to_string())
        .bind(approved_by)
        .bind(now)
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if rows == 0 {
            return Err(Self::adjustment_conflict_on(tx.as_mut(), id, "approved").await);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_adjustment.approved",
                aggregate_type: "cost_adjustment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "adjustment_id": &id_str,
                    "status": "approved",
                }),
            },
        )
        .await?;

        Self::get_adjustment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub(super) async fn apply_adjustment_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<CostAdjustment> {
        let id_str = id.to_string();
        let now = Utc::now();

        let claimed = sqlx::query(
            "UPDATE cost_adjustments SET status = $1 WHERE id = $2 AND status = 'approved'",
        )
        .bind(CostAdjustmentStatus::Applied.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if claimed == 0 {
            return Err(Self::adjustment_conflict_on(tx.as_mut(), id, "applied").await);
        }

        let (sku, new_cost): (String, Decimal) =
            sqlx::query_as("SELECT sku, new_cost FROM cost_adjustments WHERE id = $1")
                .bind(id)
                .fetch_one(tx.as_mut())
                .await
                .map_err(map_db_error)?;

        super::stock_cost::guard_master(
            tx,
            &SetItemCost { sku: sku.clone(), standard_cost: Some(new_cost), ..Default::default() },
            true,
        )
        .await?;
        super::stock_cost::revalue(tx, id, &sku, new_cost, now).await?;
        Self::set_item_cost_tx(
            tx,
            SetItemCost { sku: sku.clone(), standard_cost: Some(new_cost), ..Default::default() },
            now,
        )
        .await?;
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_adjustment.applied",
                aggregate_type: "cost_adjustment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "adjustment_id": &id_str,
                    "sku": &sku,
                    "new_cost": new_cost.to_string(),
                    "status": "applied",
                }),
            },
        )
        .await?;

        Self::get_adjustment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub(super) async fn reject_adjustment_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
    ) -> Result<CostAdjustment> {
        let id_str = id.to_string();
        let rows = sqlx::query(
            "UPDATE cost_adjustments SET status = $1
             WHERE id = $2 AND status IN ('pending', 'approved')",
        )
        .bind(CostAdjustmentStatus::Rejected.to_string())
        .bind(id)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?
        .rows_affected();
        if rows == 0 {
            return Err(Self::adjustment_conflict_on(tx.as_mut(), id, "rejected").await);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_adjustment.rejected",
                aggregate_type: "cost_adjustment",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "adjustment_id": &id_str,
                    "status": "rejected",
                }),
            },
        )
        .await?;

        Self::get_adjustment_on(tx.as_mut(), id).await?.ok_or(CommerceError::NotFound)
    }

    pub(super) async fn calculate_rollup_in_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        sku: &str,
        bom_id: Option<Uuid>,
    ) -> Result<CostRollup> {
        Self::validate_sku(sku)?;
        let id = Uuid::new_v4();
        let now = Utc::now();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
            .bind(format!("stock_cost:{sku}"))
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let root_cost: Option<(Decimal, Decimal, Decimal, Decimal)> = sqlx::query_as(
            "SELECT standard_cost, material_cost, labor_cost, overhead_cost FROM item_costs WHERE sku = $1 FOR UPDATE"
        ).bind(sku).fetch_optional(tx.as_mut()).await.map_err(map_db_error)?;
        let previous_cost = root_cost.map(|c| c.0).unwrap_or_default();
        let mut material_cost = Decimal::ZERO;
        let mut labor_cost = Decimal::ZERO;
        let mut overhead_cost = Decimal::ZERO;
        let mut pending = Vec::new();
        if let Some(bom) = bom_id {
            pending.push((bom, sku.to_owned(), Decimal::ONE, Vec::<Uuid>::new()));
        } else {
            let cost = root_cost.ok_or_else(|| {
                CommerceError::ValidationError(format!("Missing item cost for {sku}"))
            })?;
            material_cost = cost.1;
            labor_cost = cost.2;
            overhead_cost = cost.3;
        }
        while let Some((current, assembly_sku, factor, mut ancestors)) = pending.pop() {
            if ancestors.contains(&current) || ancestors.len() >= 64 {
                return Err(CommerceError::ValidationError(
                    "Cyclic BOM or BOM depth exceeds 64".into(),
                ));
            }
            ancestors.push(current);
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM manufacturing_boms WHERE id = $1)")
                    .bind(current)
                    .fetch_one(tx.as_mut())
                    .await
                    .map_err(map_db_error)?;
            if !exists {
                return Err(CommerceError::NotFound);
            }
            let local_cost: Option<(Decimal, Decimal, Decimal, Decimal)> = sqlx::query_as(
                "SELECT standard_cost, material_cost, labor_cost, overhead_cost FROM item_costs WHERE sku = $1"
            ).bind(&assembly_sku).fetch_optional(tx.as_mut()).await.map_err(map_db_error)?;

            if let Some((_, _, labor, overhead)) = local_cost {
                if Some(current) == bom_id {
                    crate::bom_cost::add_cost(&mut labor_cost, factor, labor)?;
                    crate::bom_cost::add_cost(&mut overhead_cost, factor, overhead)?;
                } else {
                    crate::bom_cost::add_cost(&mut material_cost, factor, labor)?;
                    crate::bom_cost::add_cost(&mut material_cost, factor, overhead)?;
                }
            }
            type ComponentCostRow = (Uuid, Decimal, Option<String>, Option<Uuid>, Option<Decimal>);
            let components: Vec<ComponentCostRow> = sqlx::query_as(
                "SELECT bc.id, bc.quantity, bc.component_sku, b.id,
       CASE ic.cost_method WHEN 'standard' THEN ic.standard_cost
            WHEN 'specific' THEN ic.last_cost ELSE ic.average_cost END
FROM manufacturing_bom_components bc
LEFT JOIN manufacturing_boms b ON b.product_id = COALESCE(bc.component_product_id,
    (SELECT product_id FROM product_variants WHERE sku = bc.component_sku)) AND b.status = 'active'
LEFT JOIN item_costs ic ON ic.sku = bc.component_sku
WHERE bc.bom_id = $1",
            )
            .bind(current)
            .fetch_all(tx.as_mut())
            .await
            .map_err(map_db_error)?;

            if components.is_empty() {
                return Err(CommerceError::ValidationError(format!(
                    "BOM {current} has no components"
                )));
            }
            let mut seen = std::collections::HashSet::new();
            for (component_id, quantity, component_sku, child, unit_cost) in components {
                if !seen.insert(component_id) {
                    return Err(CommerceError::ValidationError(
                        "Component has multiple active BOM revisions".into(),
                    ));
                }
                if quantity <= Decimal::ZERO {
                    return Err(CommerceError::ValidationError(
                        "BOM component quantity must be positive".into(),
                    ));
                }
                let quantity =
                    factor.checked_mul(quantity).ok_or_else(crate::bom_cost::overflow)?;
                if let Some(child) = child {
                    pending.push((
                        child,
                        component_sku.unwrap_or_default(),
                        quantity,
                        ancestors.clone(),
                    ));
                } else {
                    let unit_cost = unit_cost.ok_or_else(|| {
                        CommerceError::ValidationError(format!(
                            "Missing component cost for {}",
                            component_sku.as_deref().unwrap_or("component without SKU")
                        ))
                    })?;
                    crate::bom_cost::add_cost(&mut material_cost, quantity, unit_cost)?;
                }
            }
        }
        let total_cost = material_cost
            .checked_add(labor_cost)
            .and_then(|c| c.checked_add(overhead_cost))
            .ok_or_else(crate::bom_cost::overflow)?;
        let cost_change = total_cost - previous_cost;
        sqlx::query(
            "INSERT INTO cost_rollups (id, sku, bom_id, rollup_date, material_cost, labor_cost,
                overhead_cost, total_cost, previous_cost, cost_change, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(sku)
        .bind(bom_id)
        .bind(to_date(now))
        .bind(material_cost)
        .bind(labor_cost)
        .bind(overhead_cost)
        .bind(total_cost)
        .bind(previous_cost)
        .bind(cost_change)
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        super::stock_cost::guard_master(
            tx,
            &SetItemCost { sku: sku.into(), standard_cost: Some(total_cost), ..Default::default() },
            false,
        )
        .await?;
        Self::set_item_cost_tx(
            tx,
            SetItemCost {
                sku: sku.to_owned(),
                standard_cost: Some(total_cost),
                material_cost: Some(material_cost),
                labor_cost: Some(labor_cost),
                overhead_cost: Some(overhead_cost),
                ..Default::default()
            },
            now,
        )
        .await?;
        let rollup_id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_rollup.calculated",
                aggregate_type: "cost_rollup",
                aggregate_id: &rollup_id_str,
                payload: serde_json::json!({
                    "rollup_id": &rollup_id_str,
                    "sku": sku,
                    "bom_id": bom_id.map(|id| id.to_string()),
                    "material_cost": material_cost.to_string(),
                    "labor_cost": labor_cost.to_string(),
                    "overhead_cost": overhead_cost.to_string(),
                    "total_cost": total_cost.to_string(),
                    "previous_cost": previous_cost.to_string(),
                    "cost_change": cost_change.to_string(),
                }),
            },
        )
        .await?;

        Ok(CostRollup {
            id,
            sku: sku.to_string(),
            bom_id,
            rollup_date: now,
            material_cost,
            labor_cost,
            overhead_cost,
            total_cost,
            previous_cost,
            cost_change,
            created_at: now,
        })
    }

    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_item_cost(row: ItemCostRow) -> Result<ItemCost> {
        let ItemCostRow {
            id,
            sku,
            cost_method,
            standard_cost,
            average_cost,
            last_cost,
            material_cost,
            labor_cost,
            overhead_cost,
            currency,
            effective_date,
            created_at,
            updated_at,
        } = row;

        let cost_method: CostMethod = cost_method.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid item_cost.cost_method '{}': {}",
                cost_method, e
            ))
        })?;

        Ok(ItemCost {
            id,
            sku,
            cost_method,
            standard_cost,
            average_cost,
            last_cost,
            material_cost,
            labor_cost,
            overhead_cost,
            currency,
            effective_date: from_date(effective_date),
            created_at,
            updated_at,
        })
    }

    fn row_to_cost_layer(row: CostLayerRow) -> Result<CostLayer> {
        let CostLayerRow {
            id,
            sku,
            layer_date,
            quantity,
            remaining_quantity,
            unit_cost,
            total_cost,
            source_type,
            source_id,
            lot_id,
            location_id,
            created_at,
        } = row;

        let source_type: CostLayerSource = source_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid cost_layer.source_type '{}': {}",
                source_type, e
            ))
        })?;

        Ok(CostLayer {
            id,
            sku,
            layer_date,
            quantity,
            remaining_quantity,
            unit_cost,
            total_cost,
            source_type,
            source_id,
            lot_id,
            location_id,
            created_at,
        })
    }

    fn row_to_cost_transaction(row: CostTransactionRow) -> Result<CostTransaction> {
        let CostTransactionRow {
            id,
            sku,
            transaction_type,
            quantity,
            unit_cost,
            total_cost,
            layer_id,
            reference_type,
            reference_id,
            notes,
            created_at,
        } = row;

        let transaction_type: CostTransactionType = transaction_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid cost_transaction.transaction_type '{}': {}",
                transaction_type, e
            ))
        })?;

        Ok(CostTransaction {
            id,
            sku,
            transaction_type,
            quantity,
            unit_cost,
            total_cost,
            layer_id,
            reference_type,
            reference_id,
            notes,
            created_at,
        })
    }

    fn row_to_cost_variance(row: CostVarianceRow) -> Result<CostVariance> {
        let CostVarianceRow {
            id,
            sku,
            variance_type,
            variance_date,
            standard_cost,
            actual_cost,
            variance_amount,
            variance_percent,
            quantity,
            total_variance,
            reference_type,
            reference_id,
            notes,
            created_at,
        } = row;

        let variance_type: VarianceType = variance_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid cost_variance.variance_type '{}': {}",
                variance_type, e
            ))
        })?;

        Ok(CostVariance {
            id,
            sku,
            variance_type,
            variance_date,
            standard_cost,
            actual_cost,
            variance_amount,
            variance_percent,
            quantity,
            total_variance,
            reference_type,
            reference_id,
            notes,
            created_at,
        })
    }

    fn row_to_cost_adjustment(row: CostAdjustmentRow) -> Result<CostAdjustment> {
        let CostAdjustmentRow {
            id,
            adjustment_number,
            sku,
            adjustment_type,
            previous_cost,
            new_cost,
            adjustment_amount,
            reason,
            approved_by,
            approved_at,
            status,
            created_by,
            created_at,
        } = row;

        let adjustment_type: CostAdjustmentType = adjustment_type.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid cost_adjustment.adjustment_type '{}': {}",
                adjustment_type, e
            ))
        })?;
        let status: CostAdjustmentStatus = status.parse().map_err(|e| {
            CommerceError::DatabaseError(format!(
                "Invalid cost_adjustment.status '{}': {}",
                status, e
            ))
        })?;

        Ok(CostAdjustment {
            id,
            adjustment_number,
            sku,
            adjustment_type,
            previous_cost,
            new_cost,
            adjustment_amount,
            reason,
            approved_by,
            approved_at,
            status,
            created_by,
            created_at,
        })
    }

    fn row_to_cost_rollup(row: CostRollupRow) -> CostRollup {
        CostRollup {
            id: row.id,
            sku: row.sku,
            bom_id: row.bom_id,
            rollup_date: from_date(row.rollup_date),
            material_cost: row.material_cost,
            labor_cost: row.labor_cost,
            overhead_cost: row.overhead_cost,
            total_cost: row.total_cost,
            previous_cost: row.previous_cost,
            cost_change: row.cost_change,
            created_at: row.created_at,
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn record_cost_transaction_tx(
        tx: &mut sqlx::Transaction<'_, Postgres>,
        sku: &str,
        transaction_type: CostTransactionType,
        quantity: Decimal,
        unit_cost: Decimal,
        layer_id: Option<Uuid>,
        reference_type: Option<&str>,
        reference_id: Option<Uuid>,
        notes: Option<&str>,
    ) -> Result<CostTransaction> {
        let id = Uuid::new_v4();
        let now = Utc::now();
        let total_cost = quantity * unit_cost;

        sqlx::query(
            "INSERT INTO cost_transactions (id, sku, transaction_type, quantity, unit_cost,
             total_cost, layer_id, reference_type, reference_id, notes, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(sku)
        .bind(transaction_type.to_string())
        .bind(quantity)
        .bind(unit_cost)
        .bind(total_cost)
        .bind(layer_id)
        .bind(reference_type.map(|s| s.to_string()))
        .bind(reference_id)
        .bind(notes.map(|s| s.to_string()))
        .bind(now)
        .execute(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        let id_str = id.to_string();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_transaction.recorded",
                aggregate_type: "cost_transaction",
                aggregate_id: &id_str,
                payload: serde_json::json!({
                    "transaction_id": &id_str,
                    "sku": sku,
                    "transaction_type": transaction_type.to_string(),
                    "quantity": quantity.to_string(),
                    "unit_cost": unit_cost.to_string(),
                    "total_cost": total_cost.to_string(),
                    "layer_id": layer_id.map(|id| id.to_string()),
                    "reference_type": reference_type,
                    "reference_id": reference_id.map(|id| id.to_string()),
                }),
            },
        )
        .await?;

        Ok(CostTransaction {
            id,
            sku: sku.to_string(),
            transaction_type,
            quantity,
            unit_cost,
            total_cost,
            layer_id,
            reference_type: reference_type.map(|s| s.to_string()),
            reference_id,
            notes: notes.map(|s| s.to_string()),
            created_at: now,
        })
    }

    pub async fn get_item_cost_async(&self, sku: &str) -> Result<Option<ItemCost>> {
        Self::get_item_cost_on(&self.pool, sku).await
    }

    /// Reject a blank SKU (a record keyed on "" is reachable by no real item)
    /// and any negative cost component: a negative standard cost seeds
    /// average/last cost, so inventory valuation would go negative. Zero is a
    /// legitimate cost. Mirrors the SQLite backend.
    fn validate_item_cost_input(input: &SetItemCost) -> Result<()> {
        Self::validate_sku(&input.sku)?;
        for (field, value) in [
            ("standard_cost", input.standard_cost),
            ("material_cost", input.material_cost),
            ("labor_cost", input.labor_cost),
            ("overhead_cost", input.overhead_cost),
        ] {
            if let Some(cost) = value {
                Self::validate_cost(field, cost)?;
            }
        }
        Ok(())
    }

    fn validate_sku(sku: &str) -> Result<()> {
        if sku.trim().is_empty() {
            return Err(CommerceError::ValidationError("Item cost sku cannot be blank".into()));
        }
        Ok(())
    }

    fn validate_cost(field: &str, cost: Decimal) -> Result<()> {
        if cost < Decimal::ZERO {
            return Err(CommerceError::ValidationError(format!(
                "Item cost {field} cannot be negative (got {cost})"
            )));
        }
        Ok(())
    }

    /// Insert-or-update an item cost on the caller's transaction, locking the
    /// row so the existence check and the write cannot interleave.
    ///
    /// Shared by `set_item_cost_async` and `apply_adjustment_async`, which
    /// needs the cost change to commit together with its status claim.
    async fn set_item_cost_tx(
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        input: SetItemCost,
        now: DateTime<Utc>,
    ) -> Result<()> {
        Self::validate_item_cost_input(&input)?;
        let existing: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM item_costs WHERE sku = $1 FOR UPDATE")
                .bind(&input.sku)
                .fetch_optional(tx.as_mut())
                .await
                .map_err(map_db_error)?;

        if existing.is_some() {
            sqlx::query(
                "UPDATE item_costs SET
                    cost_method = COALESCE($1, cost_method),
                    standard_cost = COALESCE($2, standard_cost),
                    material_cost = COALESCE($3, material_cost),
                    labor_cost = COALESCE($4, labor_cost),
                    overhead_cost = COALESCE($5, overhead_cost),
                    currency = COALESCE($6, currency),
                    effective_date = $7,
                    updated_at = $8
                 WHERE sku = $9",
            )
            .bind(input.cost_method.map(|m| m.to_string()))
            .bind(input.standard_cost)
            .bind(input.material_cost)
            .bind(input.labor_cost)
            .bind(input.overhead_cost)
            .bind(input.currency)
            .bind(to_date(now))
            .bind(now)
            .bind(&input.sku)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        } else {
            let id = Uuid::new_v4();
            let cost_method = input.cost_method.unwrap_or_default();
            let standard_cost = input.standard_cost.unwrap_or_default();
            let material_cost = input.material_cost.unwrap_or_default();
            let labor_cost = input.labor_cost.unwrap_or_default();
            let overhead_cost = input.overhead_cost.unwrap_or_default();
            // The UPDATE branch above passes the caller's `Option` straight
            // through: `COALESCE` means "leave the stored currency alone". A
            // fresh row has nothing to keep, so an omitted currency takes the
            // store's configured base currency.
            let currency = resolve_currency_with_executor(input.currency, tx.as_mut()).await?;

            sqlx::query(
                "INSERT INTO item_costs (id, sku, cost_method, standard_cost, average_cost, last_cost,
                    material_cost, labor_cost, overhead_cost, currency, effective_date, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
            )
            .bind(id)
            .bind(&input.sku)
            .bind(cost_method.to_string())
            .bind(standard_cost)
            .bind(standard_cost) // average_cost starts as standard (matches SQLite)
            .bind(standard_cost) // last_cost starts as standard (matches SQLite)
            .bind(material_cost)
            .bind(labor_cost)
            .bind(overhead_cost)
            .bind(currency)
            .bind(to_date(now))
            .bind(now)
            .bind(now)
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "item_cost.set",
                aggregate_type: "item_cost",
                aggregate_id: &input.sku,
                payload: serde_json::json!({
                    "sku": &input.sku,
                    "created": existing.is_none(),
                    "cost_method": input.cost_method.map(|m| m.to_string()),
                    "standard_cost": input.standard_cost.map(|c| c.to_string()),
                    "material_cost": input.material_cost.map(|c| c.to_string()),
                    "labor_cost": input.labor_cost.map(|c| c.to_string()),
                    "overhead_cost": input.overhead_cost.map(|c| c.to_string()),
                    "currency": input.currency.map(|c| c.to_string()),
                }),
            },
        )
        .await?;
        Ok(())
    }

    pub async fn set_item_cost_async(&self, input: SetItemCost) -> Result<ItemCost> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::set_item_cost_in_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub async fn list_item_costs_async(&self, filter: ItemCostFilter) -> Result<Vec<ItemCost>> {
        let mut builder = QueryBuilder::<Postgres>::new(
            "SELECT id, sku, cost_method, standard_cost, average_cost, last_cost,
                    material_cost, labor_cost, overhead_cost, currency, effective_date,
                    created_at, updated_at
             FROM item_costs WHERE 1=1",
        );

        if let Some(sku) = filter.sku {
            builder.push(" AND sku ILIKE ").push_bind(format!("%{}%", sku));
        }
        if let Some(method) = filter.cost_method {
            builder.push(" AND cost_method = ").push_bind(method.to_string());
        }

        builder.push(" ORDER BY sku");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<ItemCostRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_item_cost).collect::<Result<Vec<_>>>()
    }

    pub async fn update_average_cost_async(
        &self,
        sku: &str,
        quantity: Decimal,
        unit_cost: Decimal,
    ) -> Result<ItemCost> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let result = Self::update_average_cost_in_tx(&mut tx, sku, quantity, unit_cost).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(result)
    }

    pub async fn update_last_cost_async(&self, sku: &str, unit_cost: Decimal) -> Result<ItemCost> {
        Self::validate_cost("unit_cost", unit_cost)?;
        let now = Utc::now();
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let rows =
            sqlx::query("UPDATE item_costs SET last_cost = $1, updated_at = $2 WHERE sku = $3")
                .bind(unit_cost)
                .bind(now)
                .bind(sku)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?
                .rows_affected();
        if rows == 0 {
            return Err(CommerceError::NotFound);
        }
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "item_cost.last_updated",
                aggregate_type: "item_cost",
                aggregate_id: sku,
                payload: serde_json::json!({
                    "sku": sku,
                    "unit_cost": unit_cost.to_string(),
                }),
            },
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;

        self.get_item_cost_async(sku).await?.ok_or(CommerceError::NotFound)
    }

    pub async fn create_cost_layer_async(&self, input: CreateCostLayer) -> Result<CostLayer> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let layer = Self::create_cost_layer_in_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(layer)
    }

    pub async fn get_cost_layer_async(&self, id: Uuid) -> Result<Option<CostLayer>> {
        Self::get_cost_layer_on(&self.pool, id).await
    }

    pub async fn list_cost_layers_async(&self, filter: CostLayerFilter) -> Result<Vec<CostLayer>> {
        let mut builder = QueryBuilder::<Postgres>::new(
            "SELECT id, sku, layer_date, quantity, remaining_quantity, unit_cost, total_cost,
                    source_type, source_id, lot_id, location_id, created_at
             FROM cost_layers WHERE 1=1",
        );

        if let Some(sku) = filter.sku {
            builder.push(" AND sku = ").push_bind(sku);
        }
        if let Some(source_type) = filter.source_type {
            builder.push(" AND source_type = ").push_bind(source_type.to_string());
        }
        if let Some(has_remaining) = filter.has_remaining {
            if has_remaining {
                builder.push(" AND remaining_quantity > 0");
            } else {
                builder.push(" AND remaining_quantity <= 0");
            }
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND layer_date >= ").push_bind(from_date);
        }
        if let Some(to_date_val) = filter.to_date {
            builder.push(" AND layer_date <= ").push_bind(to_date_val);
        }

        builder.push(" ORDER BY layer_date ASC, id ASC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<CostLayerRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_cost_layer).collect::<Result<Vec<_>>>()
    }

    pub async fn issue_fifo_async(&self, input: IssueCostLayers) -> Result<Vec<CostTransaction>> {
        if input.quantity <= Decimal::ZERO {
            return Err(CommerceError::ValidationError("issue quantity must be positive".into()));
        }
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let mut remaining = input.quantity;
        let mut transactions = Vec::new();

        let layers = sqlx::query_as::<_, CostLayerRow>(
            "SELECT id, sku, layer_date, quantity, remaining_quantity, unit_cost, total_cost,
                    source_type, source_id, lot_id, location_id, created_at
             FROM cost_layers WHERE sku = $1 AND remaining_quantity > 0
             ORDER BY layer_date ASC
             FOR UPDATE",
        )
        .bind(&input.sku)
        .fetch_all(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        for layer in layers {
            if remaining <= Decimal::ZERO {
                break;
            }

            let managed = sqlx::query_scalar::<_, Option<String>>(
                "SELECT base_currency FROM cost_layers WHERE id = $1",
            )
            .bind(layer.id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            if managed.is_some() {
                return Err(CommerceError::ValidationError(
                    "Use a physical stock operation to consume managed cost layers".into(),
                ));
            }
            let consume_qty = remaining.min(layer.remaining_quantity);
            let new_remaining = layer.remaining_quantity - consume_qty;

            sqlx::query("UPDATE cost_layers SET remaining_quantity = $1 WHERE id = $2")
                .bind(new_remaining)
                .bind(layer.id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;

            let tx_record = Self::record_cost_transaction_tx(
                &mut tx,
                &input.sku,
                CostTransactionType::Issue,
                consume_qty,
                layer.unit_cost,
                Some(layer.id),
                input.reference_type.as_deref(),
                input.reference_id,
                input.notes.as_deref(),
            )
            .await?;
            transactions.push(tx_record);

            remaining -= consume_qty;
        }

        if remaining > Decimal::ZERO {
            return Err(CommerceError::ValidationError(format!(
                "Insufficient remaining cost layers for sku {} (short by {})",
                input.sku, remaining
            )));
        }

        let issued_total: Decimal = transactions.iter().map(|t| t.total_cost).sum();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_layer.issued_fifo",
                aggregate_type: "item_cost",
                aggregate_id: &input.sku,
                payload: serde_json::json!({
                    "sku": &input.sku,
                    "method": "fifo",
                    "quantity": input.quantity.to_string(),
                    "transaction_count": transactions.len(),
                    "total_cost": issued_total.to_string(),
                    "reference_type": &input.reference_type,
                    "reference_id": input.reference_id.map(|id| id.to_string()),
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(map_db_error)?;
        Ok(transactions)
    }

    pub async fn issue_lifo_async(&self, input: IssueCostLayers) -> Result<Vec<CostTransaction>> {
        if input.quantity <= Decimal::ZERO {
            return Err(CommerceError::ValidationError("issue quantity must be positive".into()));
        }
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let mut remaining = input.quantity;
        let mut transactions = Vec::new();

        let layers = sqlx::query_as::<_, CostLayerRow>(
            "SELECT id, sku, layer_date, quantity, remaining_quantity, unit_cost, total_cost,
                    source_type, source_id, lot_id, location_id, created_at
             FROM cost_layers WHERE sku = $1 AND remaining_quantity > 0
             ORDER BY layer_date DESC
             FOR UPDATE",
        )
        .bind(&input.sku)
        .fetch_all(tx.as_mut())
        .await
        .map_err(map_db_error)?;

        for layer in layers {
            if remaining <= Decimal::ZERO {
                break;
            }

            let managed = sqlx::query_scalar::<_, Option<String>>(
                "SELECT base_currency FROM cost_layers WHERE id = $1",
            )
            .bind(layer.id)
            .fetch_one(tx.as_mut())
            .await
            .map_err(map_db_error)?;
            if managed.is_some() {
                return Err(CommerceError::ValidationError(
                    "Use a physical stock operation to consume managed cost layers".into(),
                ));
            }
            let consume_qty = remaining.min(layer.remaining_quantity);
            let new_remaining = layer.remaining_quantity - consume_qty;

            sqlx::query("UPDATE cost_layers SET remaining_quantity = $1 WHERE id = $2")
                .bind(new_remaining)
                .bind(layer.id)
                .execute(tx.as_mut())
                .await
                .map_err(map_db_error)?;

            let tx_record = Self::record_cost_transaction_tx(
                &mut tx,
                &input.sku,
                CostTransactionType::Issue,
                consume_qty,
                layer.unit_cost,
                Some(layer.id),
                input.reference_type.as_deref(),
                input.reference_id,
                input.notes.as_deref(),
            )
            .await?;
            transactions.push(tx_record);

            remaining -= consume_qty;
        }

        if remaining > Decimal::ZERO {
            return Err(CommerceError::ValidationError(format!(
                "Insufficient remaining cost layers for sku {} (short by {})",
                input.sku, remaining
            )));
        }

        let issued_total: Decimal = transactions.iter().map(|t| t.total_cost).sum();
        super::kernel_outbox::record_outbox_fact(
            tx.as_mut(),
            crate::kernel_outbox::RecordedFact {
                event_type: "cost_layer.issued_lifo",
                aggregate_type: "item_cost",
                aggregate_id: &input.sku,
                payload: serde_json::json!({
                    "sku": &input.sku,
                    "method": "lifo",
                    "quantity": input.quantity.to_string(),
                    "transaction_count": transactions.len(),
                    "total_cost": issued_total.to_string(),
                    "reference_type": &input.reference_type,
                    "reference_id": input.reference_id.map(|id| id.to_string()),
                }),
            },
        )
        .await?;

        tx.commit().await.map_err(map_db_error)?;
        Ok(transactions)
    }

    pub async fn get_layers_remaining_async(&self, sku: &str) -> Result<Decimal> {
        let total: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(remaining_quantity), 0) FROM cost_layers WHERE sku = $1",
        )
        .bind(sku)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(total)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn record_cost_transaction_async(
        &self,
        sku: &str,
        transaction_type: CostTransactionType,
        quantity: Decimal,
        unit_cost: Decimal,
        layer_id: Option<Uuid>,
        reference_type: Option<&str>,
        reference_id: Option<Uuid>,
        notes: Option<&str>,
    ) -> Result<CostTransaction> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let record = Self::record_cost_transaction_tx(
            &mut tx,
            sku,
            transaction_type,
            quantity,
            unit_cost,
            layer_id,
            reference_type,
            reference_id,
            notes,
        )
        .await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(record)
    }

    pub async fn list_cost_transactions_async(
        &self,
        filter: CostTransactionFilter,
    ) -> Result<Vec<CostTransaction>> {
        let mut builder = QueryBuilder::<Postgres>::new(
            "SELECT id, sku, transaction_type, quantity, unit_cost, total_cost,
                    layer_id, reference_type, reference_id, notes, created_at
             FROM cost_transactions WHERE 1=1",
        );

        if let Some(sku) = filter.sku {
            builder.push(" AND sku = ").push_bind(sku);
        }
        if let Some(tx_type) = filter.transaction_type {
            builder.push(" AND transaction_type = ").push_bind(tx_type.to_string());
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND created_at >= ").push_bind(from_date);
        }
        if let Some(to_date_val) = filter.to_date {
            builder.push(" AND created_at <= ").push_bind(to_date_val);
        }

        builder.push(" ORDER BY created_at DESC, id DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<CostTransactionRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_cost_transaction).collect::<Result<Vec<_>>>()
    }

    pub async fn record_variance_async(&self, input: RecordCostVariance) -> Result<CostVariance> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let variance = Self::record_variance_in_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(variance)
    }

    pub async fn list_variances_async(
        &self,
        filter: CostVarianceFilter,
    ) -> Result<Vec<CostVariance>> {
        let mut builder = QueryBuilder::<Postgres>::new(
            "SELECT id, sku, variance_type, variance_date, standard_cost, actual_cost,
                    variance_amount, variance_percent, quantity, total_variance,
                    reference_type, reference_id, notes, created_at
             FROM cost_variances WHERE 1=1",
        );

        if let Some(sku) = filter.sku {
            builder.push(" AND sku = ").push_bind(sku);
        }
        if let Some(var_type) = filter.variance_type {
            builder.push(" AND variance_type = ").push_bind(var_type.to_string());
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND variance_date >= ").push_bind(from_date);
        }
        if let Some(to_date_val) = filter.to_date {
            builder.push(" AND variance_date <= ").push_bind(to_date_val);
        }

        builder.push(" ORDER BY variance_date DESC, id DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<CostVarianceRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_cost_variance).collect::<Result<Vec<_>>>()
    }

    pub async fn get_variance_summary_async(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Decimal> {
        let total: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(total_variance), 0) FROM cost_variances
             WHERE variance_date BETWEEN $1 AND $2",
        )
        .bind(from)
        .bind(to)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(total)
    }

    pub async fn create_adjustment_async(
        &self,
        input: CreateCostAdjustment,
    ) -> Result<CostAdjustment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let adjustment = Self::create_adjustment_in_tx(&mut tx, input).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(adjustment)
    }

    pub async fn get_adjustment_async(&self, id: Uuid) -> Result<Option<CostAdjustment>> {
        Self::get_adjustment_on(&self.pool, id).await
    }

    pub async fn list_adjustments_async(
        &self,
        filter: CostAdjustmentFilter,
    ) -> Result<Vec<CostAdjustment>> {
        let mut builder = QueryBuilder::<Postgres>::new(
            "SELECT id, adjustment_number, sku, adjustment_type, previous_cost, new_cost,
                    adjustment_amount, reason, approved_by, approved_at, status, created_by, created_at
             FROM cost_adjustments WHERE 1=1",
        );

        if let Some(sku) = filter.sku {
            builder.push(" AND sku = ").push_bind(sku);
        }
        if let Some(status) = filter.status {
            builder.push(" AND status = ").push_bind(status.to_string());
        }
        if let Some(adjustment_type) = filter.adjustment_type {
            builder.push(" AND adjustment_type = ").push_bind(adjustment_type.to_string());
        }
        if let Some(from_date) = filter.from_date {
            builder.push(" AND created_at >= ").push_bind(from_date);
        }
        if let Some(to_date_val) = filter.to_date {
            builder.push(" AND created_at <= ").push_bind(to_date_val);
        }

        builder.push(" ORDER BY created_at DESC, id DESC");

        builder.push(" LIMIT ").push_bind(super::effective_limit(filter.limit));
        if let Some(offset) = filter.offset {
            builder.push(" OFFSET ").push_bind(offset as i64);
        }

        let rows = builder
            .build_query_as::<CostAdjustmentRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_error)?;

        rows.into_iter().map(Self::row_to_cost_adjustment).collect::<Result<Vec<_>>>()
    }

    pub async fn approve_adjustment_async(
        &self,
        id: Uuid,
        approved_by: &str,
    ) -> Result<CostAdjustment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let adjustment = Self::approve_adjustment_in_tx(&mut tx, id, approved_by).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(adjustment)
    }

    pub async fn apply_adjustment_async(&self, id: Uuid) -> Result<CostAdjustment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let adjustment = Self::apply_adjustment_in_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(adjustment)
    }

    pub async fn reject_adjustment_async(&self, id: Uuid) -> Result<CostAdjustment> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        let adjustment = Self::reject_adjustment_in_tx(&mut tx, id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(adjustment)
    }

    pub async fn calculate_rollup_async(
        &self,
        sku: &str,
        bom_id: Option<Uuid>,
    ) -> Result<CostRollup> {
        Self::validate_sku(sku)?;
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        // All levels of the BOM and their costs must describe one snapshot.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let rollup = Self::calculate_rollup_in_tx(&mut tx, sku, bom_id).await?;
        tx.commit().await.map_err(map_db_error)?;
        Ok(rollup)
    }

    pub async fn get_rollup_async(&self, sku: &str) -> Result<Option<CostRollup>> {
        let row = sqlx::query_as::<_, CostRollupRow>(
            "SELECT id, sku, bom_id, rollup_date, material_cost, labor_cost, overhead_cost,
                    total_cost, previous_cost, cost_change, created_at
             FROM cost_rollups WHERE sku = $1 ORDER BY rollup_date DESC, created_at DESC, id DESC LIMIT 1",
        )
        .bind(sku)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_error)?;

        Ok(row.map(Self::row_to_cost_rollup))
    }

    pub async fn get_inventory_valuation_async(
        &self,
        cost_method: CostMethod,
    ) -> Result<InventoryValuation> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let rows = super::stock_valuation::summaries(&mut tx, None, cost_method).await?;
        tx.rollback().await.map_err(map_db_error)?;
        crate::stock_valuation::report(rows, cost_method)
    }

    pub async fn get_sku_cost_summary_async(&self, sku: &str) -> Result<Option<SkuCostSummary>> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let rows =
            super::stock_valuation::summaries(&mut tx, Some(sku), CostMethod::Average).await?;
        tx.rollback().await.map_err(map_db_error)?;
        Ok(rows.into_iter().next())
    }

    pub async fn get_total_inventory_value_async(&self) -> Result<Decimal> {
        let mut tx = self.pool.begin().await.map_err(map_db_error)?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(tx.as_mut())
            .await
            .map_err(map_db_error)?;
        let rows = super::stock_valuation::summaries(&mut tx, None, CostMethod::Average).await?;
        tx.rollback().await.map_err(map_db_error)?;
        Ok(crate::stock_valuation::report(rows, CostMethod::Average)?.total_value)
    }
}

impl CostAccountingRepository for PgCostAccountingRepository {
    fn transaction_cogs(
        &self,
        from: chrono::NaiveDate,
        to: chrono::NaiveDate,
    ) -> Result<stateset_core::TransactionCogsReport> {
        block_on(self.transaction_cogs_async(from, to))
    }

    fn close_books_check(&self) -> Result<stateset_core::CloseBooksReport> {
        block_on(self.close_books_check_async())
    }

    fn get_item_cost(&self, sku: &str) -> Result<Option<ItemCost>> {
        block_on(self.get_item_cost_async(sku))
    }

    fn set_item_cost(&self, input: SetItemCost) -> Result<ItemCost> {
        block_on(self.set_item_cost_async(input))
    }

    fn list_item_costs(&self, filter: ItemCostFilter) -> Result<Vec<ItemCost>> {
        block_on(self.list_item_costs_async(filter))
    }

    fn update_average_cost(
        &self,
        sku: &str,
        quantity: Decimal,
        unit_cost: Decimal,
    ) -> Result<ItemCost> {
        block_on(self.update_average_cost_async(sku, quantity, unit_cost))
    }

    fn update_last_cost(&self, sku: &str, unit_cost: Decimal) -> Result<ItemCost> {
        block_on(self.update_last_cost_async(sku, unit_cost))
    }

    fn create_cost_layer(&self, input: CreateCostLayer) -> Result<CostLayer> {
        block_on(self.create_cost_layer_async(input))
    }

    fn get_cost_layer(&self, id: Uuid) -> Result<Option<CostLayer>> {
        block_on(self.get_cost_layer_async(id))
    }

    fn list_cost_layers(&self, filter: CostLayerFilter) -> Result<Vec<CostLayer>> {
        block_on(self.list_cost_layers_async(filter))
    }

    fn issue_fifo(&self, input: IssueCostLayers) -> Result<Vec<CostTransaction>> {
        block_on(self.issue_fifo_async(input))
    }

    fn issue_lifo(&self, input: IssueCostLayers) -> Result<Vec<CostTransaction>> {
        block_on(self.issue_lifo_async(input))
    }

    fn get_layers_remaining(&self, sku: &str) -> Result<Decimal> {
        block_on(self.get_layers_remaining_async(sku))
    }

    fn record_cost_transaction(
        &self,
        sku: &str,
        transaction_type: CostTransactionType,
        quantity: Decimal,
        unit_cost: Decimal,
        layer_id: Option<Uuid>,
        reference_type: Option<&str>,
        reference_id: Option<Uuid>,
        notes: Option<&str>,
    ) -> Result<CostTransaction> {
        block_on(self.record_cost_transaction_async(
            sku,
            transaction_type,
            quantity,
            unit_cost,
            layer_id,
            reference_type,
            reference_id,
            notes,
        ))
    }

    fn list_cost_transactions(
        &self,
        filter: CostTransactionFilter,
    ) -> Result<Vec<CostTransaction>> {
        block_on(self.list_cost_transactions_async(filter))
    }

    fn record_variance(&self, input: RecordCostVariance) -> Result<CostVariance> {
        block_on(self.record_variance_async(input))
    }

    fn list_variances(&self, filter: CostVarianceFilter) -> Result<Vec<CostVariance>> {
        block_on(self.list_variances_async(filter))
    }

    fn get_variance_summary(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Decimal> {
        block_on(self.get_variance_summary_async(from, to))
    }

    fn create_adjustment(&self, input: CreateCostAdjustment) -> Result<CostAdjustment> {
        block_on(self.create_adjustment_async(input))
    }

    fn get_adjustment(&self, id: Uuid) -> Result<Option<CostAdjustment>> {
        block_on(self.get_adjustment_async(id))
    }

    fn list_adjustments(&self, filter: CostAdjustmentFilter) -> Result<Vec<CostAdjustment>> {
        block_on(self.list_adjustments_async(filter))
    }

    fn approve_adjustment(&self, id: Uuid, approved_by: &str) -> Result<CostAdjustment> {
        block_on(self.approve_adjustment_async(id, approved_by))
    }

    fn apply_adjustment(&self, id: Uuid) -> Result<CostAdjustment> {
        block_on(self.apply_adjustment_async(id))
    }

    fn reject_adjustment(&self, id: Uuid) -> Result<CostAdjustment> {
        block_on(self.reject_adjustment_async(id))
    }

    fn calculate_rollup(&self, sku: &str, bom_id: Option<Uuid>) -> Result<CostRollup> {
        block_on(self.calculate_rollup_async(sku, bom_id))
    }

    fn get_rollup(&self, sku: &str) -> Result<Option<CostRollup>> {
        block_on(self.get_rollup_async(sku))
    }

    fn get_inventory_valuation(&self, cost_method: CostMethod) -> Result<InventoryValuation> {
        block_on(self.get_inventory_valuation_async(cost_method))
    }

    fn get_sku_cost_summary(&self, sku: &str) -> Result<Option<SkuCostSummary>> {
        block_on(self.get_sku_cost_summary_async(sku))
    }

    fn get_total_inventory_value(&self) -> Result<Decimal> {
        block_on(self.get_total_inventory_value_async())
    }
}

fn to_date(dt: DateTime<Utc>) -> NaiveDate {
    dt.date_naive()
}

const fn from_date(date: NaiveDate) -> DateTime<Utc> {
    DateTime::from_naive_utc_and_offset(date.and_time(NaiveTime::MIN), Utc)
}
