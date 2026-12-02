#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Payment Obligations  (scheduled amounts owed to suppliers)
// ============================================================================

fn parse_payment_obligation_status_py(s: &str) -> PyResult<stateset_core::PaymentObligationStatus> {
    s.parse::<stateset_core::PaymentObligationStatus>()
        .map_err(|_| PyValueError::new_err(format!("Invalid payment obligation status: {s}")))
}

/// A scheduled amount owed to a supplier. Money values are exact decimal
/// strings; dates are ISO strings (YYYY-MM-DD).
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PaymentObligation {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) number: String,
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    #[pyo3(get)]
    pub(crate) purchase_order_id: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) amount: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) amount_paid: String,
    /// Exact decimal string: amount - amount_paid (never negative)
    #[pyo3(get)]
    pub(crate) outstanding: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    /// ISO date (YYYY-MM-DD)
    #[pyo3(get)]
    pub(crate) due_date: String,
    /// pending, scheduled, partially_paid, paid, cancelled
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) linked_bill_ids: Vec<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::PaymentObligation> for PaymentObligation {
    fn from(o: stateset_core::PaymentObligation) -> Self {
        let outstanding = o.outstanding().to_string();
        Self {
            id: o.id.to_string(),
            number: o.number,
            supplier_id: o.supplier_id.to_string(),
            purchase_order_id: o.purchase_order_id.map(|id| id.to_string()),
            amount: o.amount.to_string(),
            amount_paid: o.amount_paid.to_string(),
            outstanding,
            currency: o.currency.to_string(),
            due_date: o.due_date.to_string(),
            status: format!("{}", o.status),
            linked_bill_ids: o.linked_bill_ids.iter().map(ToString::to_string).collect(),
            notes: o.notes,
            created_at: o.created_at.to_rfc3339(),
            updated_at: o.updated_at.to_rfc3339(),
        }
    }
}

/// Aggregate summary across payment obligations. Counts are integers, money
/// values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PaymentObligationDashboard {
    #[pyo3(get)]
    pub(crate) open_count: u64,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) total_outstanding: String,
    #[pyo3(get)]
    pub(crate) overdue_count: u64,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) overdue_amount: String,
}

impl From<stateset_core::PaymentObligationDashboard> for PaymentObligationDashboard {
    fn from(d: stateset_core::PaymentObligationDashboard) -> Self {
        Self {
            open_count: d.open_count,
            total_outstanding: d.total_outstanding.to_string(),
            overdue_count: d.overdue_count,
            overdue_amount: d.overdue_amount.to_string(),
        }
    }
}

/// Payment obligation operations. Money is exchanged as exact decimal strings,
/// dates as ISO strings (YYYY-MM-DD), enums as snake_case strings.
#[pyclass]
pub struct PaymentObligations {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl PaymentObligations {
    /// Whether the payment-obligations backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.payment_obligations().is_supported())
    }

    /// Create a payment obligation.
    #[pyo3(signature = (supplier_id, amount, due_date, purchase_order_id=None, currency=None, notes=None))]
    fn create(
        &self,
        supplier_id: String,
        amount: String,
        due_date: String,
        purchase_order_id: Option<String>,
        currency: Option<String>,
        notes: Option<String>,
    ) -> PyResult<PaymentObligation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let obligation = commerce
            .payment_obligations()
            .create(stateset_core::CreatePaymentObligation {
                supplier_id: parse_uuid_str_py(&supplier_id, "supplier_id")?,
                purchase_order_id: parse_optional_uuid_py(purchase_order_id, "purchase_order_id")?,
                amount: parse_decimal_py(&amount, "amount")?,
                currency: parse_currency_opt_py(currency)?,
                due_date: parse_iso_date_py(&due_date, "due_date")?,
                notes,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create payment obligation: {}", e))
            })?;
        Ok(obligation.into())
    }

    /// Get a payment obligation by ID.
    fn get(&self, id: String) -> PyResult<Option<PaymentObligation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "payment_obligation")?;
        let obligation = commerce.payment_obligations().get(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get payment obligation: {}", e))
        })?;
        Ok(obligation.map(Into::into))
    }

    /// List payment obligations matching the filter.
    #[pyo3(signature = (supplier_id=None, status=None, due_before=None, limit=None, offset=None))]
    fn list(
        &self,
        supplier_id: Option<String>,
        status: Option<String>,
        due_before: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PaymentObligation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::PaymentObligationFilter {
            supplier_id: parse_optional_uuid_py(supplier_id, "supplier_id")?,
            status: status.as_deref().map(parse_payment_obligation_status_py).transpose()?,
            due_before: due_before
                .as_deref()
                .map(|d| parse_iso_date_py(d, "due_before"))
                .transpose()?,
            limit,
            offset,
        };
        let obligations = commerce.payment_obligations().list(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list payment obligations: {}", e))
        })?;
        Ok(obligations.into_iter().map(Into::into).collect())
    }

    /// Record a payment against an obligation.
    fn record_payment(&self, id: String, amount: String) -> PyResult<PaymentObligation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "payment_obligation")?;
        let obligation = commerce
            .payment_obligations()
            .record_payment(uuid.into(), parse_decimal_py(&amount, "amount")?)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to record payment: {}", e)))?;
        Ok(obligation.into())
    }

    /// Set the obligation status (e.g. `scheduled`, `cancelled`).
    fn set_status(&self, id: String, status: String) -> PyResult<PaymentObligation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "payment_obligation")?;
        let obligation = commerce
            .payment_obligations()
            .set_status(uuid.into(), parse_payment_obligation_status_py(&status)?)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to set payment obligation status: {}", e))
            })?;
        Ok(obligation.into())
    }

    /// Link an AP bill to an obligation.
    fn link_bill(&self, id: String, bill_id: String) -> PyResult<PaymentObligation> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str_py(&id, "payment_obligation")?;
        let bill_uuid = parse_uuid_str_py(&bill_id, "bill_id")?;
        let obligation = commerce
            .payment_obligations()
            .link_bill(uuid.into(), bill_uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to link bill: {}", e)))?;
        Ok(obligation.into())
    }

    /// Aggregate dashboard summary as of the given date (YYYY-MM-DD).
    fn dashboard(&self, today: String) -> PyResult<PaymentObligationDashboard> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let day = parse_iso_date_py(&today, "today")?;
        let dashboard = commerce.payment_obligations().dashboard(day).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to build payment obligation dashboard: {}", e))
        })?;
        Ok(dashboard.into())
    }
}
