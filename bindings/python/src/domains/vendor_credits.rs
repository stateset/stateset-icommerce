#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Vendor Credits  (supplier-owed credits)
// ============================================================================

/// A vendor credit balance owed by a supplier. Money values are exact decimal
/// strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct VendorCredit {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) number: String,
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    #[pyo3(get)]
    pub(crate) vendor_return_id: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) amount: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) remaining: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    /// open, applied, cancelled
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) memo: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::VendorCredit> for VendorCredit {
    fn from(c: stateset_core::VendorCredit) -> Self {
        Self {
            id: c.id.to_string(),
            number: c.number,
            supplier_id: c.supplier_id.to_string(),
            vendor_return_id: c.vendor_return_id.map(|id| id.to_string()),
            amount: c.amount.to_string(),
            remaining: c.remaining.to_string(),
            currency: c.currency.to_string(),
            status: format!("{}", c.status),
            memo: c.memo,
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

/// An application of a vendor credit against a bill or payment obligation.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct VendorCreditApplication {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) vendor_credit_id: String,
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

impl From<stateset_core::VendorCreditApplication> for VendorCreditApplication {
    fn from(a: stateset_core::VendorCreditApplication) -> Self {
        Self {
            id: a.id.to_string(),
            vendor_credit_id: a.vendor_credit_id.to_string(),
            target_type: format!("{}", a.target_type),
            target_id: a.target_id.to_string(),
            amount: a.amount.to_string(),
            reversed: a.reversed,
            created_at: a.created_at.to_rfc3339(),
        }
    }
}

/// Vendor credit operations. Money is exchanged as exact decimal strings,
/// enums as snake_case strings.
#[pyclass]
pub struct VendorCredits {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl VendorCredits {
    /// Whether the vendor-credits backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.vendor_credits().is_supported())
    }

    /// Create a vendor credit.
    #[pyo3(signature = (supplier_id, amount, vendor_return_id=None, currency=None, memo=None))]
    fn create(
        &self,
        supplier_id: String,
        amount: String,
        vendor_return_id: Option<String>,
        currency: Option<String>,
        memo: Option<String>,
    ) -> PyResult<VendorCredit> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let credit = commerce
            .vendor_credits()
            .create(stateset_core::CreateVendorCredit {
                supplier_id: parse_uuid_str_py(&supplier_id, "supplier_id")?,
                vendor_return_id: parse_optional_uuid_py(vendor_return_id, "vendor_return_id")?,
                amount: parse_decimal_py(&amount, "amount")?,
                currency: parse_currency_opt_py(currency)?,
                memo,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create vendor credit: {}", e))
            })?;
        Ok(credit.into())
    }

    /// Get a vendor credit by ID.
    fn get(&self, id: String) -> PyResult<Option<VendorCredit>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "vendor credit")?;
        let credit = commerce
            .vendor_credits()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get vendor credit: {}", e)))?;
        Ok(credit.map(Into::into))
    }

    /// List vendor credits matching the filter.
    #[pyo3(signature = (supplier_id=None, status=None, limit=None, offset=None))]
    fn list(
        &self,
        supplier_id: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<VendorCredit>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::VendorCreditFilter {
            supplier_id: parse_optional_uuid_py(supplier_id, "supplier_id")?,
            status: status
                .map(|s| {
                    s.parse::<stateset_core::VendorCreditStatus>()
                        .map_err(|_| PyValueError::new_err("Invalid vendor credit status"))
                })
                .transpose()?,
            limit,
            offset,
        };
        let credits = commerce.vendor_credits().list(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list vendor credits: {}", e))
        })?;
        Ok(credits.into_iter().map(Into::into).collect())
    }

    /// Apply a vendor credit against a bill or payment obligation.
    /// `target_type` is bill or payment_obligation.
    fn apply(
        &self,
        id: String,
        target_type: String,
        target_id: String,
        amount: String,
    ) -> PyResult<VendorCredit> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "vendor credit")?;
        let target_type = target_type
            .parse::<stateset_core::VendorCreditTargetType>()
            .map_err(|_| PyValueError::new_err("Invalid vendor credit target type"))?;
        let credit = commerce
            .vendor_credits()
            .apply(
                uuid.into(),
                stateset_core::ApplyVendorCredit {
                    target_type,
                    target_id: parse_uuid_str_py(&target_id, "target_id")?,
                    amount: parse_decimal_py(&amount, "amount")?,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to apply vendor credit: {}", e))
            })?;
        Ok(credit.into())
    }

    /// List applications for a vendor credit.
    fn list_applications(&self, id: String) -> PyResult<Vec<VendorCreditApplication>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "vendor credit")?;
        let applications =
            commerce.vendor_credits().list_applications(uuid.into()).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list vendor credit applications: {}", e))
            })?;
        Ok(applications.into_iter().map(Into::into).collect())
    }

    /// Reverse a previously-recorded application.
    fn reverse_application(&self, id: String, application_id: String) -> PyResult<VendorCredit> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "vendor credit")?;
        let app_uuid = parse_uuid_str_py(&application_id, "application")?;
        let credit = commerce
            .vendor_credits()
            .reverse_application(uuid.into(), app_uuid.into())
            .map_err(|e| {
                PyRuntimeError::new_err(format!(
                    "Failed to reverse vendor credit application: {}",
                    e
                ))
            })?;
        Ok(credit.into())
    }

    /// Cancel a vendor credit.
    fn cancel(&self, id: String) -> PyResult<VendorCredit> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "vendor credit")?;
        let credit = commerce.vendor_credits().cancel(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to cancel vendor credit: {}", e))
        })?;
        Ok(credit.into())
    }
}
