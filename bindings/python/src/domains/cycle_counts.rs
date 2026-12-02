#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Cycle Counts  (quantities cross as exact decimal strings)
// ============================================================================

/// Input for an expected cycle count line.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CycleCountLineInput {
    #[pyo3(get, set)]
    pub(crate) sku: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) expected_quantity: String,
    #[pyo3(get, set)]
    pub(crate) lot_id: Option<String>,
}

#[pymethods]
impl CycleCountLineInput {
    #[new]
    #[pyo3(signature = (sku, expected_quantity, lot_id=None))]
    fn new(sku: String, expected_quantity: String, lot_id: Option<String>) -> Self {
        Self { sku, expected_quantity, lot_id }
    }
}

/// Input for recording a physical count against a line.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct RecordCycleCountLineInput {
    #[pyo3(get, set)]
    pub(crate) sku: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) counted_quantity: String,
    #[pyo3(get, set)]
    pub(crate) lot_id: Option<String>,
}

#[pymethods]
impl RecordCycleCountLineInput {
    #[new]
    #[pyo3(signature = (sku, counted_quantity, lot_id=None))]
    fn new(sku: String, counted_quantity: String, lot_id: Option<String>) -> Self {
        Self { sku, counted_quantity, lot_id }
    }
}

/// One line of a cycle count. Quantities are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CycleCountLine {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) cycle_count_id: String,
    #[pyo3(get)]
    pub(crate) sku: String,
    #[pyo3(get)]
    pub(crate) lot_id: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) expected_quantity: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) counted_quantity: Option<String>,
    /// Exact decimal string: counted_quantity - expected_quantity
    #[pyo3(get)]
    pub(crate) variance: Option<String>,
}

impl From<stateset_core::CycleCountLine> for CycleCountLine {
    fn from(l: stateset_core::CycleCountLine) -> Self {
        Self {
            id: l.id.to_string(),
            cycle_count_id: l.cycle_count_id.to_string(),
            sku: l.sku,
            lot_id: l.lot_id.map(|id| id.to_string()),
            expected_quantity: l.expected_quantity.to_string(),
            counted_quantity: l.counted_quantity.map(|d| d.to_string()),
            variance: l.variance.map(|d| d.to_string()),
        }
    }
}

/// A cycle count with its lines.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CycleCount {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) warehouse_id: i32,
    #[pyo3(get)]
    pub(crate) location_id: Option<i32>,
    /// draft, in_progress, completed, cancelled
    #[pyo3(get)]
    pub(crate) status: String,
    /// RFC 3339 timestamp
    #[pyo3(get)]
    pub(crate) scheduled_date: Option<String>,
    #[pyo3(get)]
    pub(crate) counted_by: Option<String>,
    #[pyo3(get)]
    pub(crate) lines: Vec<CycleCountLine>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
    #[pyo3(get)]
    pub(crate) completed_at: Option<String>,
}

impl From<stateset_core::CycleCount> for CycleCount {
    fn from(c: stateset_core::CycleCount) -> Self {
        Self {
            id: c.id.to_string(),
            warehouse_id: c.warehouse_id,
            location_id: c.location_id,
            status: format!("{}", c.status),
            scheduled_date: c.scheduled_date.map(|d| d.to_rfc3339()),
            counted_by: c.counted_by,
            lines: c.lines.into_iter().map(Into::into).collect(),
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
            completed_at: c.completed_at.map(|d| d.to_rfc3339()),
        }
    }
}

/// Cycle count operations. Quantities are exchanged as exact decimal
/// strings; enums as snake_case strings; timestamps as RFC 3339 strings.
#[pyclass]
pub struct CycleCounts {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl CycleCounts {
    /// Create a cycle count (draft) with its expected lines.
    #[pyo3(signature = (warehouse_id, lines, location_id=None, scheduled_date=None, counted_by=None))]
    fn create(
        &self,
        warehouse_id: i32,
        lines: Vec<CycleCountLineInput>,
        location_id: Option<i32>,
        scheduled_date: Option<String>,
        counted_by: Option<String>,
    ) -> PyResult<CycleCount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let scheduled_date = match scheduled_date.as_deref() {
            Some(s) => Some(
                chrono::DateTime::parse_from_rfc3339(s)
                    .map_err(|_| {
                        PyValueError::new_err("Invalid scheduled_date RFC 3339 timestamp")
                    })?
                    .with_timezone(&chrono::Utc),
            ),
            None => None,
        };
        let lines = lines
            .into_iter()
            .map(|l| -> PyResult<stateset_core::CreateCycleCountLine> {
                Ok(stateset_core::CreateCycleCountLine {
                    sku: l.sku,
                    lot_id: parse_optional_uuid_py(l.lot_id, "lot_id")?,
                    expected_quantity: parse_decimal_py(&l.expected_quantity, "expected_quantity")?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let count = commerce
            .warehouse()
            .create_cycle_count(stateset_core::CreateCycleCount {
                warehouse_id,
                location_id,
                scheduled_date,
                counted_by,
                lines,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create cycle count: {}", e)))?;
        Ok(count.into())
    }

    /// Get a cycle count (with lines) by ID.
    fn get(&self, id: String) -> PyResult<Option<CycleCount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let count = commerce
            .warehouse()
            .get_cycle_count(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get cycle count: {}", e)))?;
        Ok(count.map(Into::into))
    }

    /// List cycle counts matching the filter.
    #[pyo3(signature = (warehouse_id=None, location_id=None, status=None, limit=None, offset=None))]
    fn list(
        &self,
        warehouse_id: Option<i32>,
        location_id: Option<i32>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CycleCount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let status = status
            .map(|s| {
                s.parse::<stateset_core::CycleCountStatus>()
                    .map_err(|_| PyValueError::new_err("Invalid cycle count status"))
            })
            .transpose()?;
        let counts = commerce
            .warehouse()
            .list_cycle_counts(stateset_core::CycleCountFilter {
                warehouse_id,
                location_id,
                status,
                limit,
                offset,
                after_cursor: None,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list cycle counts: {}", e)))?;
        Ok(counts.into_iter().map(Into::into).collect())
    }

    /// Start a draft cycle count (draft -> in_progress).
    fn start(&self, id: String) -> PyResult<CycleCount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let count = commerce
            .warehouse()
            .start_cycle_count(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to start cycle count: {}", e)))?;
        Ok(count.into())
    }

    /// Record physical counts against an in-progress cycle count.
    fn record_counts(
        &self,
        id: String,
        counts: Vec<RecordCycleCountLineInput>,
    ) -> PyResult<CycleCount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let counts = counts
            .into_iter()
            .map(|c| -> PyResult<stateset_core::RecordCycleCountLine> {
                Ok(stateset_core::RecordCycleCountLine {
                    sku: c.sku,
                    lot_id: parse_optional_uuid_py(c.lot_id, "lot_id")?,
                    counted_quantity: parse_decimal_py(&c.counted_quantity, "counted_quantity")?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let count = commerce.warehouse().record_cycle_counts(uuid, counts).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to record cycle counts: {}", e))
        })?;
        Ok(count.into())
    }

    /// Complete an in-progress cycle count, applying variance adjustments.
    fn complete(&self, id: String) -> PyResult<CycleCount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let count = commerce.warehouse().complete_cycle_count(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to complete cycle count: {}", e))
        })?;
        Ok(count.into())
    }

    /// Cancel a draft or in-progress cycle count. No adjustments are applied.
    fn cancel(&self, id: String) -> PyResult<CycleCount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let count = commerce
            .warehouse()
            .cancel_cycle_count(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel cycle count: {}", e)))?;
        Ok(count.into())
    }
}
