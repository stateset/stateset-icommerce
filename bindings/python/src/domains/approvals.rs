//! Python operator API for the persistent multi-agent approval queue (`commerce.approvals`).

use super::*;

#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct ApprovalRequest {
    #[pyo3(get)]
    pub id: String,
    #[pyo3(get)]
    pub command_type: String,
    #[pyo3(get)]
    pub idempotency_key: String,
    #[pyo3(get)]
    pub requested_by: String,
    #[pyo3(get)]
    pub tenant_id: Option<String>,
    #[pyo3(get)]
    pub store_id: Option<String>,
    #[pyo3(get)]
    pub scope: String,
    #[pyo3(get)]
    pub reason: Option<String>,
    #[pyo3(get)]
    pub amount_exact: Option<String>,
    #[pyo3(get)]
    pub currency: Option<String>,
    #[pyo3(get)]
    pub payload_summary_json: String,
    #[pyo3(get)]
    pub status: String,
    #[pyo3(get)]
    pub decided_by: Option<String>,
    #[pyo3(get)]
    pub decision_note: Option<String>,
    #[pyo3(get)]
    pub decided_at: Option<String>,
    #[pyo3(get)]
    pub expires_at: Option<String>,
    #[pyo3(get)]
    pub created_at: String,
    #[pyo3(get)]
    pub updated_at: String,
}

#[pymethods]
impl ApprovalRequest {
    fn __repr__(&self) -> String {
        format!(
            "ApprovalRequest(id='{}', command_type='{}', status='{}')",
            self.id, self.command_type, self.status
        )
    }
}

impl From<stateset_core::ApprovalRequest> for ApprovalRequest {
    fn from(req: stateset_core::ApprovalRequest) -> Self {
        let (amount_exact, currency) = match req.amount {
            Some(money) => (Some(money.amount), Some(money.currency.to_string())),
            None => (None, None),
        };
        Self {
            id: req.id.to_string(),
            command_type: req.command_type,
            idempotency_key: req.idempotency_key,
            requested_by: req.requested_by,
            tenant_id: req.tenant_id,
            store_id: req.store_id,
            scope: req.scope,
            reason: req.reason,
            amount_exact,
            currency,
            payload_summary_json: req.payload_summary.to_string(),
            status: req.status.as_str().to_string(),
            decided_by: req.decided_by,
            decision_note: req.decision_note,
            decided_at: req.decided_at.map(|ts| ts.to_rfc3339()),
            expires_at: req.expires_at.map(|ts| ts.to_rfc3339()),
            created_at: req.created_at.to_rfc3339(),
            updated_at: req.updated_at.to_rfc3339(),
        }
    }
}

/// Operator API for the persistent multi-agent approval queue.
#[pyclass]
pub struct Approvals {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Approvals {
    /// Enqueue a new persistent approval request.
    #[pyo3(signature = (
        command_type,
        idempotency_key,
        requested_by,
        scope=None,
        tenant_id=None,
        store_id=None,
        reason=None,
        amount=None,
        currency=None,
        payload_summary_json=None,
        expires_at=None,
    ))]
    fn create(
        &self,
        command_type: String,
        idempotency_key: String,
        requested_by: String,
        scope: Option<String>,
        tenant_id: Option<String>,
        store_id: Option<String>,
        reason: Option<String>,
        amount: Option<&Bound<'_, PyAny>>,
        currency: Option<String>,
        payload_summary_json: Option<String>,
        expires_at: Option<String>,
    ) -> PyResult<ApprovalRequest> {
        let money = match parse_optional_decimal_any(amount, "amount")? {
            Some(dec) => {
                let code = match currency.as_deref() {
                    Some(raw) => raw.parse::<CurrencyCode>().map_err(|err| {
                        PyValueError::new_err(format!("Invalid currency '{raw}': {err}"))
                    })?,
                    None => CurrencyCode::USD,
                };
                Some(stateset_core::MoneyWire { amount: dec.to_string(), currency: code })
            }
            None => None,
        };
        let payload_summary = match payload_summary_json {
            Some(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw).map_err(|err| {
                PyValueError::new_err(format!("Invalid payload_summary_json: {err}"))
            })?,
            _ => serde_json::json!({}),
        };
        let expires_at_dt = match expires_at {
            Some(raw) if !raw.trim().is_empty() => Some(
                chrono::DateTime::parse_from_rfc3339(&raw)
                    .map_err(|err| {
                        PyValueError::new_err(format!("Invalid expires_at RFC 3339 '{raw}': {err}"))
                    })?
                    .with_timezone(&chrono::Utc),
            ),
            _ => None,
        };
        let resolved_scope =
            scope.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| command_type.clone());
        let input = stateset_core::CreateApprovalRequest {
            command_type,
            idempotency_key,
            requested_by,
            tenant_id,
            store_id,
            scope: resolved_scope,
            reason,
            amount: money,
            payload_summary,
            expires_at: expires_at_dt,
        };
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let created = commerce.approvals().create(&input).map_err(|e| {
            PyValueError::new_err(format!("Failed to create approval request: {e}"))
        })?;
        Ok(created.into())
    }

    /// Fetch one approval request by UUID.
    fn get(&self, id: String) -> PyResult<Option<ApprovalRequest>> {
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid approval UUID"))?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let found = commerce
            .approvals()
            .get(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get approval: {e}")))?;
        Ok(found.map(Into::into))
    }

    /// Fetch one approval request by its command idempotency key.
    fn get_by_idempotency_key(&self, idempotency_key: String) -> PyResult<Option<ApprovalRequest>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let found = commerce
            .approvals()
            .get_by_idempotency_key(&idempotency_key)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get approval: {e}")))?;
        Ok(found.map(Into::into))
    }

    /// List approval requests matching optional filters.
    #[pyo3(signature = (status=None, requested_by=None, tenant_id=None, store_id=None, command_type=None, limit=None))]
    fn list(
        &self,
        status: Option<String>,
        requested_by: Option<String>,
        tenant_id: Option<String>,
        store_id: Option<String>,
        command_type: Option<String>,
        limit: Option<u32>,
    ) -> PyResult<Vec<ApprovalRequest>> {
        let parsed_status = status
            .as_deref()
            .map(|raw| {
                raw.parse::<stateset_core::ApprovalRequestStatus>().map_err(|err| {
                    PyValueError::new_err(format!("Invalid approval status '{raw}': {err}"))
                })
            })
            .transpose()?;
        let filter = stateset_core::ApprovalFilter {
            status: parsed_status,
            requested_by,
            tenant_id,
            store_id,
            command_type,
            limit,
        };
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let rows = commerce
            .approvals()
            .list(&filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list approvals: {e}")))?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// Approve a pending, unexpired request (rejects self-approval fail-closed).
    #[pyo3(signature = (id, decided_by, note=None))]
    fn approve(
        &self,
        id: String,
        decided_by: String,
        note: Option<String>,
    ) -> PyResult<ApprovalRequest> {
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid approval UUID"))?;
        let decision = stateset_core::ApprovalDecisionInput { decided_by, note };
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let updated = commerce
            .approvals()
            .approve(uuid, &decision)
            .map_err(|e| PyValueError::new_err(format!("Failed to approve request: {e}")))?;
        Ok(updated.into())
    }

    /// Deny a pending, unexpired request (rejects self-denial fail-closed).
    #[pyo3(signature = (id, decided_by, note=None))]
    fn deny(
        &self,
        id: String,
        decided_by: String,
        note: Option<String>,
    ) -> PyResult<ApprovalRequest> {
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid approval UUID"))?;
        let decision = stateset_core::ApprovalDecisionInput { decided_by, note };
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let updated = commerce
            .approvals()
            .deny(uuid, &decision)
            .map_err(|e| PyValueError::new_err(format!("Failed to deny request: {e}")))?;
        Ok(updated.into())
    }

    /// Expire all pending requests whose `expires_at <= now`.
    #[pyo3(signature = (now_rfc3339=None))]
    fn expire_stale(&self, now_rfc3339: Option<String>) -> PyResult<u64> {
        let now = match now_rfc3339 {
            Some(raw) if !raw.trim().is_empty() => chrono::DateTime::parse_from_rfc3339(&raw)
                .map_err(|err| {
                    PyValueError::new_err(format!("Invalid now RFC 3339 '{raw}': {err}"))
                })?
                .with_timezone(&chrono::Utc),
            _ => chrono::Utc::now(),
        };
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        commerce
            .approvals()
            .expire_stale(now)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to expire approvals: {e}")))
    }

    /// Mint `ApprovalEvidence` JSON for an approved, unexpired request.
    fn evidence_for(&self, id: String) -> PyResult<String> {
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid approval UUID"))?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {e}")))?;
        let evidence = commerce
            .approvals()
            .evidence_for(uuid)
            .map_err(|e| PyValueError::new_err(format!("Failed to mint approval evidence: {e}")))?;
        serde_json::to_string(&evidence)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to serialize evidence: {e}")))
    }
}
