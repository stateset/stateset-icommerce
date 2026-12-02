#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Activity Logs (append-only subject history)
// ============================================================================

/// A single append-only activity log entry for a subject record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ActivityLogEntry {
    #[pyo3(get)]
    pub(crate) id: String,
    /// Subject record type (e.g. sales_order)
    #[pyo3(get)]
    pub(crate) subject_type: String,
    #[pyo3(get)]
    pub(crate) subject_id: String,
    /// Machine action key (e.g. status_changed)
    #[pyo3(get)]
    pub(crate) action: String,
    #[pyo3(get)]
    pub(crate) summary: String,
    /// user, system, integration, agent
    #[pyo3(get)]
    pub(crate) actor_kind: String,
    #[pyo3(get)]
    pub(crate) actor: Option<String>,
    /// Metadata as a JSON string
    #[pyo3(get)]
    pub(crate) metadata: String,
    /// RFC3339 timestamp
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::ActivityLogEntry> for ActivityLogEntry {
    fn from(entry: stateset_core::ActivityLogEntry) -> Self {
        Self {
            id: entry.id.to_string(),
            subject_type: entry.subject_type,
            subject_id: entry.subject_id.to_string(),
            action: entry.action,
            summary: entry.summary,
            actor_kind: entry.actor_kind.to_string(),
            actor: entry.actor,
            metadata: json_value_to_string(&entry.metadata),
            created_at: entry.created_at.to_rfc3339(),
        }
    }
}

fn parse_actor_kind_py(value: &str) -> PyResult<stateset_core::ActorKind> {
    value
        .parse::<stateset_core::ActorKind>()
        .map_err(|_| PyValueError::new_err(format!("Invalid actor kind: {value}")))
}

/// Activity log operations. Metadata crosses as a JSON string, enums as
/// snake_case strings, timestamps as RFC3339 strings.
#[pyclass]
pub struct ActivityLogs {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl ActivityLogs {
    /// Whether the activity-logs backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.activity_logs().is_supported())
    }

    /// Record an activity log entry.
    ///
    /// `actor_kind` is one of user, system, integration, agent (default user).
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        subject_type,
        subject_id,
        action,
        summary,
        actor_kind=None,
        actor=None,
        metadata=None,
    ))]
    fn record(
        &self,
        subject_type: String,
        subject_id: String,
        action: String,
        summary: String,
        actor_kind: Option<String>,
        actor: Option<String>,
        metadata: Option<String>,
    ) -> PyResult<ActivityLogEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let actor_kind = match actor_kind.as_deref() {
            Some(value) => parse_actor_kind_py(value)?,
            None => stateset_core::ActorKind::default(),
        };
        let metadata = match metadata.as_deref() {
            Some(value) => parse_json_value(value, "metadata")?,
            None => serde_json::Value::Null,
        };
        let entry = commerce
            .activity_logs()
            .record(stateset_core::RecordActivity {
                subject_type,
                subject_id: parse_uuid_str(&subject_id, "subject_id")?,
                action,
                summary,
                actor_kind,
                actor,
                metadata,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to record activity: {}", e)))?;
        Ok(entry.into())
    }

    /// Get an activity log entry by ID.
    fn get(&self, id: String) -> PyResult<Option<ActivityLogEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "activity_log")?;
        let entry = commerce.activity_logs().get(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get activity log entry: {}", e))
        })?;
        Ok(entry.map(Into::into))
    }

    /// List activity log entries, most recent first.
    #[pyo3(signature = (
        subject_type=None,
        subject_id=None,
        action=None,
        actor_kind=None,
        limit=None,
        offset=None,
    ))]
    fn list(
        &self,
        subject_type: Option<String>,
        subject_id: Option<String>,
        action: Option<String>,
        actor_kind: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<ActivityLogEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::ActivityLogFilter {
            subject_type,
            subject_id: parse_optional_uuid_py(subject_id, "subject_id")?,
            action,
            actor_kind: actor_kind.as_deref().map(parse_actor_kind_py).transpose()?,
            limit,
            offset,
        };
        let entries = commerce
            .activity_logs()
            .list(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list activity logs: {}", e)))?;
        Ok(entries.into_iter().map(Into::into).collect())
    }

    /// Full history for a single subject, most recent first.
    fn history_for_subject(
        &self,
        subject_type: String,
        subject_id: String,
    ) -> PyResult<Vec<ActivityLogEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&subject_id, "subject_id")?;
        let entries =
            commerce.activity_logs().history_for_subject(&subject_type, uuid).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to get activity history: {}", e))
            })?;
        Ok(entries.into_iter().map(Into::into).collect())
    }
}
