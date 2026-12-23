#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Cost Accounting Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ItemCost {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) standard_cost: f64,
    #[pyo3(get)]
    pub(crate) standard_cost_exact: String,
    #[pyo3(get)]
    pub(crate) average_cost: f64,
    #[pyo3(get)]
    pub(crate) average_cost_exact: String,
    #[pyo3(get)]
    pub(crate) last_cost: f64,
    #[pyo3(get)]
    pub(crate) last_cost_exact: String,
    #[pyo3(get)]
    pub(crate) material_cost: f64,
    #[pyo3(get)]
    pub(crate) material_cost_exact: String,
    #[pyo3(get)]
    pub(crate) labor_cost: f64,
    #[pyo3(get)]
    pub(crate) labor_cost_exact: String,
    #[pyo3(get)]
    pub(crate) overhead_cost: f64,
    #[pyo3(get)]
    pub(crate) overhead_cost_exact: String,
}

impl TryFrom<stateset_core::ItemCost> for ItemCost {
    type Error = PyErr;

    fn try_from(c: stateset_core::ItemCost) -> PyResult<Self> {
        let standard_cost_exact = c.standard_cost.to_string();
        let average_cost_exact = c.average_cost.to_string();
        let last_cost_exact = c.last_cost.to_string();
        let material_cost_exact = c.material_cost.to_string();
        let labor_cost_exact = c.labor_cost.to_string();
        let overhead_cost_exact = c.overhead_cost.to_string();
        Ok(Self {
            sku: c.sku,
            standard_cost: to_f64_result(c.standard_cost, "standard cost")?,
            standard_cost_exact,
            average_cost: to_f64_result(c.average_cost, "average cost")?,
            average_cost_exact,
            last_cost: to_f64_result(c.last_cost, "last cost")?,
            last_cost_exact,
            material_cost: to_f64_result(c.material_cost, "material cost")?,
            material_cost_exact,
            labor_cost: to_f64_result(c.labor_cost, "labor cost")?,
            labor_cost_exact,
            overhead_cost: to_f64_result(c.overhead_cost, "overhead cost")?,
            overhead_cost_exact,
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InventoryValuation {
    #[pyo3(get)]
    pub(crate) total_value: f64,
    #[pyo3(get)]
    pub(crate) total_value_exact: String,
    #[pyo3(get)]
    pub(crate) total_quantity: f64,
    #[pyo3(get)]
    pub(crate) total_quantity_exact: String,
    #[pyo3(get)]
    pub(crate) average_unit_cost: f64,
    #[pyo3(get)]
    pub(crate) average_unit_cost_exact: String,
}

impl TryFrom<stateset_core::InventoryValuation> for InventoryValuation {
    type Error = PyErr;

    fn try_from(v: stateset_core::InventoryValuation) -> PyResult<Self> {
        let total_value_exact = v.total_value.to_string();
        let total_quantity_exact = v.total_quantity.to_string();
        let average_unit_cost_exact = v.average_unit_cost.to_string();
        Ok(Self {
            total_value: to_f64_result(v.total_value, "total value")?,
            total_value_exact,
            total_quantity: to_f64_result(v.total_quantity, "total quantity")?,
            total_quantity_exact,
            average_unit_cost: to_f64_result(v.average_unit_cost, "average unit cost")?,
            average_unit_cost_exact,
        })
    }
}

// ============================================================================
// Cost Accounting API
// ============================================================================

#[pyclass]
pub struct CostAccountingApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl CostAccountingApi {
    fn get_item_cost(&self, sku: String) -> PyResult<Option<ItemCost>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cost = commerce
            .cost_accounting()
            .get_item_cost(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(cost)
    }

    #[pyo3(signature = (sku, standard_cost=None, material_cost=None, labor_cost=None, overhead_cost=None))]
    fn set_item_cost(
        &self,
        sku: String,
        standard_cost: Option<&Bound<'_, PyAny>>,
        material_cost: Option<&Bound<'_, PyAny>>,
        labor_cost: Option<&Bound<'_, PyAny>>,
        overhead_cost: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<ItemCost> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cost = commerce
            .cost_accounting()
            .set_item_cost(stateset_core::SetItemCost {
                sku,
                standard_cost: parse_optional_decimal_any(standard_cost, "standard_cost")?,
                material_cost: parse_optional_decimal_any(material_cost, "material_cost")?,
                labor_cost: parse_optional_decimal_any(labor_cost, "labor_cost")?,
                overhead_cost: parse_optional_decimal_any(overhead_cost, "overhead_cost")?,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(cost)
    }

    fn update_average_cost(
        &self,
        sku: String,
        quantity: &Bound<'_, PyAny>,
        unit_cost: &Bound<'_, PyAny>,
    ) -> PyResult<ItemCost> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cost = commerce
            .cost_accounting()
            .update_average_cost(
                &sku,
                parse_decimal_any(quantity, "quantity")?,
                parse_decimal_any(unit_cost, "unit_cost")?,
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(cost)
    }

    #[pyo3(signature = (cost_method=None))]
    fn get_inventory_valuation(&self, cost_method: Option<String>) -> PyResult<InventoryValuation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let method = cost_method
            .as_deref()
            .map(|m| match m.to_lowercase().as_str() {
                "standard" => Ok(stateset_core::CostMethod::Standard),
                "average" => Ok(stateset_core::CostMethod::Average),
                "fifo" => Ok(stateset_core::CostMethod::Fifo),
                "lifo" => Ok(stateset_core::CostMethod::Lifo),
                other => Err(unknown_variant(
                    "cost_method",
                    other,
                    &["standard", "average", "fifo", "lifo"],
                )),
            })
            .transpose()?
            .unwrap_or(stateset_core::CostMethod::Average);
        let valuation = commerce
            .cost_accounting()
            .get_inventory_valuation(method)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(valuation)
    }

    fn get_total_inventory_value(&self) -> PyResult<f64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let value = commerce
            .cost_accounting()
            .get_total_inventory_value()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        to_f64_result(value, "inventory value")
    }

    #[pyo3(signature = (sku=None, cost_method=None, limit=None, offset=None))]
    fn list_item_costs(
        &self,
        sku: Option<String>,
        cost_method: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<ItemCost>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let method = cost_method
            .as_deref()
            .map(|m| match m.to_lowercase().as_str() {
                "standard" => Ok(stateset_core::CostMethod::Standard),
                "average" => Ok(stateset_core::CostMethod::Average),
                "fifo" => Ok(stateset_core::CostMethod::Fifo),
                "lifo" => Ok(stateset_core::CostMethod::Lifo),
                other => Err(unknown_variant(
                    "cost_method",
                    other,
                    &["standard", "average", "fifo", "lifo"],
                )),
            })
            .transpose()?;
        let costs = commerce
            .cost_accounting()
            .list_item_costs(stateset_core::ItemCostFilter {
                sku,
                cost_method: method,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(costs)
    }

    /// Update the last recorded unit cost for a SKU (exact decimal string).
    fn update_last_cost(&self, sku: String, unit_cost: String) -> PyResult<ItemCost> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cost = commerce
            .cost_accounting()
            .update_last_cost(&sku, parse_decimal_py(&unit_cost, "unit_cost")?)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(cost)
    }

    /// Create a FIFO/LIFO inventory cost layer.
    #[pyo3(signature = (sku, quantity, unit_cost, source_type=None, source_id=None, lot_id=None, location_id=None))]
    fn create_cost_layer(
        &self,
        sku: String,
        quantity: String,
        unit_cost: String,
        source_type: Option<String>,
        source_id: Option<String>,
        lot_id: Option<String>,
        location_id: Option<i32>,
    ) -> PyResult<CostLayer> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_source = match source_type.as_deref() {
            Some(s) => s
                .trim()
                .parse::<stateset_core::CostLayerSource>()
                .map_err(|_| PyValueError::new_err(format!("Invalid source_type: {s}")))?,
            None => stateset_core::CostLayerSource::Purchase,
        };
        let layer = commerce
            .cost_accounting()
            .create_cost_layer(stateset_core::CreateCostLayer {
                sku,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                unit_cost: parse_decimal_py(&unit_cost, "unit_cost")?,
                source_type: parsed_source,
                source_id: parse_optional_uuid(source_id.as_deref(), "source_id")?,
                lot_id: parse_optional_uuid(lot_id.as_deref(), "lot_id")?,
                location_id,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(layer.into())
    }

    /// Get a cost layer by ID.
    fn get_cost_layer(&self, id: String) -> PyResult<Option<CostLayer>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "cost_layer")?;
        let layer = commerce
            .cost_accounting()
            .get_cost_layer(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(layer.map(Into::into))
    }

    /// List cost layers with optional filters.
    #[pyo3(signature = (sku=None, source_type=None, has_remaining=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_cost_layers(
        &self,
        sku: Option<String>,
        source_type: Option<String>,
        has_remaining: Option<bool>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CostLayer>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_source = source_type
            .as_deref()
            .map(|s| {
                s.trim()
                    .parse::<stateset_core::CostLayerSource>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid source_type: {s}")))
            })
            .transpose()?;
        let layers = commerce
            .cost_accounting()
            .list_cost_layers(stateset_core::CostLayerFilter {
                sku,
                source_type: parsed_source,
                has_remaining,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(layers.into_iter().map(Into::into).collect())
    }

    /// Issue inventory from cost layers in FIFO order.
    #[pyo3(signature = (sku, quantity, reference_type=None, reference_id=None, notes=None))]
    fn issue_fifo(
        &self,
        sku: String,
        quantity: String,
        reference_type: Option<String>,
        reference_id: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Vec<CostTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let txs = commerce
            .cost_accounting()
            .issue_fifo(stateset_core::IssueCostLayers {
                sku,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                reference_type,
                reference_id: parse_optional_uuid(reference_id.as_deref(), "reference_id")?,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    /// Issue inventory from cost layers in LIFO order.
    #[pyo3(signature = (sku, quantity, reference_type=None, reference_id=None, notes=None))]
    fn issue_lifo(
        &self,
        sku: String,
        quantity: String,
        reference_type: Option<String>,
        reference_id: Option<String>,
        notes: Option<String>,
    ) -> PyResult<Vec<CostTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let txs = commerce
            .cost_accounting()
            .issue_lifo(stateset_core::IssueCostLayers {
                sku,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                reference_type,
                reference_id: parse_optional_uuid(reference_id.as_deref(), "reference_id")?,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    /// Return exact decimal total remaining quantity across cost layers for a SKU.
    fn get_layers_remaining(&self, sku: String) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rem = commerce
            .cost_accounting()
            .get_layers_remaining(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(rem.to_string())
    }

    /// Record an inventory cost transaction.
    #[pyo3(signature = (sku, transaction_type, quantity, unit_cost, layer_id=None, reference_type=None, reference_id=None, notes=None))]
    #[allow(clippy::too_many_arguments)]
    fn record_cost_transaction(
        &self,
        sku: String,
        transaction_type: String,
        quantity: String,
        unit_cost: String,
        layer_id: Option<String>,
        reference_type: Option<String>,
        reference_id: Option<String>,
        notes: Option<String>,
    ) -> PyResult<CostTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let tx_type =
            transaction_type.trim().parse::<stateset_core::CostTransactionType>().map_err(
                |_| PyValueError::new_err(format!("Invalid transaction_type: {transaction_type}")),
            )?;
        let tx = commerce
            .cost_accounting()
            .record_cost_transaction(
                &sku,
                tx_type,
                parse_decimal_py(&quantity, "quantity")?,
                parse_decimal_py(&unit_cost, "unit_cost")?,
                parse_optional_uuid(layer_id.as_deref(), "layer_id")?,
                reference_type.as_deref(),
                parse_optional_uuid(reference_id.as_deref(), "reference_id")?,
                notes.as_deref(),
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(tx.into())
    }

    /// List cost transactions with optional filters.
    #[pyo3(signature = (sku=None, transaction_type=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_cost_transactions(
        &self,
        sku: Option<String>,
        transaction_type: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CostTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_type = transaction_type
            .as_deref()
            .map(|t| {
                t.trim()
                    .parse::<stateset_core::CostTransactionType>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid transaction_type: {t}")))
            })
            .transpose()?;
        let txs = commerce
            .cost_accounting()
            .list_cost_transactions(stateset_core::CostTransactionFilter {
                sku,
                transaction_type: parsed_type,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    /// Record a standard vs actual cost variance.
    #[pyo3(signature = (sku, variance_type, standard_cost, actual_cost, quantity, reference_type=None, reference_id=None, notes=None))]
    #[allow(clippy::too_many_arguments)]
    fn record_variance(
        &self,
        sku: String,
        variance_type: String,
        standard_cost: String,
        actual_cost: String,
        quantity: String,
        reference_type: Option<String>,
        reference_id: Option<String>,
        notes: Option<String>,
    ) -> PyResult<CostVariance> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let v_type = variance_type.trim().parse::<stateset_core::VarianceType>().map_err(|_| {
            PyValueError::new_err(format!("Invalid variance_type: {variance_type}"))
        })?;
        let var = commerce
            .cost_accounting()
            .record_variance(stateset_core::RecordCostVariance {
                sku,
                variance_type: v_type,
                standard_cost: parse_decimal_py(&standard_cost, "standard_cost")?,
                actual_cost: parse_decimal_py(&actual_cost, "actual_cost")?,
                quantity: parse_decimal_py(&quantity, "quantity")?,
                reference_type,
                reference_id: parse_optional_uuid(reference_id.as_deref(), "reference_id")?,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(var.into())
    }

    /// List recorded cost variances.
    #[pyo3(signature = (sku=None, variance_type=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_variances(
        &self,
        sku: Option<String>,
        variance_type: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CostVariance>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let v_type = variance_type
            .as_deref()
            .map(|v| {
                v.trim()
                    .parse::<stateset_core::VarianceType>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid variance_type: {v}")))
            })
            .transpose()?;
        let rows = commerce
            .cost_accounting()
            .list_variances(stateset_core::CostVarianceFilter {
                sku,
                variance_type: v_type,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// Summarize total cost variance across an RFC 3339 date range (exact decimal string).
    fn get_variance_summary(&self, from_date: String, to_date: String) -> PyResult<String> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let from_dt = parse_datetime_str(&from_date, "from_date")?;
        let to_dt = parse_datetime_str(&to_date, "to_date")?;
        let total = commerce
            .cost_accounting()
            .get_variance_summary(from_dt, to_dt)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(total.to_string())
    }

    /// Propose a cost adjustment for approval.
    #[pyo3(signature = (sku, adjustment_type, new_cost, reason, created_by=None))]
    fn create_adjustment(
        &self,
        sku: String,
        adjustment_type: String,
        new_cost: String,
        reason: String,
        created_by: Option<String>,
    ) -> PyResult<CostAdjustment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let adj_type =
            adjustment_type.trim().parse::<stateset_core::CostAdjustmentType>().map_err(|_| {
                PyValueError::new_err(format!("Invalid adjustment_type: {adjustment_type}"))
            })?;
        let adj = commerce
            .cost_accounting()
            .create_adjustment(stateset_core::CreateCostAdjustment {
                sku,
                adjustment_type: adj_type,
                new_cost: parse_decimal_py(&new_cost, "new_cost")?,
                reason,
                created_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(adj.into())
    }

    /// Get a cost adjustment by ID.
    fn get_adjustment(&self, id: String) -> PyResult<Option<CostAdjustment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "cost_adjustment")?;
        let adj = commerce
            .cost_accounting()
            .get_adjustment(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(adj.map(Into::into))
    }

    /// List cost adjustments with optional filters.
    #[pyo3(signature = (sku=None, status=None, adjustment_type=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_adjustments(
        &self,
        sku: Option<String>,
        status: Option<String>,
        adjustment_type: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CostAdjustment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.trim()
                    .parse::<stateset_core::CostAdjustmentStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid status: {s}")))
            })
            .transpose()?;
        let parsed_type = adjustment_type
            .as_deref()
            .map(|t| {
                t.trim()
                    .parse::<stateset_core::CostAdjustmentType>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid adjustment_type: {t}")))
            })
            .transpose()?;
        let rows = commerce
            .cost_accounting()
            .list_adjustments(stateset_core::CostAdjustmentFilter {
                sku,
                status: parsed_status,
                adjustment_type: parsed_type,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// Approve a pending cost adjustment.
    fn approve_adjustment(&self, id: String, approved_by: String) -> PyResult<CostAdjustment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "cost_adjustment")?;
        let adj = commerce
            .cost_accounting()
            .approve_adjustment(uuid, &approved_by)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(adj.into())
    }

    /// Apply an approved cost adjustment to item costs.
    fn apply_adjustment(&self, id: String) -> PyResult<CostAdjustment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "cost_adjustment")?;
        let adj = commerce
            .cost_accounting()
            .apply_adjustment(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(adj.into())
    }

    /// Reject a pending cost adjustment.
    fn reject_adjustment(&self, id: String) -> PyResult<CostAdjustment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "cost_adjustment")?;
        let adj = commerce
            .cost_accounting()
            .reject_adjustment(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(adj.into())
    }

    /// Calculate a BOM cost rollup for a SKU.
    #[pyo3(signature = (sku, bom_id=None))]
    fn calculate_rollup(&self, sku: String, bom_id: Option<String>) -> PyResult<CostRollup> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rollup = commerce
            .cost_accounting()
            .calculate_rollup(&sku, parse_optional_uuid(bom_id.as_deref(), "bom_id")?)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(rollup.into())
    }

    /// Get the latest cost rollup for a SKU.
    fn get_rollup(&self, sku: String) -> PyResult<Option<CostRollup>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let rollup = commerce
            .cost_accounting()
            .get_rollup(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(rollup.map(Into::into))
    }

    /// Get consolidated SKU cost and valuation summary.
    fn get_sku_cost_summary(&self, sku: String) -> PyResult<Option<SkuCostSummary>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let summary = commerce
            .cost_accounting()
            .get_sku_cost_summary(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(summary.map(Into::into))
    }

    /// Compute transaction COGS report across an ISO date window (`YYYY-MM-DD`).
    fn transaction_cogs(
        &self,
        from_date: String,
        to_date: String,
    ) -> PyResult<TransactionCogsReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let from = parse_iso_date_py(&from_date, "from_date")?;
        let to = parse_iso_date_py(&to_date, "to_date")?;
        let report = commerce
            .cost_accounting()
            .transaction_cogs(from, to)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(report.into())
    }

    /// Run pre-close costing sanity checks (zero-cost lines & zero-valuation stock).
    fn close_books_check(&self) -> PyResult<CloseBooksReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let report = commerce
            .cost_accounting()
            .close_books_check()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(report.into())
    }
}

/// Inventory FIFO/LIFO cost layer (exact decimal strings).
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CostLayer {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) layer_date: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) remaining_quantity: String,
    #[pyo3(get)]
    pub(crate) unit_cost: String,
    #[pyo3(get)]
    pub(crate) total_cost: String,
    #[pyo3(get)]
    pub(crate) source_type: String,
    #[pyo3(get)]
    pub(crate) source_id: Option<String>,
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    #[pyo3(get)]
    pub(crate) location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::CostLayer> for CostLayer {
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

/// Cost transaction audit entry.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CostTransaction {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) transaction_type: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) unit_cost: String,
    #[pyo3(get)]
    pub(crate) total_cost: String,
    #[pyo3(get)]
    pub(crate) layer_id: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_type: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::CostTransaction> for CostTransaction {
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

/// Standard vs actual cost variance record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CostVariance {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) variance_type: String,
    #[pyo3(get)]
    pub(crate) variance_date: String,
    #[pyo3(get)]
    pub(crate) standard_cost: String,
    #[pyo3(get)]
    pub(crate) actual_cost: String,
    #[pyo3(get)]
    pub(crate) variance_amount: String,
    #[pyo3(get)]
    pub(crate) variance_percent: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) total_variance: String,
    #[pyo3(get)]
    pub(crate) reference_type: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::CostVariance> for CostVariance {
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

/// Cost adjustment workflow record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CostAdjustment {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) adjustment_number: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) adjustment_type: String,
    #[pyo3(get)]
    pub(crate) previous_cost: String,
    #[pyo3(get)]
    pub(crate) new_cost: String,
    #[pyo3(get)]
    pub(crate) adjustment_amount: String,
    #[pyo3(get)]
    pub(crate) reason: String,
    #[pyo3(get)]
    pub(crate) approved_by: Option<String>,
    #[pyo3(get)]
    pub(crate) approved_at: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) created_by: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::CostAdjustment> for CostAdjustment {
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

/// BOM cost rollup result.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CostRollup {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) bom_id: Option<String>,
    #[pyo3(get)]
    pub(crate) rollup_date: String,
    #[pyo3(get)]
    pub(crate) material_cost: String,
    #[pyo3(get)]
    pub(crate) labor_cost: String,
    #[pyo3(get)]
    pub(crate) overhead_cost: String,
    #[pyo3(get)]
    pub(crate) total_cost: String,
    #[pyo3(get)]
    pub(crate) previous_cost: String,
    #[pyo3(get)]
    pub(crate) cost_change: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::CostRollup> for CostRollup {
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

/// Per-SKU inventory cost and variance summary.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SkuCostSummary {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity_on_hand: String,
    #[pyo3(get)]
    pub(crate) standard_cost: String,
    #[pyo3(get)]
    pub(crate) average_cost: String,
    #[pyo3(get)]
    pub(crate) total_value: String,
    #[pyo3(get)]
    pub(crate) variance_ytd: String,
}

impl From<stateset_core::SkuCostSummary> for SkuCostSummary {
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

/// Per-SKU COGS row inside a transaction COGS report.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CogsRow {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) revenue: String,
    #[pyo3(get)]
    pub(crate) cogs: String,
    #[pyo3(get)]
    pub(crate) gross_margin: String,
}

impl From<stateset_core::CogsRow> for CogsRow {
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

/// Transaction COGS and gross margin report across a date range.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TransactionCogsReport {
    #[pyo3(get)]
    pub(crate) from_date: String,
    #[pyo3(get)]
    pub(crate) to_date: String,
    #[pyo3(get)]
    pub(crate) rows: Vec<CogsRow>,
    #[pyo3(get)]
    pub(crate) total_revenue: String,
    #[pyo3(get)]
    pub(crate) total_cogs: String,
    #[pyo3(get)]
    pub(crate) gross_margin: String,
    #[pyo3(get)]
    pub(crate) gross_margin_pct: String,
}

impl From<stateset_core::TransactionCogsReport> for TransactionCogsReport {
    fn from(v: stateset_core::TransactionCogsReport) -> Self {
        Self {
            from_date: v.from.to_string(),
            to_date: v.to.to_string(),
            rows: v.rows.into_iter().map(Into::into).collect(),
            total_revenue: v.total_revenue.to_string(),
            total_cogs: v.total_cogs.to_string(),
            gross_margin: v.gross_margin.to_string(),
            gross_margin_pct: v.gross_margin_pct.to_string(),
        }
    }
}

/// SKU flagged with zero cost during close-books validation.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ZeroCostLine {
    #[pyo3(get)]
    pub(crate) sku: String,
}

impl From<stateset_core::ZeroCostLine> for ZeroCostLine {
    fn from(v: stateset_core::ZeroCostLine) -> Self {
        Self { sku: v.sku }
    }
}

/// Stocked SKU with zero valuation flagged during close-books validation.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ZeroValuationItem {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity: String,
}

impl From<stateset_core::ZeroValuationItem> for ZeroValuationItem {
    fn from(v: stateset_core::ZeroValuationItem) -> Self {
        Self { sku: v.sku, quantity: v.quantity.to_string() }
    }
}

/// Pre-close costing readiness report.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CloseBooksReport {
    #[pyo3(get)]
    pub(crate) zero_cost_lines: Vec<ZeroCostLine>,
    #[pyo3(get)]
    pub(crate) zero_valuation_items: Vec<ZeroValuationItem>,
    #[pyo3(get)]
    pub(crate) zero_cost_count: u64,
    #[pyo3(get)]
    pub(crate) zero_valuation_count: u64,
    #[pyo3(get)]
    pub(crate) is_ready: bool,
}

impl From<stateset_core::CloseBooksReport> for CloseBooksReport {
    fn from(v: stateset_core::CloseBooksReport) -> Self {
        Self {
            zero_cost_lines: v.zero_cost_lines.into_iter().map(Into::into).collect(),
            zero_valuation_items: v.zero_valuation_items.into_iter().map(Into::into).collect(),
            zero_cost_count: v.zero_cost_count,
            zero_valuation_count: v.zero_valuation_count,
            is_ready: v.is_ready,
        }
    }
}
