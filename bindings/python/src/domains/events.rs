#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Events & Webhooks Types
// ============================================================================

/// Registered webhook endpoint.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Webhook {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) url: String,
    #[pyo3(get)]
    pub(crate) has_secret: bool,
    #[pyo3(get)]
    pub(crate) event_types: Vec<String>,
    #[pyo3(get)]
    pub(crate) active: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<::stateset_embedded::Webhook> for Webhook {
    fn from(w: ::stateset_embedded::Webhook) -> Self {
        Self {
            id: w.id.to_string(),
            name: w.name,
            url: w.url,
            has_secret: w.secret.is_some(),
            event_types: w.event_types,
            active: w.active,
            created_at: w.created_at.to_rfc3339(),
        }
    }
}

/// Delivery record for a registered webhook.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WebhookDelivery {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) webhook_id: String,
    #[pyo3(get)]
    pub(crate) event_type: String,
    #[pyo3(get)]
    pub(crate) event_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) attempts: u32,
    #[pyo3(get)]
    pub(crate) last_attempt_at: Option<String>,
    #[pyo3(get)]
    pub(crate) response_status: Option<u32>,
    #[pyo3(get)]
    pub(crate) response_body: Option<String>,
    #[pyo3(get)]
    pub(crate) error: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<::stateset_embedded::WebhookDelivery> for WebhookDelivery {
    fn from(d: ::stateset_embedded::WebhookDelivery) -> Self {
        let status = serde_json::to_value(&d.status)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_else(|| format!("{:?}", d.status).to_lowercase());
        Self {
            id: d.id.to_string(),
            webhook_id: d.webhook_id.to_string(),
            event_type: d.event_type,
            event_id: d.event_id.to_string(),
            status,
            attempts: d.attempts,
            last_attempt_at: d.last_attempt_at.map(|dt| dt.to_rfc3339()),
            response_status: d.response_status.map(u32::from),
            response_body: d.response_body,
            error: d.error,
            created_at: d.created_at.to_rfc3339(),
        }
    }
}

/// In-process subscription to commerce domain events.
#[pyclass]
pub struct EventSubscription {
    pub(crate) inner: Mutex<::stateset_embedded::EventSubscription>,
}

#[pymethods]
impl EventSubscription {
    /// Non-blocking poll for the next event serialized as JSON, or `None` if empty.
    fn try_recv(&self) -> PyResult<Option<String>> {
        let mut sub =
            self.inner.lock().map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        match sub.try_recv() {
            Some(event) => Ok(Some(serialize_json(&event, "commerce event")?)),
            None => Ok(None),
        }
    }
}
