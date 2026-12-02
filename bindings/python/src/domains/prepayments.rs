#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Prepayments  (advance payments to suppliers)
// ============================================================================

/// Cash paid to a supplier in advance. Money values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Prepayment {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) number: String,
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) amount: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) remaining: String,
    #[pyo3(get)]
    pub(crate) refunded_amount: String,
    #[pyo3(get)]
    pub(crate) refunded_at: Option<String>,
    #[pyo3(get)]
    pub(crate) currency: String,
    /// open, applied, refunded, cancelled
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) method: Option<String>,
    #[pyo3(get)]
    pub(crate) reference: Option<String>,
    #[pyo3(get)]
    pub(crate) memo: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::Prepayment> for Prepayment {
    fn from(p: stateset_core::Prepayment) -> Self {
        Self {
            id: p.id.to_string(),
            number: p.number,
            supplier_id: p.supplier_id.to_string(),
            amount: p.amount.to_string(),
            remaining: p.remaining.to_string(),
            refunded_amount: p.refunded_amount.to_string(),
            refunded_at: p.refunded_at.map(|date| date.to_rfc3339()),
            currency: p.currency.to_string(),
            status: format!("{}", p.status),
            method: p.method,
            reference: p.reference,
            memo: p.memo,
            created_at: p.created_at.to_rfc3339(),
            updated_at: p.updated_at.to_rfc3339(),
        }
    }
}

/// An application of a prepayment against a bill or payment obligation.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PrepaymentApplication {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) prepayment_id: String,
    /// bill or payment_obligation
    #[pyo3(get)]
    pub(crate) target_type: String,
    #[pyo3(get)]
    pub(crate) target_id: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) amount: String,
    #[pyo3(get)]
    pub(crate) reversed: bool,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::PrepaymentApplication> for PrepaymentApplication {
    fn from(a: stateset_core::PrepaymentApplication) -> Self {
        Self {
            id: a.id.to_string(),
            prepayment_id: a.prepayment_id.to_string(),
            target_type: format!("{}", a.target_type),
            target_id: a.target_id.to_string(),
            amount: a.amount.to_string(),
            reversed: a.reversed,
            created_at: a.created_at.to_rfc3339(),
        }
    }
}

/// Prepayment operations. Money is exchanged as exact decimal strings,
/// enums as snake_case strings.
#[pyclass]
pub struct Prepayments {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Prepayments {
    /// Whether the prepayments backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.prepayments().is_supported())
    }

    /// Create a prepayment.
    #[pyo3(signature = (supplier_id, amount, currency=None, method=None, reference=None, memo=None))]
    fn create(
        &self,
        supplier_id: String,
        amount: String,
        currency: Option<String>,
        method: Option<String>,
        reference: Option<String>,
        memo: Option<String>,
    ) -> PyResult<Prepayment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let prepayment = commerce
            .prepayments()
            .create(stateset_core::CreatePrepayment {
                supplier_id: parse_uuid_str_py(&supplier_id, "supplier_id")?,
                amount: parse_decimal_py(&amount, "amount")?,
                currency: parse_currency_opt_py(currency)?,
                method,
                reference,
                memo,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create prepayment: {}", e)))?;
        Ok(prepayment.into())
    }

    /// Get a prepayment by ID.
    fn get(&self, id: String) -> PyResult<Option<Prepayment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "prepayment")?;
        let prepayment = commerce
            .prepayments()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get prepayment: {}", e)))?;
        Ok(prepayment.map(Into::into))
    }

    /// List prepayments matching the filter.
    #[pyo3(signature = (supplier_id=None, status=None, limit=None, offset=None))]
    fn list(
        &self,
        supplier_id: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<Prepayment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::PrepaymentFilter {
            supplier_id: parse_optional_uuid_py(supplier_id, "supplier_id")?,
            status: status
                .map(|s| {
                    s.parse::<stateset_core::PrepaymentStatus>()
                        .map_err(|_| PyValueError::new_err("Invalid prepayment status"))
                })
                .transpose()?,
            limit,
            offset,
        };
        let prepayments = commerce
            .prepayments()
            .list(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list prepayments: {}", e)))?;
        Ok(prepayments.into_iter().map(Into::into).collect())
    }

    /// Apply a prepayment against a bill or payment obligation.
    /// `target_type` is bill or payment_obligation.
    fn apply(
        &self,
        id: String,
        target_type: String,
        target_id: String,
        amount: String,
    ) -> PyResult<Prepayment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "prepayment")?;
        let target_type = target_type
            .parse::<stateset_core::PrepaymentTargetType>()
            .map_err(|_| PyValueError::new_err("Invalid prepayment target type"))?;
        let prepayment = commerce
            .prepayments()
            .apply(
                uuid.into(),
                stateset_core::ApplyPrepayment {
                    target_type,
                    target_id: parse_uuid_str_py(&target_id, "target_id")?,
                    amount: parse_decimal_py(&amount, "amount")?,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to apply prepayment: {}", e)))?;
        Ok(prepayment.into())
    }

    /// List applications for a prepayment.
    fn list_applications(&self, id: String) -> PyResult<Vec<PrepaymentApplication>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "prepayment")?;
        let applications = commerce.prepayments().list_applications(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list prepayment applications: {}", e))
        })?;
        Ok(applications.into_iter().map(Into::into).collect())
    }

    /// Reverse a previously-recorded application.
    fn reverse_application(&self, id: String, application_id: String) -> PyResult<Prepayment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "prepayment")?;
        let app_uuid = parse_uuid_str_py(&application_id, "application")?;
        let prepayment = commerce
            .prepayments()
            .reverse_application(uuid.into(), app_uuid.into())
            .map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to reverse prepayment application: {}", e))
        })?;
        Ok(prepayment.into())
    }

    /// Refund the remaining balance, closing the prepayment.
    fn refund(&self, id: String) -> PyResult<Prepayment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "prepayment")?;
        let prepayment = commerce
            .prepayments()
            .refund(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to refund prepayment: {}", e)))?;
        Ok(prepayment.into())
    }
}
