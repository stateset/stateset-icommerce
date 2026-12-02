#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Print stations (paired agents + print job queue)
// ============================================================================

fn parse_print_payload_kind_py(s: &str) -> PyResult<stateset_core::PrintPayloadKind> {
    s.parse::<stateset_core::PrintPayloadKind>()
        .map_err(|_| PyValueError::new_err(format!("Invalid print payload kind: {s}")))
}

fn parse_print_job_status_py(s: &str) -> PyResult<stateset_core::PrintJobStatus> {
    s.parse::<stateset_core::PrintJobStatus>()
        .map_err(|_| PyValueError::new_err(format!("Invalid print job status: {s}")))
}

/// A paired print station. Timestamps are RFC3339 strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PrintStation {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) printers: Vec<String>,
    #[pyo3(get)]
    pub(crate) revoked: bool,
    #[pyo3(get)]
    pub(crate) last_seen_at: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::PrintStation> for PrintStation {
    fn from(s: stateset_core::PrintStation) -> Self {
        Self {
            id: s.id.to_string(),
            name: s.name,
            printers: s.printers,
            revoked: s.revoked,
            last_seen_at: s.last_seen_at.map(|d| d.to_rfc3339()),
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

/// Result of pairing a station: the station plus its one-time bearer token.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PairStationResult {
    #[pyo3(get)]
    pub(crate) station: PrintStation,
    /// One-time pairing token; shown only at pairing time.
    #[pyo3(get)]
    pub(crate) token: String,
}

impl From<stateset_core::PairStationResult> for PairStationResult {
    fn from(r: stateset_core::PairStationResult) -> Self {
        Self { station: r.station.into(), token: r.token }
    }
}

/// A print job queued to a station.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PrintJob {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) station_id: String,
    #[pyo3(get)]
    pub(crate) printer_name: Option<String>,
    /// zpl or pdf
    #[pyo3(get)]
    pub(crate) payload_kind: String,
    #[pyo3(get)]
    pub(crate) payload: String,
    /// queued, picked_up, printed, failed
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) picked_up_at: Option<String>,
}

impl From<stateset_core::PrintJob> for PrintJob {
    fn from(j: stateset_core::PrintJob) -> Self {
        Self {
            id: j.id.to_string(),
            station_id: j.station_id.to_string(),
            printer_name: j.printer_name,
            payload_kind: j.payload_kind.to_string(),
            payload: j.payload,
            status: j.status.to_string(),
            created_at: j.created_at.to_rfc3339(),
            picked_up_at: j.picked_up_at.map(|d| d.to_rfc3339()),
        }
    }
}

/// Print station operations (paired agents + print job queue).
/// IDs are UUID strings, timestamps RFC3339, enums snake_case strings.
#[pyclass]
pub struct PrintStations {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl PrintStations {
    /// Whether the print-stations backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.print_stations().is_supported())
    }

    /// Pair a new station, returning the station and its one-time token.
    #[pyo3(signature = (name, printers=None))]
    fn pair(&self, name: String, printers: Option<Vec<String>>) -> PyResult<PairStationResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let result = commerce
            .print_stations()
            .pair(stateset_core::CreatePrintStation {
                name,
                printers: printers.unwrap_or_default(),
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to pair print station: {}", e)))?;
        Ok(result.into())
    }

    /// List paired stations.
    fn list_stations(&self) -> PyResult<Vec<PrintStation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let stations = commerce.print_stations().list_stations().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list print stations: {}", e))
        })?;
        Ok(stations.into_iter().map(Into::into).collect())
    }

    /// Get a station by ID.
    fn get_station(&self, id: String) -> PyResult<Option<PrintStation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "print_station")?;
        let station = commerce
            .print_stations()
            .get_station(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get print station: {}", e)))?;
        Ok(station.map(Into::into))
    }

    /// Revoke a station's pairing token.
    fn revoke_station(&self, id: String) -> PyResult<PrintStation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "print_station")?;
        let station = commerce.print_stations().revoke_station(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to revoke print station: {}", e))
        })?;
        Ok(station.into())
    }

    /// Enqueue a print job to a station. `payload_kind` is zpl (default) or pdf.
    #[pyo3(signature = (station_id, payload, printer_name=None, payload_kind=None))]
    fn enqueue_job(
        &self,
        station_id: String,
        payload: String,
        printer_name: Option<String>,
        payload_kind: Option<String>,
    ) -> PyResult<PrintJob> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&station_id, "print_station")?;
        let payload_kind = match payload_kind.as_deref() {
            Some(s) => parse_print_payload_kind_py(s)?,
            None => stateset_core::PrintPayloadKind::default(),
        };
        let job = commerce
            .print_stations()
            .enqueue_job(
                uuid.into(),
                stateset_core::EnqueuePrintJob { printer_name, payload_kind, payload },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to enqueue print job: {}", e)))?;
        Ok(job.into())
    }

    /// Pick up the next queued job for a station.
    fn next_job(&self, station_id: String) -> PyResult<Option<PrintJob>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&station_id, "print_station")?;
        let job = commerce
            .print_stations()
            .next_job(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get next print job: {}", e)))?;
        Ok(job.map(Into::into))
    }

    /// Mark a job printed (success) or failed.
    fn complete_job(&self, job_id: String, success: bool) -> PyResult<PrintJob> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&job_id, "print_job")?;
        let job = commerce
            .print_stations()
            .complete_job(uuid.into(), success)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to complete print job: {}", e)))?;
        Ok(job.into())
    }

    /// List jobs for a station. `status` is queued, picked_up, printed or failed.
    #[pyo3(signature = (station_id, status=None, limit=None, offset=None))]
    fn list_jobs(
        &self,
        station_id: String,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PrintJob>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&station_id, "print_station")?;
        let filter = stateset_core::PrintJobFilter {
            status: status.as_deref().map(parse_print_job_status_py).transpose()?,
            limit,
            offset,
        };
        let jobs = commerce
            .print_stations()
            .list_jobs(uuid.into(), filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list print jobs: {}", e)))?;
        Ok(jobs.into_iter().map(Into::into).collect())
    }
}
