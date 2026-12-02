#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// EDI Documents Types & API
// ============================================================================

/// Trading-partner EDI document record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct EdiDocument {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) document_type: String,
    #[pyo3(get)]
    pub(crate) direction: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) partner: Option<String>,
    #[pyo3(get)]
    pub(crate) reference: Option<String>,
    #[pyo3(get)]
    pub(crate) payload: Option<String>,
    #[pyo3(get)]
    pub(crate) error_message: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::EdiDocument> for EdiDocument {
    fn from(d: stateset_core::EdiDocument) -> Self {
        Self {
            id: d.id.to_string(),
            document_type: d.document_type,
            direction: d.direction.to_string(),
            status: d.status.to_string(),
            partner: d.partner,
            reference: d.reference,
            payload: d.payload,
            error_message: d.error_message,
            created_at: d.created_at.to_rfc3339(),
            updated_at: d.updated_at.to_rfc3339(),
        }
    }
}

/// Grouped count entry for EDI summary reports.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct EdiCount {
    #[pyo3(get)]
    pub(crate) key: String,
    #[pyo3(get)]
    pub(crate) count: u64,
}

impl From<stateset_core::EdiCount> for EdiCount {
    fn from(c: stateset_core::EdiCount) -> Self {
        Self { key: c.key, count: c.count }
    }
}

/// Aggregate summary across EDI documents.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct EdiSummary {
    #[pyo3(get)]
    pub(crate) total: u64,
    #[pyo3(get)]
    pub(crate) by_status: Vec<EdiCount>,
    #[pyo3(get)]
    pub(crate) by_type: Vec<EdiCount>,
}

impl From<stateset_core::EdiAggregateSummary> for EdiSummary {
    fn from(s: stateset_core::EdiAggregateSummary) -> Self {
        Self {
            total: s.total,
            by_status: s.by_status.into_iter().map(Into::into).collect(),
            by_type: s.by_type.into_iter().map(Into::into).collect(),
        }
    }
}

/// EDI documents API.
#[pyclass]
pub struct EdiDocumentsApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl EdiDocumentsApi {
    /// Create / ingest an EDI document.
    #[pyo3(signature = (document_type, direction=None, partner=None, reference=None, payload=None))]
    fn create(
        &self,
        document_type: String,
        direction: Option<String>,
        partner: Option<String>,
        reference: Option<String>,
        payload: Option<String>,
    ) -> PyResult<EdiDocument> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_dir = direction
            .as_deref()
            .map(|d| {
                d.parse::<stateset_core::EdiDirection>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid EDI direction: {d}")))
            })
            .transpose()?
            .unwrap_or_default();
        let doc = commerce
            .edi_documents()
            .create(stateset_core::CreateEdiDocument {
                document_type,
                direction: parsed_dir,
                partner,
                reference,
                payload,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(doc.into())
    }

    /// Get an EDI document by ID.
    fn get(&self, id: String) -> PyResult<Option<EdiDocument>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let doc_id = id
            .parse::<stateset_core::EdiDocumentId>()
            .map_err(|_| PyValueError::new_err("Invalid EDI document UUID"))?;
        let doc = commerce
            .edi_documents()
            .get(doc_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(doc.map(Into::into))
    }

    /// List EDI documents with optional filtering.
    #[pyo3(signature = (document_type=None, direction=None, status=None, partner=None, limit=None, offset=None))]
    fn list(
        &self,
        document_type: Option<String>,
        direction: Option<String>,
        status: Option<String>,
        partner: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<EdiDocument>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_dir = direction
            .as_deref()
            .map(|d| {
                d.parse::<stateset_core::EdiDirection>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid EDI direction: {d}")))
            })
            .transpose()?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::EdiStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid EDI status: {s}")))
            })
            .transpose()?;
        let docs = commerce
            .edi_documents()
            .list(stateset_core::EdiDocumentFilter {
                document_type,
                direction: parsed_dir,
                status: parsed_status,
                partner,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(docs.into_iter().map(Into::into).collect())
    }

    /// Update an EDI document's processing status.
    #[pyo3(signature = (id, status, error_message=None))]
    fn set_status(
        &self,
        id: String,
        status: String,
        error_message: Option<String>,
    ) -> PyResult<EdiDocument> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let doc_id = id
            .parse::<stateset_core::EdiDocumentId>()
            .map_err(|_| PyValueError::new_err("Invalid EDI document UUID"))?;
        let parsed_status = status
            .parse::<stateset_core::EdiStatus>()
            .map_err(|_| PyValueError::new_err(format!("Invalid EDI status: {status}")))?;
        let doc = commerce
            .edi_documents()
            .set_status(doc_id, parsed_status, error_message)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(doc.into())
    }

    /// Aggregate summary across all EDI documents.
    fn summary(&self) -> PyResult<EdiSummary> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let summary = commerce
            .edi_documents()
            .summary()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(summary.into())
    }

    /// Whether the EDI documents backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.edi_documents().is_supported())
    }
}
