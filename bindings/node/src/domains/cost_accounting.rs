//! Cost Accounting API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;

// ============================================================================
// Cost Accounting API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SetItemCostInput {
    pub sku: String,
    #[napi(ts_type = "CostMethodInput")]
    pub cost_method: Option<String>,
    pub standard_cost: Option<String>,
    pub material_cost: Option<String>,
    pub labor_cost: Option<String>,
    pub overhead_cost: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ItemCostOutput {
    pub id: String,
    pub sku: String,
    #[napi(ts_type = "CostMethod")]
    pub cost_method: String,
    /// Exact decimal string.
    pub standard_cost: String,
    /// Exact base-10 standard cost, straight from the engine's `Decimal`. Prefer this field for money.
    pub standard_cost_exact: String,
    /// Exact decimal string.
    pub average_cost: String,
    /// Exact base-10 average cost, straight from the engine's `Decimal`. Prefer this field for money.
    pub average_cost_exact: String,
    /// Exact decimal string.
    pub last_cost: String,
    /// Exact base-10 last cost, straight from the engine's `Decimal`. Prefer this field for money.
    pub last_cost_exact: String,
    /// Exact decimal string.
    pub material_cost: String,
    /// Exact base-10 material cost, straight from the engine's `Decimal`. Prefer this field for money.
    pub material_cost_exact: String,
    /// Exact decimal string.
    pub labor_cost: String,
    /// Exact base-10 labor cost, straight from the engine's `Decimal`. Prefer this field for money.
    pub labor_cost_exact: String,
    /// Exact decimal string.
    pub overhead_cost: String,
    /// Exact base-10 overhead cost, straight from the engine's `Decimal`. Prefer this field for money.
    pub overhead_cost_exact: String,
}

impl TryFrom<stateset_core::ItemCost> for ItemCostOutput {
    type Error = Error;

    fn try_from(c: stateset_core::ItemCost) -> Result<Self> {
        let standard_cost = c.standard_cost.to_string();
        let standard_cost_exact = standard_cost.clone();
        let average_cost = c.average_cost.to_string();
        let average_cost_exact = average_cost.clone();
        let last_cost = c.last_cost.to_string();
        let last_cost_exact = last_cost.clone();
        let material_cost = c.material_cost.to_string();
        let material_cost_exact = material_cost.clone();
        let labor_cost = c.labor_cost.to_string();
        let labor_cost_exact = labor_cost.clone();
        let overhead_cost = c.overhead_cost.to_string();
        let overhead_cost_exact = overhead_cost.clone();
        Ok(Self {
            id: c.id.to_string(),
            sku: c.sku,
            cost_method: format!("{:?}", c.cost_method),
            standard_cost,
            standard_cost_exact,
            average_cost,
            average_cost_exact,
            last_cost,
            last_cost_exact,
            material_cost,
            material_cost_exact,
            labor_cost,
            labor_cost_exact,
            overhead_cost,
            overhead_cost_exact,
        })
    }
}

pub(crate) fn parse_cost_method(s: &str) -> Result<stateset_core::CostMethod> {
    Ok(match s.to_lowercase().as_str() {
        "standard" => stateset_core::CostMethod::Standard,
        "average" => stateset_core::CostMethod::Average,
        "fifo" => stateset_core::CostMethod::Fifo,
        "lifo" => stateset_core::CostMethod::Lifo,
        _ => {
            return Err(unknown_variant(
                "cost method",
                s,
                &["standard", "average", "fifo", "lifo"],
            ));
        }
    })
}

/// Optional filters for `CostAccounting.listItemCosts`. No argument lists all.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ItemCostFilterInput {
    pub sku: Option<String>,
    /// The rendered form (`Fifo`) or the engine's lowercase (`fifo`).
    #[napi(ts_type = "CostMethodFilter")]
    pub cost_method: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl TryFrom<ItemCostFilterInput> for stateset_core::ItemCostFilter {
    type Error = Error;

    fn try_from(f: ItemCostFilterInput) -> Result<Self> {
        Ok(Self {
            sku: f.sku,
            cost_method: parse_optional_enum(f.cost_method, "cost method")?,
            limit: f.limit,
            offset: f.offset,
        })
    }
}

#[napi]
pub struct CostAccounting {
    pub(crate) commerce: Handle,
}

#[napi]
impl CostAccounting {
    /// Get item cost
    #[napi]
    pub async fn get_item_cost(&self, sku: String) -> Result<Option<ItemCostOutput>> {
        let commerce = self.commerce.get()?;
        let cost = commerce
            .cost_accounting()
            .get_item_cost(&sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get cost", e))?;
        convert_optional_output(cost)
    }

    /// Set item cost
    #[napi]
    pub async fn set_item_cost(&self, input: SetItemCostInput) -> Result<ItemCostOutput> {
        let commerce = self.commerce.get()?;
        let cost = commerce
            .cost_accounting()
            .set_item_cost(stateset_core::SetItemCost {
                sku: input.sku,
                cost_method: input.cost_method.map(|s| parse_cost_method(&s)).transpose()?,
                standard_cost: optional_decimal_string(input.standard_cost, "item standard cost")?,
                material_cost: optional_decimal_string(input.material_cost, "item material cost")?,
                labor_cost: optional_decimal_string(input.labor_cost, "item labor cost")?,
                overhead_cost: optional_decimal_string(input.overhead_cost, "item overhead cost")?,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to set cost", e))?;
        convert_output(cost)
    }

    /// List item costs, optionally filtered and paginated. No argument lists all.
    #[napi]
    pub async fn list_item_costs(
        &self,
        filter: Option<ItemCostFilterInput>,
    ) -> Result<Vec<ItemCostOutput>> {
        let commerce = self.commerce.get()?;
        let filter: stateset_core::ItemCostFilter = filter.unwrap_or_default().try_into()?;
        let costs = commerce
            .cost_accounting()
            .list_item_costs(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list costs", e))?;
        convert_outputs(costs)
    }

    /// Update average cost
    #[napi]
    pub async fn update_average_cost(
        &self,
        sku: String,
        quantity: String,
        unit_cost: String,
    ) -> Result<ItemCostOutput> {
        let commerce = self.commerce.get()?;
        let cost = commerce
            .cost_accounting()
            .update_average_cost(
                &sku,
                parse_decimal_str(&quantity, "average cost quantity")?,
                parse_decimal_str(&unit_cost, "average cost unit cost")?,
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update cost", e))?;
        convert_output(cost)
    }

    /// Get total inventory value
    #[napi]
    pub async fn get_total_inventory_value(&self) -> Result<String> {
        let commerce = self.commerce.get()?;
        let total = commerce
            .cost_accounting()
            .get_total_inventory_value()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get value", e))?;
        Ok(total.to_string())
    }

    #[napi]
    pub async fn update_last_cost(&self, sku: String, unit_cost: String) -> Result<ItemCostOutput> {
        let commerce = self.commerce.get()?;
        let cost = commerce
            .cost_accounting()
            .update_last_cost(&sku, parse_decimal_str(&unit_cost, "unit cost")?)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update last cost", e))?;
        convert_output(cost)
    }

    #[napi]
    pub async fn create_cost_layer(&self, input: CreateCostLayerInput) -> Result<CostLayerOutput> {
        let commerce = self.commerce.get()?;
        let source_type = match input.source_type.as_deref() {
            Some(s) => parse_cost_enum(s, "cost layer source")?,
            None => stateset_core::CostLayerSource::Purchase,
        };
        let layer = commerce
            .cost_accounting()
            .create_cost_layer(stateset_core::CreateCostLayer {
                sku: input.sku,
                quantity: parse_decimal_str(&input.quantity, "cost layer quantity")?,
                unit_cost: parse_decimal_str(&input.unit_cost, "cost layer unit cost")?,
                source_type,
                source_id: parse_optional_id(input.source_id, "source")?,
                lot_id: parse_optional_id(input.lot_id, "lot")?,
                location_id: input.location_id,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create cost layer", e))?;
        Ok(layer.into())
    }

    #[napi]
    pub async fn get_cost_layer(&self, id: String) -> Result<Option<CostLayerOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "cost layer")?;
        let layer = commerce
            .cost_accounting()
            .get_cost_layer(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get cost layer", e))?;
        Ok(layer.map(Into::into))
    }

    #[napi]
    pub async fn list_cost_layers(
        &self,
        filter: Option<CostLayerFilterInput>,
    ) -> Result<Vec<CostLayerOutput>> {
        let commerce = self.commerce.get()?;
        let f = filter.unwrap_or_default();
        let layers = commerce
            .cost_accounting()
            .list_cost_layers(stateset_core::CostLayerFilter {
                sku: f.sku,
                source_type: parse_optional_enum(f.source_type, "cost layer source")?,
                has_remaining: f.has_remaining,
                from_date: parse_optional_datetime(f.from_date, "from date")?,
                to_date: parse_optional_datetime(f.to_date, "to date")?,
                limit: f.limit,
                offset: f.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list cost layers", e))?;
        Ok(layers.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn issue_fifo(
        &self,
        input: IssueCostLayersInput,
    ) -> Result<Vec<CostTransactionOutput>> {
        let commerce = self.commerce.get()?;
        let txs = commerce
            .cost_accounting()
            .issue_fifo(stateset_core::IssueCostLayers {
                sku: input.sku,
                quantity: parse_decimal_str(&input.quantity, "issue quantity")?,
                reference_type: input.reference_type,
                reference_id: parse_optional_id(input.reference_id, "reference")?,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to issue FIFO cost layers", e))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn issue_lifo(
        &self,
        input: IssueCostLayersInput,
    ) -> Result<Vec<CostTransactionOutput>> {
        let commerce = self.commerce.get()?;
        let txs = commerce
            .cost_accounting()
            .issue_lifo(stateset_core::IssueCostLayers {
                sku: input.sku,
                quantity: parse_decimal_str(&input.quantity, "issue quantity")?,
                reference_type: input.reference_type,
                reference_id: parse_optional_id(input.reference_id, "reference")?,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to issue LIFO cost layers", e))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn get_layers_remaining(&self, sku: String) -> Result<String> {
        let commerce = self.commerce.get()?;
        let rem = commerce
            .cost_accounting()
            .get_layers_remaining(&sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get remaining cost layers", e))?;
        Ok(rem.to_string())
    }

    #[napi]
    pub async fn record_cost_transaction(
        &self,
        input: RecordCostTransactionInput,
    ) -> Result<CostTransactionOutput> {
        let commerce = self.commerce.get()?;
        let tx_type = parse_cost_enum(&input.transaction_type, "cost transaction type")?;
        let tx = commerce
            .cost_accounting()
            .record_cost_transaction(
                &input.sku,
                tx_type,
                parse_decimal_str(&input.quantity, "cost transaction quantity")?,
                parse_decimal_str(&input.unit_cost, "cost transaction unit cost")?,
                parse_optional_id(input.layer_id, "layer")?,
                input.reference_type.as_deref(),
                parse_optional_id(input.reference_id, "reference")?,
                input.notes.as_deref(),
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to record cost transaction", e))?;
        Ok(tx.into())
    }

    #[napi]
    pub async fn list_cost_transactions(
        &self,
        filter: Option<CostTransactionFilterInput>,
    ) -> Result<Vec<CostTransactionOutput>> {
        let commerce = self.commerce.get()?;
        let f = filter.unwrap_or_default();
        let txs = commerce
            .cost_accounting()
            .list_cost_transactions(stateset_core::CostTransactionFilter {
                sku: f.sku,
                transaction_type: parse_optional_enum(f.transaction_type, "cost transaction type")?,
                from_date: parse_optional_datetime(f.from_date, "from date")?,
                to_date: parse_optional_datetime(f.to_date, "to date")?,
                limit: f.limit,
                offset: f.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list cost transactions", e))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn record_variance(
        &self,
        input: RecordCostVarianceInput,
    ) -> Result<CostVarianceOutput> {
        let commerce = self.commerce.get()?;
        let variance = commerce
            .cost_accounting()
            .record_variance(stateset_core::RecordCostVariance {
                sku: input.sku,
                variance_type: parse_cost_enum(&input.variance_type, "variance type")?,
                standard_cost: parse_decimal_str(&input.standard_cost, "standard cost")?,
                actual_cost: parse_decimal_str(&input.actual_cost, "actual cost")?,
                quantity: parse_decimal_str(&input.quantity, "variance quantity")?,
                reference_type: input.reference_type,
                reference_id: parse_optional_id(input.reference_id, "reference")?,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to record cost variance", e))?;
        Ok(variance.into())
    }

    #[napi]
    pub async fn list_variances(
        &self,
        filter: Option<CostVarianceFilterInput>,
    ) -> Result<Vec<CostVarianceOutput>> {
        let commerce = self.commerce.get()?;
        let f = filter.unwrap_or_default();
        let rows = commerce
            .cost_accounting()
            .list_variances(stateset_core::CostVarianceFilter {
                sku: f.sku,
                variance_type: parse_optional_enum(f.variance_type, "variance type")?,
                from_date: parse_optional_datetime(f.from_date, "from date")?,
                to_date: parse_optional_datetime(f.to_date, "to date")?,
                limit: f.limit,
                offset: f.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list cost variances", e))?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn get_variance_summary(&self, from: String, to: String) -> Result<String> {
        let commerce = self.commerce.get()?;
        let from_dt = parse_cost_datetime(&from, "from")?;
        let to_dt = parse_cost_datetime(&to, "to")?;
        let summary = commerce
            .cost_accounting()
            .get_variance_summary(from_dt, to_dt)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get variance summary", e))?;
        Ok(summary.to_string())
    }

    #[napi]
    pub async fn create_adjustment(
        &self,
        input: CreateCostAdjustmentInput,
    ) -> Result<CostAdjustmentOutput> {
        let commerce = self.commerce.get()?;
        let adj = commerce
            .cost_accounting()
            .create_adjustment(stateset_core::CreateCostAdjustment {
                sku: input.sku,
                adjustment_type: parse_cost_enum(&input.adjustment_type, "cost adjustment type")?,
                new_cost: parse_decimal_str(&input.new_cost, "new cost")?,
                reason: input.reason,
                created_by: input.created_by,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create cost adjustment", e))?;
        Ok(adj.into())
    }

    #[napi]
    pub async fn get_adjustment(&self, id: String) -> Result<Option<CostAdjustmentOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "cost adjustment")?;
        let adj = commerce
            .cost_accounting()
            .get_adjustment(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get cost adjustment", e))?;
        Ok(adj.map(Into::into))
    }

    #[napi]
    pub async fn list_adjustments(
        &self,
        filter: Option<CostAdjustmentFilterInput>,
    ) -> Result<Vec<CostAdjustmentOutput>> {
        let commerce = self.commerce.get()?;
        let f = filter.unwrap_or_default();
        let rows = commerce
            .cost_accounting()
            .list_adjustments(stateset_core::CostAdjustmentFilter {
                sku: f.sku,
                status: parse_optional_enum(f.status, "cost adjustment status")?,
                adjustment_type: parse_optional_enum(f.adjustment_type, "cost adjustment type")?,
                from_date: parse_optional_datetime(f.from_date, "from date")?,
                to_date: parse_optional_datetime(f.to_date, "to date")?,
                limit: f.limit,
                offset: f.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list cost adjustments", e))?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn approve_adjustment(
        &self,
        id: String,
        approved_by: String,
    ) -> Result<CostAdjustmentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "cost adjustment")?;
        let adj = commerce
            .cost_accounting()
            .approve_adjustment(uuid, &approved_by)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to approve cost adjustment", e))?;
        Ok(adj.into())
    }

    #[napi]
    pub async fn apply_adjustment(&self, id: String) -> Result<CostAdjustmentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "cost adjustment")?;
        let adj = commerce
            .cost_accounting()
            .apply_adjustment(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to apply cost adjustment", e))?;
        Ok(adj.into())
    }

    #[napi]
    pub async fn reject_adjustment(&self, id: String) -> Result<CostAdjustmentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "cost adjustment")?;
        let adj = commerce
            .cost_accounting()
            .reject_adjustment(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to reject cost adjustment", e))?;
        Ok(adj.into())
    }

    #[napi]
    pub async fn calculate_rollup(
        &self,
        sku: String,
        bom_id: Option<String>,
    ) -> Result<CostRollupOutput> {
        let commerce = self.commerce.get()?;
        let rollup = commerce
            .cost_accounting()
            .calculate_rollup(&sku, parse_optional_id(bom_id, "BOM")?)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to calculate cost rollup", e))?;
        Ok(rollup.into())
    }

    #[napi]
    pub async fn get_rollup(&self, sku: String) -> Result<Option<CostRollupOutput>> {
        let commerce = self.commerce.get()?;
        let rollup = commerce
            .cost_accounting()
            .get_rollup(&sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get cost rollup", e))?;
        Ok(rollup.map(Into::into))
    }

    #[napi]
    pub async fn get_inventory_valuation(
        &self,
        #[napi(ts_arg_type = "CostMethodFilter")] cost_method: Option<String>,
    ) -> Result<InventoryValuationOutput> {
        let commerce = self.commerce.get()?;
        let method = parse_optional_enum(cost_method, "cost method")?
            .unwrap_or(stateset_core::CostMethod::Average);
        let val = commerce
            .cost_accounting()
            .get_inventory_valuation(method)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get inventory valuation", e))?;
        Ok(val.into())
    }

    #[napi]
    pub async fn get_sku_cost_summary(&self, sku: String) -> Result<Option<SkuCostSummaryOutput>> {
        let commerce = self.commerce.get()?;
        let summary = commerce
            .cost_accounting()
            .get_sku_cost_summary(&sku)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get SKU cost summary", e))?;
        Ok(summary.map(Into::into))
    }

    #[napi]
    pub async fn transaction_cogs(
        &self,
        from: String,
        to: String,
    ) -> Result<TransactionCogsReportOutput> {
        let commerce = self.commerce.get()?;
        let from_date = parse_naive_date(&from, "from")?;
        let to_date = parse_naive_date(&to, "to")?;
        let report = commerce
            .cost_accounting()
            .transaction_cogs(from_date, to_date)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to compute transaction COGS", e))?;
        Ok(report.into())
    }

    #[napi]
    pub async fn close_books_check(&self) -> Result<CloseBooksReportOutput> {
        let commerce = self.commerce.get()?;
        let report = commerce
            .cost_accounting()
            .close_books_check()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to run close books check", e))?;
        Ok(report.into())
    }
}

fn parse_cost_enum<T: std::str::FromStr>(value: &str, what: &str) -> Result<T> {
    let trimmed = value.trim();
    trimmed
        .parse::<T>()
        .or_else(|_| snake_case_token(trimmed).parse::<T>())
        .map_err(|_| coded(ErrCode::Validation, format!("Invalid {what}: '{value}'")))
}

fn parse_cost_datetime(value: &str, field: &str) -> Result<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|d| d.with_timezone(&chrono::Utc))
        .map_err(|_| coded(ErrCode::Validation, format!("Invalid RFC 3339 timestamp for {field}")))
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateCostLayerInput {
    pub sku: String,
    pub quantity: String,
    pub unit_cost: String,
    pub source_type: Option<String>,
    pub source_id: Option<String>,
    pub lot_id: Option<String>,
    pub location_id: Option<i32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CostLayerFilterInput {
    pub sku: Option<String>,
    pub source_type: Option<String>,
    pub has_remaining: Option<bool>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct IssueCostLayersInput {
    pub sku: String,
    pub quantity: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct RecordCostTransactionInput {
    pub sku: String,
    pub transaction_type: String,
    pub quantity: String,
    pub unit_cost: String,
    pub layer_id: Option<String>,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CostTransactionFilterInput {
    pub sku: Option<String>,
    pub transaction_type: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct RecordCostVarianceInput {
    pub sku: String,
    pub variance_type: String,
    pub standard_cost: String,
    pub actual_cost: String,
    pub quantity: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CostVarianceFilterInput {
    pub sku: Option<String>,
    pub variance_type: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateCostAdjustmentInput {
    pub sku: String,
    pub adjustment_type: String,
    pub new_cost: String,
    pub reason: String,
    pub created_by: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CostAdjustmentFilterInput {
    pub sku: Option<String>,
    pub status: Option<String>,
    pub adjustment_type: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CostLayerOutput {
    pub id: String,
    pub sku: String,
    pub layer_date: String,
    pub quantity: String,
    pub remaining_quantity: String,
    pub unit_cost: String,
    pub total_cost: String,
    pub source_type: String,
    pub source_id: Option<String>,
    pub lot_id: Option<String>,
    pub location_id: Option<i32>,
    pub created_at: String,
}

impl From<stateset_core::CostLayer> for CostLayerOutput {
    fn from(v: stateset_core::CostLayer) -> Self {
        Self {
            id: v.id.to_string(),
            sku: v.sku,
            layer_date: v.layer_date.to_rfc3339(),
            quantity: v.quantity.to_string(),
            remaining_quantity: v.remaining_quantity.to_string(),
            unit_cost: v.unit_cost.to_string(),
            total_cost: v.total_cost.to_string(),
            source_type: v.source_type.to_string(),
            source_id: v.source_id.map(|id| id.to_string()),
            lot_id: v.lot_id.map(|id| id.to_string()),
            location_id: v.location_id,
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CostTransactionOutput {
    pub id: String,
    pub sku: String,
    pub transaction_type: String,
    pub quantity: String,
    pub unit_cost: String,
    pub total_cost: String,
    pub layer_id: Option<String>,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::CostTransaction> for CostTransactionOutput {
    fn from(v: stateset_core::CostTransaction) -> Self {
        Self {
            id: v.id.to_string(),
            sku: v.sku,
            transaction_type: v.transaction_type.to_string(),
            quantity: v.quantity.to_string(),
            unit_cost: v.unit_cost.to_string(),
            total_cost: v.total_cost.to_string(),
            layer_id: v.layer_id.map(|id| id.to_string()),
            reference_type: v.reference_type,
            reference_id: v.reference_id.map(|id| id.to_string()),
            notes: v.notes,
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CostVarianceOutput {
    pub id: String,
    pub sku: String,
    pub variance_type: String,
    pub variance_date: String,
    pub standard_cost: String,
    pub actual_cost: String,
    pub variance_amount: String,
    pub variance_percent: String,
    pub quantity: String,
    pub total_variance: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::CostVariance> for CostVarianceOutput {
    fn from(v: stateset_core::CostVariance) -> Self {
        Self {
            id: v.id.to_string(),
            sku: v.sku,
            variance_type: v.variance_type.to_string(),
            variance_date: v.variance_date.to_rfc3339(),
            standard_cost: v.standard_cost.to_string(),
            actual_cost: v.actual_cost.to_string(),
            variance_amount: v.variance_amount.to_string(),
            variance_percent: v.variance_percent.to_string(),
            quantity: v.quantity.to_string(),
            total_variance: v.total_variance.to_string(),
            reference_type: v.reference_type,
            reference_id: v.reference_id.map(|id| id.to_string()),
            notes: v.notes,
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CostAdjustmentOutput {
    pub id: String,
    pub adjustment_number: String,
    pub sku: String,
    pub adjustment_type: String,
    pub previous_cost: String,
    pub new_cost: String,
    pub adjustment_amount: String,
    pub reason: String,
    pub approved_by: Option<String>,
    pub approved_at: Option<String>,
    pub status: String,
    pub created_by: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::CostAdjustment> for CostAdjustmentOutput {
    fn from(v: stateset_core::CostAdjustment) -> Self {
        Self {
            id: v.id.to_string(),
            adjustment_number: v.adjustment_number,
            sku: v.sku,
            adjustment_type: v.adjustment_type.to_string(),
            previous_cost: v.previous_cost.to_string(),
            new_cost: v.new_cost.to_string(),
            adjustment_amount: v.adjustment_amount.to_string(),
            reason: v.reason,
            approved_by: v.approved_by,
            approved_at: v.approved_at.map(|d| d.to_rfc3339()),
            status: v.status.to_string(),
            created_by: v.created_by,
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CostRollupOutput {
    pub id: String,
    pub sku: String,
    pub bom_id: Option<String>,
    pub rollup_date: String,
    pub material_cost: String,
    pub labor_cost: String,
    pub overhead_cost: String,
    pub total_cost: String,
    pub previous_cost: String,
    pub cost_change: String,
    pub created_at: String,
}

impl From<stateset_core::CostRollup> for CostRollupOutput {
    fn from(v: stateset_core::CostRollup) -> Self {
        Self {
            id: v.id.to_string(),
            sku: v.sku,
            bom_id: v.bom_id.map(|id| id.to_string()),
            rollup_date: v.rollup_date.to_rfc3339(),
            material_cost: v.material_cost.to_string(),
            labor_cost: v.labor_cost.to_string(),
            overhead_cost: v.overhead_cost.to_string(),
            total_cost: v.total_cost.to_string(),
            previous_cost: v.previous_cost.to_string(),
            cost_change: v.cost_change.to_string(),
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct InventoryValuationOutput {
    pub total_quantity: String,
    pub total_value: String,
    pub average_unit_cost: String,
    #[napi(ts_type = "CostMethod")]
    pub valuation_method: String,
    pub as_of_date: String,
}

impl From<stateset_core::InventoryValuation> for InventoryValuationOutput {
    fn from(v: stateset_core::InventoryValuation) -> Self {
        Self {
            total_quantity: v.total_quantity.to_string(),
            total_value: v.total_value.to_string(),
            average_unit_cost: v.average_unit_cost.to_string(),
            valuation_method: format!("{:?}", v.valuation_method),
            as_of_date: v.as_of_date.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct SkuCostSummaryOutput {
    pub sku: String,
    pub quantity_on_hand: String,
    pub standard_cost: String,
    pub average_cost: String,
    pub total_value: String,
    pub variance_ytd: String,
}

impl From<stateset_core::SkuCostSummary> for SkuCostSummaryOutput {
    fn from(v: stateset_core::SkuCostSummary) -> Self {
        Self {
            sku: v.sku,
            quantity_on_hand: v.quantity_on_hand.to_string(),
            standard_cost: v.standard_cost.to_string(),
            average_cost: v.average_cost.to_string(),
            total_value: v.total_value.to_string(),
            variance_ytd: v.variance_ytd.to_string(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CogsRowOutput {
    pub sku: String,
    pub quantity: String,
    pub revenue: String,
    pub cogs: String,
    pub gross_margin: String,
}

impl From<stateset_core::CogsRow> for CogsRowOutput {
    fn from(v: stateset_core::CogsRow) -> Self {
        Self {
            sku: v.sku,
            quantity: v.quantity.to_string(),
            revenue: v.revenue.to_string(),
            cogs: v.cogs.to_string(),
            gross_margin: v.gross_margin.to_string(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct TransactionCogsReportOutput {
    pub from: String,
    pub to: String,
    pub rows: Vec<CogsRowOutput>,
    pub total_revenue: String,
    pub total_cogs: String,
    pub gross_margin: String,
    pub gross_margin_pct: String,
}

impl From<stateset_core::TransactionCogsReport> for TransactionCogsReportOutput {
    fn from(v: stateset_core::TransactionCogsReport) -> Self {
        Self {
            from: v.from.to_string(),
            to: v.to.to_string(),
            rows: v.rows.into_iter().map(Into::into).collect(),
            total_revenue: v.total_revenue.to_string(),
            total_cogs: v.total_cogs.to_string(),
            gross_margin: v.gross_margin.to_string(),
            gross_margin_pct: v.gross_margin_pct.to_string(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ZeroCostLineOutput {
    pub sku: String,
}

impl From<stateset_core::ZeroCostLine> for ZeroCostLineOutput {
    fn from(v: stateset_core::ZeroCostLine) -> Self {
        Self { sku: v.sku }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct ZeroValuationItemOutput {
    pub sku: String,
    pub quantity: String,
}

impl From<stateset_core::ZeroValuationItem> for ZeroValuationItemOutput {
    fn from(v: stateset_core::ZeroValuationItem) -> Self {
        Self { sku: v.sku, quantity: v.quantity.to_string() }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CloseBooksReportOutput {
    pub zero_cost_lines: Vec<ZeroCostLineOutput>,
    pub zero_valuation_items: Vec<ZeroValuationItemOutput>,
    pub zero_cost_count: i64,
    pub zero_valuation_count: i64,
    pub is_ready: bool,
}

impl From<stateset_core::CloseBooksReport> for CloseBooksReportOutput {
    fn from(v: stateset_core::CloseBooksReport) -> Self {
        Self {
            zero_cost_lines: v.zero_cost_lines.into_iter().map(Into::into).collect(),
            zero_valuation_items: v.zero_valuation_items.into_iter().map(Into::into).collect(),
            zero_cost_count: i64::try_from(v.zero_cost_count).unwrap_or(i64::MAX),
            zero_valuation_count: i64::try_from(v.zero_valuation_count).unwrap_or(i64::MAX),
            is_ready: v.is_ready,
        }
    }
}
