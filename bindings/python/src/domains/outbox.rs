//! Python operator API for the durable transactional `kernel_outbox` (`commerce.outbox`).

use super::*;

#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct KernelOutboxEvent {
    #[pyo3(get)]
    pub id: String,
    #[pyo3(get)]
    pub event_type: String,
    #[pyo3(get)]
    pub aggregate_type: String,
    #[pyo3(get)]
    pub aggregate_id: String,
    #[pyo3(get)]
    pub payload_json: String,
    #[pyo3(get)]
    pub command_id: Option<String>,
    #[pyo3(get)]
    pub idempotency_key: Option<String>,
    #[pyo3(get)]
    pub principal_type: Option<String>,
    #[pyo3(get)]
    pub principal_id: Option<String>,
    #[pyo3(get)]
    pub correlation_id: Option<String>,
    #[pyo3(get)]
    pub causation_id: Option<String>,
    #[pyo3(get)]
    pub created_at: String,
    #[pyo3(get)]
    pub published_at: Option<String>,
    #[pyo3(get)]
    pub attempts: u32,
    #[pyo3(get)]
    pub last_error: Option<String>,
    #[pyo3(get)]
    pub lease_owner: Option<String>,
    #[pyo3(get)]
    pub lease_expires_at: Option<String>,
    #[pyo3(get)]
    pub next_attempt_at: Option<String>,
    #[pyo3(get)]
    pub dead_lettered_at: Option<String>,
    #[pyo3(get)]
    pub tier: String,
}

#[pymethods]
impl KernelOutboxEvent {
    fn __repr__(&self) -> String {
        format!(
            "KernelOutboxEvent(id='{}', event_type='{}', attempts={})",
            self.id, self.event_type, self.attempts
        )
    }
}

impl From<stateset_db::KernelOutboxEvent> for KernelOutboxEvent {
    fn from(event: stateset_db::KernelOutboxEvent) -> Self {
        Self {
            id: event.id.to_string(),
            event_type: event.event_type,
            aggregate_type: event.aggregate_type,
            aggregate_id: event.aggregate_id,
            payload_json: event.payload.to_string(),
            command_id: event.command_id.map(|id| id.to_string()),
            idempotency_key: event.idempotency_key,
            principal_type: event.principal_type,
            principal_id: event.principal_id,
            correlation_id: event.correlation_id.map(|id| id.to_string()),
            causation_id: event.causation_id.map(|id| id.to_string()),
            created_at: event.created_at.to_rfc3339(),
            published_at: event.published_at.map(|ts| ts.to_rfc3339()),
            attempts: event.attempts,
            last_error: event.last_error,
            lease_owner: event.lease_owner,
            lease_expires_at: event.lease_expires_at.map(|ts| ts.to_rfc3339()),
            next_attempt_at: event.next_attempt_at.map(|ts| ts.to_rfc3339()),
            dead_lettered_at: event.dead_lettered_at.map(|ts| ts.to_rfc3339()),
            tier: event.tier,
        }
    }
}

#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct KernelOutboxHealth {
    #[pyo3(get)]
    pub ready: u64,
    #[pyo3(get)]
    pub leased: u64,
    #[pyo3(get)]
    pub delayed: u64,
    #[pyo3(get)]
    pub dead_lettered: u64,
    #[pyo3(get)]
    pub published: u64,
    #[pyo3(get)]
    pub pending_total: u64,
}

#[pymethods]
impl KernelOutboxHealth {
    fn __repr__(&self) -> String {
        format!(
            "KernelOutboxHealth(ready={}, leased={}, delayed={}, dead_lettered={}, published={})",
            self.ready, self.leased, self.delayed, self.dead_lettered, self.published
        )
    }
}

impl From<stateset_db::KernelOutboxHealth> for KernelOutboxHealth {
    fn from(health: stateset_db::KernelOutboxHealth) -> Self {
        Self {
            ready: health.ready,
            leased: health.leased,
            delayed: health.delayed,
            dead_lettered: health.dead_lettered,
            published: health.published,
            pending_total: health
                .ready
                .saturating_add(health.leased)
                .saturating_add(health.delayed),
        }
    }
}

/// Operator API for the durable transactional `kernel_outbox`.
#[pyclass]
pub struct Outbox {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Outbox {
    /// Return unpublished, deliverable outbox events in deterministic order.
    #[pyo3(signature = (limit=50))]
    fn pending(&self, limit: u32) -> PyResult<Vec<KernelOutboxEvent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let events = commerce
            .outbox()
            .pending(limit)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list outbox pending: {e}")))?;
        Ok(events.into_iter().map(Into::into).collect())
    }

    /// Atomically claim deliverable events with a lease owned by an opaque `lease_owner` token.
    #[pyo3(signature = (worker_id, limit=50, lease_seconds=60))]
    fn claim_pending(
        &self,
        worker_id: String,
        limit: u32,
        lease_seconds: u32,
    ) -> PyResult<Vec<KernelOutboxEvent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let events = commerce
            .outbox()
            .claim_pending(&worker_id, limit, lease_seconds)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to claim outbox events: {e}")))?;
        Ok(events.into_iter().map(Into::into).collect())
    }

    /// Acknowledge a leased outbox event using its opaque `lease_owner` token.
    fn mark_published_by(&self, id: String, lease_token: String) -> PyResult<bool> {
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid outbox event UUID"))?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        commerce
            .outbox()
            .mark_published_by(uuid, &lease_token)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to mark outbox published: {e}")))
    }

    /// Release a failed lease, schedule a retry, or dead-letter after `max_attempts`.
    fn record_failure_by(
        &self,
        id: String,
        lease_token: String,
        error: String,
        retry_after_seconds: u32,
        max_attempts: u32,
    ) -> PyResult<bool> {
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid outbox event UUID"))?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        commerce
            .outbox()
            .record_failure_by(uuid, &lease_token, &error, retry_after_seconds, max_attempts)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to record outbox failure: {e}")))
    }

    /// Inspect dead-lettered outbox events in deterministic order.
    #[pyo3(signature = (limit=50))]
    fn dead_letters(&self, limit: u32) -> PyResult<Vec<KernelOutboxEvent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let events = commerce
            .outbox()
            .dead_letters(limit)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list dead letters: {e}")))?;
        Ok(events.into_iter().map(Into::into).collect())
    }

    /// Return a dead-lettered outbox event to the ready queue.
    #[pyo3(signature = (id, reset_attempts=true))]
    fn redrive_dead_letter(&self, id: String, reset_attempts: bool) -> PyResult<bool> {
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid outbox event UUID"))?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        commerce
            .outbox()
            .redrive_dead_letter(uuid, reset_attempts)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to redrive dead letter: {e}")))
    }

    /// Return live counts of ready, leased, delayed, dead-lettered, and published events.
    fn delivery_health(&self) -> PyResult<KernelOutboxHealth> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let health = commerce
            .outbox()
            .delivery_health()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to read outbox health: {e}")))?;
        Ok(health.into())
    }

    /// Acknowledge an unleased, never-scheduled event. Prefer `claim_pending` + `mark_published_by` in workers.
    fn mark_published(&self, id: String) -> PyResult<()> {
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid outbox event UUID"))?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        commerce
            .outbox()
            .mark_published(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to mark outbox published: {e}")))
    }

    /// Record a failure on an unleased, never-scheduled event.
    fn record_failure(&self, id: String, error: String) -> PyResult<()> {
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid outbox event UUID"))?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        commerce
            .outbox()
            .record_failure(uuid, &error)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to record outbox failure: {e}")))
    }
}
