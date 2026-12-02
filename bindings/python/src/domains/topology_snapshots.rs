#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Topology Snapshots
// ============================================================================

fn parse_health_grade_py(s: &str) -> PyResult<stateset_core::HealthGrade> {
    s.parse::<stateset_core::HealthGrade>()
        .map_err(|_| PyValueError::new_err(format!("Invalid health grade: {}", s)))
}

/// A captured operational topology snapshot.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TopologySnapshot {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) channels_total: u64,
    #[pyo3(get)]
    pub(crate) channels_active: u64,
    #[pyo3(get)]
    pub(crate) warehouses_total: u64,
    #[pyo3(get)]
    pub(crate) products_total: u64,
    #[pyo3(get)]
    pub(crate) open_orders: u64,
    /// Snake-case health grade: unknown, healthy, degraded, critical
    #[pyo3(get)]
    pub(crate) health: String,
    /// Free-form diagnostic signals as a JSON string
    #[pyo3(get)]
    pub(crate) signals: String,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) captured_at: String,
}

impl From<stateset_core::TopologySnapshot> for TopologySnapshot {
    fn from(s: stateset_core::TopologySnapshot) -> Self {
        Self {
            id: s.id.to_string(),
            channels_total: s.channels_total,
            channels_active: s.channels_active,
            warehouses_total: s.warehouses_total,
            products_total: s.products_total,
            open_orders: s.open_orders,
            health: s.health.to_string(),
            signals: serde_json::to_string(&s.signals).unwrap_or_else(|_| "null".to_string()),
            captured_at: s.captured_at.to_rfc3339(),
        }
    }
}

/// Operational topology snapshot operations. Counts cross as integers,
/// signals as a JSON string, enums as snake_case strings.
#[pyclass]
pub struct TopologySnapshots {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl TopologySnapshots {
    /// Whether the topology-snapshots backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.topology_snapshots().is_supported())
    }

    /// Capture a new snapshot; health is derived from the supplied metrics.
    ///
    /// `signals` is an optional JSON string of free-form diagnostics.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        channels_total,
        channels_active,
        warehouses_total,
        products_total,
        open_orders,
        signals=None,
    ))]
    fn capture(
        &self,
        channels_total: u64,
        channels_active: u64,
        warehouses_total: u64,
        products_total: u64,
        open_orders: u64,
        signals: Option<String>,
    ) -> PyResult<TopologySnapshot> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let signals = match signals {
            Some(s) => parse_json_value(&s, "signals")?,
            None => serde_json::Value::Null,
        };
        let snapshot = commerce
            .topology_snapshots()
            .capture(stateset_core::CaptureTopologySnapshot {
                channels_total,
                channels_active,
                warehouses_total,
                products_total,
                open_orders,
                signals,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to capture topology snapshot: {}", e))
            })?;
        Ok(snapshot.into())
    }

    /// Get a snapshot by ID.
    fn get(&self, id: String) -> PyResult<Option<TopologySnapshot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "topology_snapshot")?;
        let snapshot = commerce.topology_snapshots().get(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get topology snapshot: {}", e))
        })?;
        Ok(snapshot.map(Into::into))
    }

    /// Most recent snapshot, if any.
    fn latest(&self) -> PyResult<Option<TopologySnapshot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let snapshot = commerce.topology_snapshots().latest().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get latest topology snapshot: {}", e))
        })?;
        Ok(snapshot.map(Into::into))
    }

    /// List snapshots, newest first, with optional health filtering.
    #[pyo3(signature = (health=None, limit=None, offset=None))]
    fn list(
        &self,
        health: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<TopologySnapshot>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::TopologySnapshotFilter {
            health: health.as_deref().map(parse_health_grade_py).transpose()?,
            limit,
            offset,
        };
        let snapshots = commerce.topology_snapshots().list(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list topology snapshots: {}", e))
        })?;
        Ok(snapshots.into_iter().map(Into::into).collect())
    }

    /// Delete a snapshot.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "topology_snapshot")?;
        commerce.topology_snapshots().delete(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to delete topology snapshot: {}", e))
        })
    }
}
