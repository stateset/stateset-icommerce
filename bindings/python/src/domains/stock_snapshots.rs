#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Stock Snapshots  (point-in-time inventory)
// ============================================================================

/// A line on a capture-stock-snapshot request. Quantities are exact decimal
/// strings.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CaptureStockLineInput {
    #[pyo3(get, set)]
    pub(crate) product_id: String,
    #[pyo3(get, set)]
    pub(crate) sku: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) quantity_on_hand: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) quantity_available: String,
    #[pyo3(get, set)]
    pub(crate) location: Option<String>,
}

#[pymethods]
impl CaptureStockLineInput {
    #[new]
    #[pyo3(signature = (product_id, sku, quantity_on_hand, quantity_available, location=None))]
    fn new(
        product_id: String,
        sku: String,
        quantity_on_hand: String,
        quantity_available: String,
        location: Option<String>,
    ) -> Self {
        Self { product_id, sku, quantity_on_hand, quantity_available, location }
    }
}

/// A single per-SKU line within a stock snapshot. Quantities are exact decimal
/// strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct StockSnapshotLine {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) stock_snapshot_id: String,
    #[pyo3(get)]
    pub(crate) product_id: Option<String>,
    #[pyo3(get)]
    pub(crate) sku: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) quantity_on_hand: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) quantity_available: String,
    #[pyo3(get)]
    pub(crate) location: Option<String>,
}

impl From<stateset_core::StockSnapshotLine> for StockSnapshotLine {
    fn from(l: stateset_core::StockSnapshotLine) -> Self {
        Self {
            id: l.id.to_string(),
            stock_snapshot_id: l.stock_snapshot_id.to_string(),
            product_id: l.product_id.map(|id| id.to_string()),
            sku: l.sku,
            quantity_on_hand: l.quantity_on_hand.to_string(),
            quantity_available: l.quantity_available.to_string(),
            location: l.location,
        }
    }
}

/// A point-in-time inventory snapshot. Quantities are exact decimal strings,
/// timestamps RFC3339.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct StockSnapshot {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) label: Option<String>,
    /// Number of distinct SKUs captured
    #[pyo3(get)]
    pub(crate) total_skus: u64,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) total_units: String,
    #[pyo3(get)]
    pub(crate) lines: Vec<StockSnapshotLine>,
    #[pyo3(get)]
    pub(crate) captured_at: String,
}

impl From<stateset_core::StockSnapshot> for StockSnapshot {
    fn from(s: stateset_core::StockSnapshot) -> Self {
        Self {
            id: s.id.to_string(),
            label: s.label,
            total_skus: s.total_skus,
            total_units: s.total_units.to_string(),
            lines: s.lines.into_iter().map(Into::into).collect(),
            captured_at: s.captured_at.to_rfc3339(),
        }
    }
}

/// An inventory aging bucket. Quantities and values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InventoryAgingBucket {
    #[pyo3(get)]
    pub(crate) label: String,
    #[pyo3(get)]
    pub(crate) min_days: i64,
    #[pyo3(get)]
    pub(crate) max_days: Option<i64>,
    #[pyo3(get)]
    pub(crate) quantity: String,
    #[pyo3(get)]
    pub(crate) value: String,
}

impl From<stateset_core::InventoryAgingBucket> for InventoryAgingBucket {
    fn from(b: stateset_core::InventoryAgingBucket) -> Self {
        Self {
            label: b.label,
            min_days: b.min_days,
            max_days: b.max_days,
            quantity: b.quantity.to_string(),
            value: b.value.to_string(),
        }
    }
}

/// Point-in-time inventory aging report.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct InventoryAgingReport {
    #[pyo3(get)]
    pub(crate) as_of: String,
    #[pyo3(get)]
    pub(crate) buckets: Vec<InventoryAgingBucket>,
    #[pyo3(get)]
    pub(crate) total_quantity: String,
    #[pyo3(get)]
    pub(crate) total_value: String,
}

impl From<stateset_core::InventoryAgingReport> for InventoryAgingReport {
    fn from(r: stateset_core::InventoryAgingReport) -> Self {
        Self {
            as_of: r.as_of.to_string(),
            buckets: r.buckets.into_iter().map(Into::into).collect(),
            total_quantity: r.total_quantity.to_string(),
            total_value: r.total_value.to_string(),
        }
    }
}

/// Stock snapshot operations.
#[pyclass]
pub struct StockSnapshots {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl StockSnapshots {
    /// Whether the stock-snapshots backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.stock_snapshots().is_supported())
    }

    /// Capture a new snapshot; totals are computed from the supplied lines.
    #[pyo3(signature = (lines=None, label=None))]
    fn capture(
        &self,
        lines: Option<Vec<CaptureStockLineInput>>,
        label: Option<String>,
    ) -> PyResult<StockSnapshot> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let lines = lines
            .unwrap_or_default()
            .into_iter()
            .map(|l| -> PyResult<stateset_core::CaptureStockLine> {
                Ok(stateset_core::CaptureStockLine {
                    product_id: parse_uuid_str_py(&l.product_id, "product_id")?.into(),
                    sku: l.sku,
                    quantity_on_hand: parse_decimal_py(&l.quantity_on_hand, "quantity_on_hand")?,
                    quantity_available: parse_decimal_py(
                        &l.quantity_available,
                        "quantity_available",
                    )?,
                    location: l.location,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let snapshot = commerce
            .stock_snapshots()
            .capture(stateset_core::CaptureStockSnapshot { label, lines })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to capture stock snapshot: {}", e))
            })?;
        Ok(snapshot.into())
    }

    /// Get a snapshot by ID.
    fn get(&self, id: String) -> PyResult<Option<StockSnapshot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "stock snapshot")?;
        let snapshot = commerce
            .stock_snapshots()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get stock snapshot: {}", e)))?;
        Ok(snapshot.map(Into::into))
    }

    /// Most recent snapshot, if any.
    fn latest(&self) -> PyResult<Option<StockSnapshot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let snapshot = commerce.stock_snapshots().latest().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get latest stock snapshot: {}", e))
        })?;
        Ok(snapshot.map(Into::into))
    }

    /// List snapshots, newest first.
    #[pyo3(signature = (limit=None, offset=None))]
    fn list(&self, limit: Option<u32>, offset: Option<u32>) -> PyResult<Vec<StockSnapshot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let snapshots = commerce
            .stock_snapshots()
            .list(stateset_core::StockSnapshotFilter { limit, offset })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list stock snapshots: {}", e))
            })?;
        Ok(snapshots.into_iter().map(Into::into).collect())
    }

    /// Delete a snapshot.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "stock snapshot")?;
        commerce
            .stock_snapshots()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete stock snapshot: {}", e)))
    }

    /// Compute inventory aging buckets as of an ISO `YYYY-MM-DD` date.
    fn inventory_aging(&self, as_of: String) -> PyResult<InventoryAgingReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let date = parse_iso_date_py(&as_of, "as_of")?;
        let report = commerce.stock_snapshots().inventory_aging(date).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to compute inventory aging: {}", e))
        })?;
        Ok(report.into())
    }
}
