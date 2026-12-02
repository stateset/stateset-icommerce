#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Backorder Management Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Backorder {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) backorder_number: String,
    #[pyo3(get)]
    pub(crate) order_id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity_ordered: f64,
    #[pyo3(get)]
    pub(crate) quantity_fulfilled: f64,
    #[pyo3(get)]
    pub(crate) quantity_remaining: f64,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) priority: String,
}

impl TryFrom<stateset_core::Backorder> for Backorder {
    type Error = PyErr;

    fn try_from(b: stateset_core::Backorder) -> PyResult<Self> {
        Ok(Self {
            id: b.id.to_string(),
            backorder_number: b.backorder_number,
            order_id: b.order_id.to_string(),
            customer_id: b.customer_id.to_string(),
            sku: b.sku,
            quantity_ordered: to_f64_result(b.quantity_ordered, "backorder quantity ordered")?,
            quantity_fulfilled: to_f64_result(
                b.quantity_fulfilled,
                "backorder quantity fulfilled",
            )?,
            quantity_remaining: to_f64_result(
                b.quantity_remaining,
                "backorder quantity remaining",
            )?,
            status: format!("{:?}", b.status),
            priority: format!("{:?}", b.priority),
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BackorderSummary {
    #[pyo3(get)]
    pub(crate) total_backorders: i32,
    #[pyo3(get)]
    pub(crate) total_quantity: f64,
    #[pyo3(get)]
    pub(crate) total_quantity_exact: String,
    #[pyo3(get)]
    pub(crate) critical_count: i32,
    #[pyo3(get)]
    pub(crate) overdue_count: i32,
}

impl TryFrom<stateset_core::BackorderSummary> for BackorderSummary {
    type Error = PyErr;

    fn try_from(s: stateset_core::BackorderSummary) -> PyResult<Self> {
        let total_quantity_exact = s.total_quantity.to_string();
        Ok(Self {
            total_backorders: s.total_backorders,
            total_quantity: to_f64_result(s.total_quantity, "backorder total quantity")?,
            total_quantity_exact,
            critical_count: s.critical_count,
            overdue_count: s.overdue_count,
        })
    }
}

// ============================================================================
// Backorder Management API
// ============================================================================

#[pyclass]
pub struct BackorderApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl BackorderApi {
    #[pyo3(signature = (order_id, customer_id, sku, quantity, priority=None))]
    fn create_backorder(
        &self,
        order_id: String,
        customer_id: String,
        sku: String,
        quantity: f64,
        priority: Option<String>,
    ) -> PyResult<Backorder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_uuid = order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let cust_uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let prio = priority
            .as_deref()
            .map(|p| match p.to_lowercase().as_str() {
                "low" => Ok(stateset_core::BackorderPriority::Low),
                "normal" => Ok(stateset_core::BackorderPriority::Normal),
                "high" => Ok(stateset_core::BackorderPriority::High),
                "critical" => Ok(stateset_core::BackorderPriority::Critical),
                other => {
                    Err(unknown_variant("priority", other, &["low", "normal", "high", "critical"]))
                }
            })
            .transpose()?;
        let backorder = commerce
            .backorder()
            .create_backorder(stateset_core::CreateBackorder {
                order_id: ord_uuid,
                customer_id: cust_uuid,
                sku,
                quantity: decimal_from_f64(quantity, "quantity")?,
                priority: prio,
                order_line_id: None,
                expected_date: None,
                promised_date: None,
                source_location_id: None,
                notes: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(backorder)
    }

    fn get_backorder(&self, id: String) -> PyResult<Option<Backorder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let backorder = commerce
            .backorder()
            .get_backorder(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(backorder)
    }

    fn list_backorders(&self) -> PyResult<Vec<Backorder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let backorders = commerce
            .backorder()
            .list_backorders(Default::default())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(backorders)
    }

    fn fulfill_backorder(&self, id: String, quantity: f64) -> PyResult<Backorder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let backorder = commerce
            .backorder()
            .fulfill_backorder(stateset_core::FulfillBackorder {
                backorder_id: uuid,
                quantity: decimal_from_f64(quantity, "quantity")?,
                source_type: stateset_core::FulfillmentSourceType::Inventory,
                source_id: None,
                notes: None,
                fulfilled_by: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(backorder)
    }

    fn cancel_backorder(&self, id: String) -> PyResult<Backorder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let backorder = commerce
            .backorder()
            .cancel_backorder(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(backorder)
    }

    fn get_summary(&self) -> PyResult<BackorderSummary> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let summary = commerce
            .backorder()
            .get_summary()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(summary)
    }

    fn get_overdue_backorders(&self) -> PyResult<Vec<Backorder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let backorders = commerce
            .backorder()
            .get_overdue_backorders()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(backorders)
    }

    /// Get a backorder by its number.
    fn get_backorder_by_number(&self, number: String) -> PyResult<Option<Backorder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bo = commerce
            .backorder()
            .get_backorder_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(bo)
    }

    /// Update a backorder's priority, expected/promised dates, source location, or notes.
    #[pyo3(signature = (id, priority=None, expected_date=None, promised_date=None, source_location_id=None, notes=None))]
    fn update_backorder(
        &self,
        id: String,
        priority: Option<String>,
        expected_date: Option<String>,
        promised_date: Option<String>,
        source_location_id: Option<i32>,
        notes: Option<String>,
    ) -> PyResult<Backorder> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let prio = priority
            .as_deref()
            .map(|p| match p.to_lowercase().as_str() {
                "low" => Ok(stateset_core::BackorderPriority::Low),
                "normal" => Ok(stateset_core::BackorderPriority::Normal),
                "high" => Ok(stateset_core::BackorderPriority::High),
                "critical" => Ok(stateset_core::BackorderPriority::Critical),
                other => {
                    Err(unknown_variant("priority", other, &["low", "normal", "high", "critical"]))
                }
            })
            .transpose()?;
        let bo = commerce
            .backorder()
            .update_backorder(
                uuid,
                stateset_core::UpdateBackorder {
                    priority: prio,
                    expected_date: parse_optional_datetime(
                        expected_date.as_deref(),
                        "expected_date",
                    )?,
                    promised_date: parse_optional_datetime(
                        promised_date.as_deref(),
                        "promised_date",
                    )?,
                    source_location_id,
                    notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(bo)
    }

    /// List backorders for a specific order.
    fn get_backorders_for_order(&self, order_id: String) -> PyResult<Vec<Backorder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let list = commerce
            .backorder()
            .get_backorders_for_order(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(list)
    }

    /// List backorders for a specific customer.
    fn get_backorders_for_customer(&self, customer_id: String) -> PyResult<Vec<Backorder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let list = commerce
            .backorder()
            .get_backorders_for_customer(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(list)
    }

    /// List backorders for a SKU.
    fn get_backorders_for_sku(&self, sku: String) -> PyResult<Vec<Backorder>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let list = commerce
            .backorder()
            .get_backorders_for_sku(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(list)
    }

    /// Get fulfillment history for a backorder.
    fn get_fulfillment_history(&self, backorder_id: String) -> PyResult<Vec<BackorderFulfillment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            backorder_id.parse().map_err(|_| PyValueError::new_err("Invalid backorder UUID"))?;
        let history = commerce
            .backorder()
            .get_fulfillment_history(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(history)
    }

    /// Allocate stock to a backorder.
    #[pyo3(signature = (backorder_id, quantity, location_id=None, lot_id=None, expires_at=None))]
    fn allocate_backorder(
        &self,
        backorder_id: String,
        quantity: f64,
        location_id: Option<i32>,
        lot_id: Option<String>,
        expires_at: Option<String>,
    ) -> PyResult<BackorderAllocation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            backorder_id.parse().map_err(|_| PyValueError::new_err("Invalid backorder UUID"))?;
        let alloc = commerce
            .backorder()
            .allocate_backorder(stateset_core::AllocateBackorder {
                backorder_id: uuid,
                quantity: decimal_from_f64(quantity, "quantity")?,
                location_id,
                lot_id: parse_optional_uuid(lot_id.as_deref(), "lot_id")?,
                expires_at: parse_optional_datetime(expires_at.as_deref(), "expires_at")?,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(alloc)
    }

    /// Get active allocations for a backorder.
    fn get_allocations(&self, backorder_id: String) -> PyResult<Vec<BackorderAllocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            backorder_id.parse().map_err(|_| PyValueError::new_err("Invalid backorder UUID"))?;
        let allocs = commerce
            .backorder()
            .get_allocations(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(allocs)
    }

    /// Release a backorder allocation.
    fn release_allocation(&self, allocation_id: String) -> PyResult<BackorderAllocation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            allocation_id.parse().map_err(|_| PyValueError::new_err("Invalid allocation UUID"))?;
        let alloc = commerce
            .backorder()
            .release_allocation(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(alloc)
    }

    /// Confirm a backorder allocation.
    fn confirm_allocation(&self, allocation_id: String) -> PyResult<BackorderAllocation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            allocation_id.parse().map_err(|_| PyValueError::new_err("Invalid allocation UUID"))?;
        let alloc = commerce
            .backorder()
            .confirm_allocation(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(alloc)
    }

    /// Expire stale backorder allocations and return how many were expired.
    fn expire_allocations(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce
            .backorder()
            .expire_allocations()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Auto-allocate available inventory for a SKU across pending backorders.
    fn auto_allocate_inventory(&self, sku: String) -> PyResult<Vec<BackorderAllocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let allocs = commerce
            .backorder()
            .auto_allocate_inventory(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(allocs)
    }

    /// Get backorder summary statistics for a SKU.
    fn get_sku_summary(&self, sku: String) -> PyResult<Option<SkuBackorderSummary>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let summary = commerce
            .backorder()
            .get_sku_summary(&sku)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(summary)
    }

    /// Count pending backorders.
    fn count_pending(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .backorder()
            .count_pending()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(count as u32)
    }
}

/// Fulfillment history record for a backorder.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BackorderFulfillment {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) backorder_id: String,
    #[pyo3(get)]
    pub(crate) quantity: f64,
    #[pyo3(get)]
    pub(crate) quantity_exact: String,
    #[pyo3(get)]
    pub(crate) source_type: String,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) fulfilled_at: String,
    #[pyo3(get)]
    pub(crate) fulfilled_by: Option<String>,
}

impl TryFrom<stateset_core::BackorderFulfillment> for BackorderFulfillment {
    type Error = PyErr;

    fn try_from(f: stateset_core::BackorderFulfillment) -> PyResult<Self> {
        let quantity_exact = f.quantity.to_string();
        Ok(Self {
            id: f.id.to_string(),
            backorder_id: f.backorder_id.to_string(),
            quantity: to_f64_result(f.quantity, "backorder fulfillment quantity")?,
            quantity_exact,
            source_type: format!("{:?}", f.source_type),
            notes: f.notes,
            fulfilled_at: f.fulfilled_at.to_rfc3339(),
            fulfilled_by: f.fulfilled_by,
        })
    }
}

/// Reserved inventory allocation for a backorder.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BackorderAllocation {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) backorder_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) quantity: f64,
    #[pyo3(get)]
    pub(crate) quantity_exact: String,
    #[pyo3(get)]
    pub(crate) location_id: Option<i32>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) allocated_at: String,
    #[pyo3(get)]
    pub(crate) expires_at: Option<String>,
    #[pyo3(get)]
    pub(crate) reservation_id: Option<String>,
}

impl TryFrom<stateset_core::BackorderAllocation> for BackorderAllocation {
    type Error = PyErr;

    fn try_from(a: stateset_core::BackorderAllocation) -> PyResult<Self> {
        let quantity_exact = a.quantity.to_string();
        Ok(Self {
            id: a.id.to_string(),
            backorder_id: a.backorder_id.to_string(),
            sku: a.sku,
            quantity: to_f64_result(a.quantity, "allocation quantity")?,
            quantity_exact,
            location_id: a.location_id,
            status: format!("{:?}", a.status),
            allocated_at: a.allocated_at.to_rfc3339(),
            expires_at: a.expires_at.map(|d| d.to_rfc3339()),
            reservation_id: a.reservation_id.map(|id| id.to_string()),
        })
    }
}

/// Backorder summary statistics for a SKU.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SkuBackorderSummary {
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) total_quantity: f64,
    #[pyo3(get)]
    pub(crate) total_quantity_exact: String,
    #[pyo3(get)]
    pub(crate) backorder_count: i32,
    #[pyo3(get)]
    pub(crate) oldest_date: Option<String>,
    #[pyo3(get)]
    pub(crate) earliest_expected: Option<String>,
}

impl TryFrom<stateset_core::SkuBackorderSummary> for SkuBackorderSummary {
    type Error = PyErr;

    fn try_from(s: stateset_core::SkuBackorderSummary) -> PyResult<Self> {
        let total_quantity_exact = s.total_quantity.to_string();
        Ok(Self {
            sku: s.sku,
            total_quantity: to_f64_result(s.total_quantity, "sku backorder total_quantity")?,
            total_quantity_exact,
            backorder_count: s.backorder_count,
            oldest_date: s.oldest_date.map(|d| d.to_rfc3339()),
            earliest_expected: s.earliest_expected.map(|d| d.to_rfc3339()),
        })
    }
}
