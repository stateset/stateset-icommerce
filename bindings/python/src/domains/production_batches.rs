#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Production Batches  (grouping manufacturing work orders)
// ============================================================================

/// A batch grouping multiple work orders for coordinated production.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ProductionBatch {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    /// planned, in_progress, completed, cancelled
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) vendor_id: Option<String>,
    #[pyo3(get)]
    pub(crate) work_order_ids: Vec<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) scheduled_start: Option<String>,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) scheduled_end: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::ProductionBatch> for ProductionBatch {
    fn from(b: stateset_core::ProductionBatch) -> Self {
        Self {
            id: b.id.to_string(),
            name: b.name,
            status: format!("{}", b.status),
            vendor_id: b.vendor_id.map(|id| id.to_string()),
            work_order_ids: b.work_order_ids.iter().map(ToString::to_string).collect(),
            notes: b.notes,
            scheduled_start: b.scheduled_start.map(|d| d.to_rfc3339()),
            scheduled_end: b.scheduled_end.map(|d| d.to_rfc3339()),
            created_at: b.created_at.to_rfc3339(),
            updated_at: b.updated_at.to_rfc3339(),
        }
    }
}

/// Production batch operations. Timestamps are RFC 3339 strings, enums
/// snake_case strings.
#[pyclass]
pub struct ProductionBatches {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl ProductionBatches {
    /// Whether the production-batches backend is available on this engine
    /// build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.production_batches().is_supported())
    }

    /// Create a production batch.
    #[pyo3(signature = (name, vendor_id=None, work_order_ids=None, notes=None, scheduled_start=None, scheduled_end=None))]
    fn create(
        &self,
        name: String,
        vendor_id: Option<String>,
        work_order_ids: Option<Vec<String>>,
        notes: Option<String>,
        scheduled_start: Option<String>,
        scheduled_end: Option<String>,
    ) -> PyResult<ProductionBatch> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let work_order_ids = work_order_ids
            .unwrap_or_default()
            .into_iter()
            .map(|s| parse_uuid_str_py(&s, "work_order"))
            .collect::<PyResult<Vec<_>>>()?;
        let batch = commerce
            .production_batches()
            .create(stateset_core::CreateProductionBatch {
                name,
                vendor_id: parse_optional_uuid_py(vendor_id, "vendor_id")?,
                work_order_ids,
                notes,
                scheduled_start: parse_rfc3339_opt_py(scheduled_start, "scheduled_start")?,
                scheduled_end: parse_rfc3339_opt_py(scheduled_end, "scheduled_end")?,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create production batch: {}", e))
            })?;
        Ok(batch.into())
    }

    /// Get a production batch by ID.
    fn get(&self, id: String) -> PyResult<Option<ProductionBatch>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "production batch")?;
        let batch = commerce.production_batches().get(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get production batch: {}", e))
        })?;
        Ok(batch.map(Into::into))
    }

    /// Update a production batch (partial). `status` is planned, in_progress,
    /// completed, or cancelled.
    #[pyo3(signature = (id, name=None, vendor_id=None, status=None, notes=None, scheduled_start=None, scheduled_end=None))]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        vendor_id: Option<String>,
        status: Option<String>,
        notes: Option<String>,
        scheduled_start: Option<String>,
        scheduled_end: Option<String>,
    ) -> PyResult<ProductionBatch> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "production batch")?;
        let status = status
            .map(|s| {
                s.parse::<stateset_core::ProductionBatchStatus>()
                    .map_err(|_| PyValueError::new_err("Invalid production batch status"))
            })
            .transpose()?;
        let batch = commerce
            .production_batches()
            .update(
                uuid.into(),
                stateset_core::UpdateProductionBatch {
                    name,
                    vendor_id: parse_optional_uuid_py(vendor_id, "vendor_id")?,
                    status,
                    notes,
                    scheduled_start: parse_rfc3339_opt_py(scheduled_start, "scheduled_start")?,
                    scheduled_end: parse_rfc3339_opt_py(scheduled_end, "scheduled_end")?,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update production batch: {}", e))
            })?;
        Ok(batch.into())
    }

    /// List production batches matching the filter.
    #[pyo3(signature = (status=None, vendor_id=None, limit=None, offset=None))]
    fn list(
        &self,
        status: Option<String>,
        vendor_id: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<ProductionBatch>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::ProductionBatchFilter {
            status: status
                .map(|s| {
                    s.parse::<stateset_core::ProductionBatchStatus>()
                        .map_err(|_| PyValueError::new_err("Invalid production batch status"))
                })
                .transpose()?,
            vendor_id: parse_optional_uuid_py(vendor_id, "vendor_id")?,
            limit,
            offset,
        };
        let batches = commerce.production_batches().list(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list production batches: {}", e))
        })?;
        Ok(batches.into_iter().map(Into::into).collect())
    }

    /// Delete a production batch.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "production batch")?;
        commerce.production_batches().delete(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete production batch: {}", e))
        })?;
        Ok(())
    }

    /// Link work orders to a batch.
    fn add_work_orders(
        &self,
        id: String,
        work_order_ids: Vec<String>,
    ) -> PyResult<ProductionBatch> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "production batch")?;
        let work_order_ids = work_order_ids
            .into_iter()
            .map(|s| parse_uuid_str_py(&s, "work_order"))
            .collect::<PyResult<Vec<_>>>()?;
        let batch = commerce
            .production_batches()
            .add_work_orders(uuid.into(), work_order_ids)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to add work orders: {}", e)))?;
        Ok(batch.into())
    }

    /// Remove a work order from a batch.
    fn remove_work_order(&self, id: String, work_order_id: String) -> PyResult<ProductionBatch> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "production batch")?;
        let work_order_uuid = parse_uuid_str_py(&work_order_id, "work_order")?;
        let batch =
            commerce.production_batches().remove_work_order(uuid.into(), work_order_uuid).map_err(
                |e| PyRuntimeError::new_err(format!("Failed to remove work order: {}", e)),
            )?;
        Ok(batch.into())
    }
}
