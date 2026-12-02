#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Revenue Recognition  (all monetary values cross as exact decimal strings)
// ============================================================================

/// Input for a performance obligation under a revenue contract.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct PerformanceObligationInput {
    #[pyo3(get, set)]
    pub(crate) description: String,
    /// Exact decimal string; obligations must sum to the transaction price
    #[pyo3(get, set)]
    pub(crate) allocated_amount: String,
    /// point_in_time, ratable_over_time, milestone
    #[pyo3(get, set)]
    pub(crate) recognition_method: String,
    /// Exact decimal string
    #[pyo3(get, set)]
    pub(crate) standalone_selling_price: Option<String>,
    /// ISO date (YYYY-MM-DD); required for ratable_over_time
    #[pyo3(get, set)]
    pub(crate) recognition_start: Option<String>,
    /// ISO date (YYYY-MM-DD); required for ratable_over_time
    #[pyo3(get, set)]
    pub(crate) recognition_end: Option<String>,
}

#[pymethods]
impl PerformanceObligationInput {
    #[new]
    #[pyo3(signature = (
        description,
        allocated_amount,
        recognition_method,
        standalone_selling_price=None,
        recognition_start=None,
        recognition_end=None,
    ))]
    fn new(
        description: String,
        allocated_amount: String,
        recognition_method: String,
        standalone_selling_price: Option<String>,
        recognition_start: Option<String>,
        recognition_end: Option<String>,
    ) -> Self {
        Self {
            description,
            allocated_amount,
            recognition_method,
            standalone_selling_price,
            recognition_start,
            recognition_end,
        }
    }
}

impl PerformanceObligationInput {
    fn into_core(self) -> PyResult<stateset_core::CreatePerformanceObligation> {
        Ok(stateset_core::CreatePerformanceObligation {
            description: self.description,
            standalone_selling_price: self
                .standalone_selling_price
                .as_deref()
                .map(|s| parse_decimal_py(s, "standalone_selling_price"))
                .transpose()?,
            allocated_amount: parse_decimal_py(&self.allocated_amount, "allocated_amount")?,
            recognition_method: parse_recognition_method_py(
                &self.recognition_method,
                self.recognition_start.as_deref(),
                self.recognition_end.as_deref(),
            )?,
        })
    }
}

/// A performance obligation. Money values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PerformanceObligation {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) contract_id: String,
    #[pyo3(get)]
    pub(crate) description: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) standalone_selling_price: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) allocated_amount: String,
    /// point_in_time, ratable_over_time, milestone
    #[pyo3(get)]
    pub(crate) recognition_method: String,
    /// ISO date (YYYY-MM-DD); set for ratable_over_time
    #[pyo3(get)]
    pub(crate) recognition_start: Option<String>,
    /// ISO date (YYYY-MM-DD); set for ratable_over_time
    #[pyo3(get)]
    pub(crate) recognition_end: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) recognized_amount: String,
    /// Exact decimal string: allocated_amount - recognized_amount
    #[pyo3(get)]
    pub(crate) deferred_amount: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::PerformanceObligation> for PerformanceObligation {
    fn from(o: stateset_core::PerformanceObligation) -> Self {
        let deferred = o.deferred_amount();
        let (method, start, end) = recognition_method_parts(o.recognition_method);
        Self {
            id: o.id.to_string(),
            contract_id: o.contract_id.to_string(),
            description: o.description,
            standalone_selling_price: o.standalone_selling_price.map(|d| d.to_string()),
            allocated_amount: o.allocated_amount.to_string(),
            recognition_method: method,
            recognition_start: start,
            recognition_end: end,
            recognized_amount: o.recognized_amount.to_string(),
            deferred_amount: deferred.to_string(),
            created_at: o.created_at.to_rfc3339(),
            updated_at: o.updated_at.to_rfc3339(),
        }
    }
}

/// A revenue contract (ASC 606). Money values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RevenueContract {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) contract_number: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) invoice_id: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) transaction_price: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    /// draft, active, completed, cancelled
    #[pyo3(get)]
    pub(crate) status: String,
    /// ISO date (YYYY-MM-DD)
    #[pyo3(get)]
    pub(crate) effective_date: String,
    #[pyo3(get)]
    pub(crate) obligations: Vec<PerformanceObligation>,
    /// Exact decimal string: total recognized across obligations
    #[pyo3(get)]
    pub(crate) total_recognized: String,
    /// Exact decimal string: transaction_price - total_recognized
    #[pyo3(get)]
    pub(crate) deferred_balance: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::RevenueContract> for RevenueContract {
    fn from(c: stateset_core::RevenueContract) -> Self {
        let total_recognized = c.total_recognized();
        let deferred_balance = c.deferred_balance();
        Self {
            id: c.id.to_string(),
            contract_number: c.contract_number,
            customer_id: c.customer_id.to_string(),
            order_id: c.order_id.map(|id| id.to_string()),
            invoice_id: c.invoice_id.map(|id| id.to_string()),
            transaction_price: c.transaction_price.to_string(),
            currency: c.currency.to_string(),
            status: format!("{}", c.status),
            effective_date: c.effective_date.to_string(),
            obligations: c.obligations.into_iter().map(Into::into).collect(),
            total_recognized: total_recognized.to_string(),
            deferred_balance: deferred_balance.to_string(),
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

/// One entry in a revenue recognition schedule.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RevenueScheduleEntry {
    #[pyo3(get)]
    pub(crate) period: u32,
    /// ISO date (YYYY-MM-DD): first day of the entry's month
    #[pyo3(get)]
    pub(crate) period_start: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) amount: String,
    /// deferred or recognized
    #[pyo3(get)]
    pub(crate) status: String,
}

impl From<stateset_core::RevenueScheduleEntry> for RevenueScheduleEntry {
    fn from(e: stateset_core::RevenueScheduleEntry) -> Self {
        Self {
            period: e.period,
            period_start: e.period_start.to_string(),
            amount: e.amount.to_string(),
            status: format!("{}", e.status),
        }
    }
}

/// A revenue recognition schedule for an obligation.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RevenueSchedule {
    #[pyo3(get)]
    pub(crate) obligation_id: String,
    /// point_in_time, ratable_over_time, milestone
    #[pyo3(get)]
    pub(crate) method: String,
    /// ISO date (YYYY-MM-DD); set for ratable_over_time
    #[pyo3(get)]
    pub(crate) recognition_start: Option<String>,
    /// ISO date (YYYY-MM-DD); set for ratable_over_time
    #[pyo3(get)]
    pub(crate) recognition_end: Option<String>,
    #[pyo3(get)]
    pub(crate) entries: Vec<RevenueScheduleEntry>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) total_amount: String,
    /// Exact decimal string: sum of recognized entries
    #[pyo3(get)]
    pub(crate) recognized_total: String,
    /// Exact decimal string: sum of deferred entries
    #[pyo3(get)]
    pub(crate) deferred_total: String,
}

impl From<stateset_core::RevenueSchedule> for RevenueSchedule {
    fn from(s: stateset_core::RevenueSchedule) -> Self {
        let recognized_total = s.recognized_total();
        let deferred_total = s.deferred_total();
        let (method, start, end) = recognition_method_parts(s.method);
        Self {
            obligation_id: s.obligation_id.to_string(),
            method,
            recognition_start: start,
            recognition_end: end,
            entries: s.entries.into_iter().map(Into::into).collect(),
            total_amount: s.total_amount.to_string(),
            recognized_total: recognized_total.to_string(),
            deferred_total: deferred_total.to_string(),
        }
    }
}

/// Revenue recognition (ASC 606) operations. Money is exchanged as exact
/// decimal strings; dates as ISO strings; enums as snake_case strings.
#[pyclass]
pub struct RevenueRecognition {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl RevenueRecognition {
    /// Whether the revenue-recognition backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.revenue_recognition().is_supported())
    }

    /// Create a revenue contract with its performance obligations.
    #[pyo3(signature = (
        customer_id,
        transaction_price,
        effective_date,
        obligations,
        contract_number=None,
        order_id=None,
        invoice_id=None,
        currency=None,
    ))]
    fn create_contract(
        &self,
        customer_id: String,
        transaction_price: String,
        effective_date: String,
        obligations: Vec<PerformanceObligationInput>,
        contract_number: Option<String>,
        order_id: Option<String>,
        invoice_id: Option<String>,
        currency: Option<String>,
    ) -> PyResult<RevenueContract> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let customer_id: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let currency = currency
            .map(|s| {
                s.parse::<CurrencyCode>()
                    .map_err(|_| PyValueError::new_err("Invalid currency code"))
            })
            .transpose()?;
        let obligations = obligations
            .into_iter()
            .map(PerformanceObligationInput::into_core)
            .collect::<PyResult<Vec<_>>>()?;
        let contract = commerce
            .revenue_recognition()
            .create_contract(stateset_core::CreateRevenueContract {
                contract_number,
                customer_id,
                order_id: parse_optional_uuid_py(order_id, "order_id")?,
                invoice_id: parse_optional_uuid_py(invoice_id, "invoice_id")?,
                transaction_price: parse_decimal_py(&transaction_price, "transaction_price")?,
                currency,
                effective_date: parse_iso_date_py(&effective_date, "effective_date")?,
                obligations,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create revenue contract: {}", e))
            })?;
        Ok(contract.into())
    }

    /// Get a revenue contract (with obligations) by ID.
    fn get_contract(&self, id: String) -> PyResult<Option<RevenueContract>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let contract = commerce.revenue_recognition().get_contract(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get revenue contract: {}", e))
        })?;
        Ok(contract.map(Into::into))
    }

    /// List revenue contracts matching the filter.
    #[pyo3(signature = (
        customer_id=None,
        order_id=None,
        invoice_id=None,
        status=None,
        effective_from=None,
        effective_to=None,
        search=None,
        limit=None,
        offset=None,
    ))]
    fn list_contracts(
        &self,
        customer_id: Option<String>,
        order_id: Option<String>,
        invoice_id: Option<String>,
        status: Option<String>,
        effective_from: Option<String>,
        effective_to: Option<String>,
        search: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<RevenueContract>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let filter = stateset_core::RevenueContractFilter {
            customer_id: parse_optional_uuid_py(customer_id, "customer_id")?,
            order_id: parse_optional_uuid_py(order_id, "order_id")?,
            invoice_id: parse_optional_uuid_py(invoice_id, "invoice_id")?,
            status: status
                .map(|s| {
                    s.parse::<stateset_core::RevenueContractStatus>()
                        .map_err(|_| PyValueError::new_err("Invalid revenue contract status"))
                })
                .transpose()?,
            effective_from: effective_from
                .as_deref()
                .map(|s| parse_iso_date_py(s, "effective_from"))
                .transpose()?,
            effective_to: effective_to
                .as_deref()
                .map(|s| parse_iso_date_py(s, "effective_to"))
                .transpose()?,
            search,
            limit,
            offset,
            after_cursor: None,
        };
        let contracts = commerce.revenue_recognition().list_contracts(filter).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list revenue contracts: {}", e))
        })?;
        Ok(contracts.into_iter().map(Into::into).collect())
    }

    /// Update a revenue contract (status transitions are guarded).
    #[pyo3(signature = (id, order_id=None, invoice_id=None, status=None, effective_date=None))]
    fn update_contract(
        &self,
        id: String,
        order_id: Option<String>,
        invoice_id: Option<String>,
        status: Option<String>,
        effective_date: Option<String>,
    ) -> PyResult<RevenueContract> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let status = status
            .map(|s| {
                s.parse::<stateset_core::RevenueContractStatus>()
                    .map_err(|_| PyValueError::new_err("Invalid revenue contract status"))
            })
            .transpose()?;
        let contract = commerce
            .revenue_recognition()
            .update_contract(
                uuid,
                stateset_core::UpdateRevenueContract {
                    order_id: parse_optional_uuid_py(order_id, "order_id")?,
                    invoice_id: parse_optional_uuid_py(invoice_id, "invoice_id")?,
                    status,
                    effective_date: effective_date
                        .as_deref()
                        .map(|s| parse_iso_date_py(s, "effective_date"))
                        .transpose()?,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update revenue contract: {}", e))
            })?;
        Ok(contract.into())
    }

    /// List the performance obligations under a contract.
    fn list_obligations(&self, contract_id: String) -> PyResult<Vec<PerformanceObligation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            contract_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let obligations = commerce
            .revenue_recognition()
            .list_obligations(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list obligations: {}", e)))?;
        Ok(obligations.into_iter().map(Into::into).collect())
    }

    /// Generate and persist the recognition schedule for an obligation.
    fn generate_schedule(&self, obligation_id: String) -> PyResult<RevenueSchedule> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            obligation_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let schedule = commerce
            .revenue_recognition()
            .generate_schedule(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to generate schedule: {}", e)))?;
        Ok(schedule.into())
    }

    /// Get the persisted recognition schedule for an obligation, if generated.
    fn get_schedule(&self, obligation_id: String) -> PyResult<Option<RevenueSchedule>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            obligation_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let schedule = commerce
            .revenue_recognition()
            .get_schedule(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get schedule: {}", e)))?;
        Ok(schedule.map(Into::into))
    }

    /// Recognize deferred entries with a period start on or before `through`
    /// (ISO date, YYYY-MM-DD).
    fn recognize(&self, obligation_id: String, through: String) -> PyResult<RevenueSchedule> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            obligation_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let through = parse_iso_date_py(&through, "through")?;
        let schedule = commerce
            .revenue_recognition()
            .recognize_period(uuid, through)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to recognize revenue: {}", e)))?;
        Ok(schedule.into())
    }
}
