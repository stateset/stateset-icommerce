#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Credit Management Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CreditAccount {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) credit_limit: f64,
    #[pyo3(get)]
    pub(crate) credit_limit_exact: String,
    #[pyo3(get)]
    pub(crate) current_balance: f64,
    #[pyo3(get)]
    pub(crate) current_balance_exact: String,
    #[pyo3(get)]
    pub(crate) available_credit: f64,
    #[pyo3(get)]
    pub(crate) available_credit_exact: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) payment_terms: Option<String>,
}

impl TryFrom<stateset_core::CreditAccount> for CreditAccount {
    type Error = PyErr;

    fn try_from(a: stateset_core::CreditAccount) -> PyResult<Self> {
        let credit_limit_exact = a.credit_limit.to_string();
        let current_balance_exact = a.current_balance.to_string();
        let available_credit_exact = a.available_credit.to_string();
        Ok(Self {
            id: a.id.to_string(),
            customer_id: a.customer_id.to_string(),
            credit_limit: to_f64_result(a.credit_limit, "credit limit")?,
            credit_limit_exact,
            current_balance: to_f64_result(a.current_balance, "current balance")?,
            current_balance_exact,
            available_credit: to_f64_result(a.available_credit, "available credit")?,
            available_credit_exact,
            status: format!("{:?}", a.status),
            payment_terms: a.payment_terms,
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CreditCheckResult {
    #[pyo3(get)]
    pub(crate) approved: bool,
    #[pyo3(get)]
    pub(crate) reason: Option<String>,
    #[pyo3(get)]
    pub(crate) available_credit: f64,
    #[pyo3(get)]
    pub(crate) available_credit_exact: String,
    #[pyo3(get)]
    pub(crate) requires_approval: bool,
}

impl TryFrom<stateset_core::CreditCheckResult> for CreditCheckResult {
    type Error = PyErr;

    fn try_from(r: stateset_core::CreditCheckResult) -> PyResult<Self> {
        let available_credit_exact = r.available_credit.to_string();
        Ok(Self {
            approved: r.approved,
            reason: r.reason.map(|r| format!("{:?}", r)),
            available_credit: to_f64_result(r.available_credit, "available credit")?,
            available_credit_exact,
            requires_approval: r.requires_approval,
        })
    }
}

// ============================================================================
// Credit Management API
// ============================================================================

#[pyclass]
pub struct CreditApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl CreditApi {
    #[pyo3(signature = (customer_id, credit_limit, payment_terms=None))]
    fn create_credit_account(
        &self,
        customer_id: String,
        credit_limit: &Bound<'_, PyAny>,
        payment_terms: Option<String>,
    ) -> PyResult<CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = customer_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let account = commerce
            .credit()
            .create_credit_account(stateset_core::CreateCreditAccount {
                customer_id: uuid,
                credit_limit: parse_decimal_any(credit_limit, "credit_limit")?,
                payment_terms,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    fn get_credit_account_by_customer(
        &self,
        customer_id: String,
    ) -> PyResult<Option<CreditAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = customer_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let account = commerce
            .credit()
            .get_credit_account_by_customer(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(account)
    }

    fn check_credit(
        &self,
        customer_id: String,
        order_amount: &Bound<'_, PyAny>,
    ) -> PyResult<CreditCheckResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = customer_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let result = commerce
            .credit()
            .check_credit(uuid, parse_decimal_any(order_amount, "order_amount")?)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(result)
    }

    fn adjust_credit_limit(
        &self,
        customer_id: String,
        new_limit: &Bound<'_, PyAny>,
        reason: String,
    ) -> PyResult<CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = customer_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let account = commerce
            .credit()
            .adjust_credit_limit(uuid, parse_decimal_any(new_limit, "new_limit")?, &reason)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    fn get_over_limit_customers(&self) -> PyResult<Vec<CreditAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let accounts = commerce
            .credit()
            .get_over_limit_customers()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(accounts)
    }

    /// Get a credit account by ID.
    fn get_credit_account(&self, id: String) -> PyResult<Option<CreditAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let account = commerce
            .credit()
            .get_credit_account(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(account)
    }

    /// List credit accounts with optional filtering.
    #[pyo3(signature = (customer_id=None, status=None, over_limit=None, limit=None, offset=None))]
    fn list_credit_accounts(
        &self,
        customer_id: Option<String>,
        status: Option<String>,
        over_limit: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CreditAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::CreditAccountStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid credit status: {s}")))
            })
            .transpose()?;
        let accounts = commerce
            .credit()
            .list_credit_accounts(stateset_core::CreditAccountFilter {
                customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?
                    .map(Into::into),
                status: parsed_status,
                risk_rating: None,
                over_limit,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(accounts)
    }

    /// Suspend a customer's credit account.
    fn suspend_credit_account(
        &self,
        customer_id: String,
        reason: String,
    ) -> PyResult<CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let account = commerce
            .credit()
            .suspend_credit_account(uuid.into(), &reason)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    /// Reactivate a suspended customer credit account.
    fn reactivate_credit_account(&self, customer_id: String) -> PyResult<CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let account = commerce
            .credit()
            .reactivate_credit_account(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    /// Update a credit account's limit, status, payment terms, risk rating, or notes.
    #[pyo3(signature = (id, credit_limit=None, status=None, payment_terms=None, risk_rating=None, notes=None))]
    fn update_credit_account(
        &self,
        id: String,
        credit_limit: Option<String>,
        status: Option<String>,
        payment_terms: Option<String>,
        risk_rating: Option<String>,
        notes: Option<String>,
    ) -> PyResult<CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let credit_id: stateset_core::CreditId =
            id.parse().map_err(|_| PyValueError::new_err("Invalid credit account UUID"))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.trim()
                    .parse::<stateset_core::CreditAccountStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid credit status: {s}")))
            })
            .transpose()?;
        let parsed_risk = risk_rating
            .as_deref()
            .map(|r| {
                r.trim()
                    .parse::<stateset_core::RiskRating>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid risk_rating: {r}")))
            })
            .transpose()?;
        let account = commerce
            .credit()
            .update_credit_account(
                credit_id,
                stateset_core::UpdateCreditAccount {
                    credit_limit: parse_decimal_arg(credit_limit.as_deref(), "credit_limit")?,
                    status: parsed_status,
                    payment_terms,
                    risk_rating: parsed_risk,
                    notes,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    /// Reserve credit against an order (exact decimal string amount).
    fn reserve_credit(
        &self,
        customer_id: String,
        order_id: String,
        amount: String,
    ) -> PyResult<CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id: stateset_core::CustomerId =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let ord_id: stateset_core::OrderId =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let account = commerce
            .credit()
            .reserve_credit(cust_id, ord_id, parse_decimal_py(&amount, "amount")?)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    /// Release a previously reserved credit hold for an order.
    fn release_credit_reservation(
        &self,
        customer_id: String,
        order_id: String,
    ) -> PyResult<CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id: stateset_core::CustomerId =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let ord_id: stateset_core::OrderId =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let account = commerce
            .credit()
            .release_credit_reservation(cust_id, ord_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    /// Charge a customer's credit balance for an order.
    fn charge_credit(
        &self,
        customer_id: String,
        order_id: String,
        amount: String,
    ) -> PyResult<CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id: stateset_core::CustomerId =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let ord_id: stateset_core::OrderId =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let account = commerce
            .credit()
            .charge_credit(cust_id, ord_id, parse_decimal_py(&amount, "amount")?)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    /// Apply a payment against a customer's credit balance.
    #[pyo3(signature = (customer_id, amount, reference_id=None))]
    fn apply_payment(
        &self,
        customer_id: String,
        amount: String,
        reference_id: Option<String>,
    ) -> PyResult<CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id: stateset_core::CustomerId =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let account = commerce
            .credit()
            .apply_payment(
                cust_id,
                parse_decimal_py(&amount, "amount")?,
                parse_optional_uuid(reference_id.as_deref(), "reference_id")?,
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    /// Place a credit hold on a customer (optionally scoped to an order).
    #[pyo3(signature = (customer_id, hold_type, hold_amount, reason, order_id=None, placed_by=None))]
    fn place_hold(
        &self,
        customer_id: String,
        hold_type: String,
        hold_amount: String,
        reason: String,
        order_id: Option<String>,
        placed_by: Option<String>,
    ) -> PyResult<CreditHold> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id: stateset_core::CustomerId =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let parsed_type = hold_type
            .trim()
            .parse::<stateset_core::CreditHoldType>()
            .map_err(|_| PyValueError::new_err(format!("Invalid hold_type: {hold_type}")))?;
        let hold = commerce
            .credit()
            .place_hold(stateset_core::PlaceCreditHold {
                customer_id: cust_id,
                order_id: parse_optional_uuid(order_id.as_deref(), "order_id")?.map(Into::into),
                hold_type: parsed_type,
                hold_amount: parse_decimal_py(&hold_amount, "hold_amount")?,
                reason,
                placed_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(hold.into())
    }

    /// Get a credit hold by ID.
    fn get_hold(&self, id: String) -> PyResult<Option<CreditHold>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "credit_hold")?;
        let hold =
            commerce.credit().get_hold(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(hold.map(Into::into))
    }

    /// List credit holds with optional filters.
    #[pyo3(signature = (customer_id=None, order_id=None, hold_type=None, status=None, limit=None, offset=None))]
    fn list_holds(
        &self,
        customer_id: Option<String>,
        order_id: Option<String>,
        hold_type: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CreditHold>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_type = hold_type
            .as_deref()
            .map(|t| {
                t.trim()
                    .parse::<stateset_core::CreditHoldType>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid hold_type: {t}")))
            })
            .transpose()?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.trim()
                    .parse::<stateset_core::CreditHoldStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid hold status: {s}")))
            })
            .transpose()?;
        let holds = commerce
            .credit()
            .list_holds(stateset_core::CreditHoldFilter {
                customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?
                    .map(Into::into),
                order_id: parse_optional_uuid(order_id.as_deref(), "order_id")?.map(Into::into),
                hold_type: parsed_type,
                status: parsed_status,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(holds.into_iter().map(Into::into).collect())
    }

    /// Release an active credit hold.
    #[pyo3(signature = (hold_id, released_by=None, release_notes=None))]
    fn release_hold(
        &self,
        hold_id: String,
        released_by: Option<String>,
        release_notes: Option<String>,
    ) -> PyResult<CreditHold> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let hold = commerce
            .credit()
            .release_hold(stateset_core::ReleaseCreditHold {
                hold_id: parse_uuid_str(&hold_id, "hold_id")?,
                released_by,
                release_notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(hold.into())
    }

    /// List all active credit holds for a customer.
    fn get_active_holds(&self, customer_id: String) -> PyResult<Vec<CreditHold>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id: stateset_core::CustomerId =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let holds = commerce
            .credit()
            .get_active_holds(cust_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(holds.into_iter().map(Into::into).collect())
    }

    /// List all credit holds attached to an order.
    fn get_holds_for_order(&self, order_id: String) -> PyResult<Vec<CreditHold>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id: stateset_core::OrderId =
            order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let holds = commerce
            .credit()
            .get_holds_for_order(ord_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(holds.into_iter().map(Into::into).collect())
    }

    /// Submit a B2B credit application.
    #[pyo3(signature = (customer_id, requested_limit, business_name=None, tax_id=None, years_in_business=None, annual_revenue=None, bank_reference=None, trade_references=None))]
    #[allow(clippy::too_many_arguments)]
    fn submit_application(
        &self,
        customer_id: String,
        requested_limit: String,
        business_name: Option<String>,
        tax_id: Option<String>,
        years_in_business: Option<i32>,
        annual_revenue: Option<String>,
        bank_reference: Option<String>,
        trade_references: Option<String>,
    ) -> PyResult<CreditApplication> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id: stateset_core::CustomerId =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let app = commerce
            .credit()
            .submit_application(stateset_core::SubmitCreditApplication {
                customer_id: cust_id,
                requested_limit: parse_decimal_py(&requested_limit, "requested_limit")?,
                business_name,
                tax_id,
                years_in_business,
                annual_revenue: parse_decimal_arg(annual_revenue.as_deref(), "annual_revenue")?,
                bank_reference,
                trade_references,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(app.into())
    }

    /// Get a credit application by ID.
    fn get_application(&self, id: String) -> PyResult<Option<CreditApplication>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "credit_application")?;
        let app = commerce
            .credit()
            .get_application(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(app.map(Into::into))
    }

    /// List credit applications with optional filters.
    #[pyo3(signature = (customer_id=None, status=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_applications(
        &self,
        customer_id: Option<String>,
        status: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CreditApplication>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.trim()
                    .parse::<stateset_core::CreditApplicationStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid application status: {s}")))
            })
            .transpose()?;
        let apps = commerce
            .credit()
            .list_applications(stateset_core::CreditApplicationFilter {
                customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?
                    .map(Into::into),
                status: parsed_status,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(apps.into_iter().map(Into::into).collect())
    }

    /// Review (approve/deny/request info on) a credit application.
    #[pyo3(signature = (application_id, status, reviewed_by, approved_limit=None, decision_notes=None))]
    fn review_application(
        &self,
        application_id: String,
        status: String,
        reviewed_by: String,
        approved_limit: Option<String>,
        decision_notes: Option<String>,
    ) -> PyResult<CreditApplication> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .trim()
            .parse::<stateset_core::CreditApplicationStatus>()
            .map_err(|_| PyValueError::new_err(format!("Invalid application status: {status}")))?;
        let app = commerce
            .credit()
            .review_application(stateset_core::ReviewCreditApplication {
                application_id: parse_uuid_str(&application_id, "application_id")?,
                approved_limit: parse_decimal_arg(approved_limit.as_deref(), "approved_limit")?,
                status: parsed_status,
                reviewed_by,
                decision_notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(app.into())
    }

    /// Withdraw a pending credit application.
    fn withdraw_application(&self, id: String) -> PyResult<CreditApplication> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "credit_application")?;
        let app = commerce
            .credit()
            .withdraw_application(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(app.into())
    }

    /// Record a credit account ledger transaction.
    #[pyo3(signature = (customer_id, transaction_type, amount, reference_type=None, reference_id=None, notes=None))]
    fn record_transaction(
        &self,
        customer_id: String,
        transaction_type: String,
        amount: String,
        reference_type: Option<String>,
        reference_id: Option<String>,
        notes: Option<String>,
    ) -> PyResult<CreditTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id: stateset_core::CustomerId =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let tx_type =
            transaction_type.trim().parse::<stateset_core::CreditTransactionType>().map_err(
                |_| PyValueError::new_err(format!("Invalid transaction_type: {transaction_type}")),
            )?;
        let tx = commerce
            .credit()
            .record_transaction(stateset_core::RecordCreditTransaction {
                customer_id: cust_id,
                transaction_type: tx_type,
                amount: parse_decimal_py(&amount, "amount")?,
                reference_type,
                reference_id: parse_optional_uuid(reference_id.as_deref(), "reference_id")?,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(tx.into())
    }

    /// List credit transactions with optional filters.
    #[pyo3(signature = (customer_id=None, transaction_type=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_transactions(
        &self,
        customer_id: Option<String>,
        transaction_type: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CreditTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let tx_type = transaction_type
            .as_deref()
            .map(|t| {
                t.trim()
                    .parse::<stateset_core::CreditTransactionType>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid transaction_type: {t}")))
            })
            .transpose()?;
        let txs = commerce
            .credit()
            .list_transactions(stateset_core::CreditTransactionFilter {
                customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?
                    .map(Into::into),
                transaction_type: tx_type,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(txs.into_iter().map(Into::into).collect())
    }

    /// Get a customer's credit summary.
    fn get_customer_summary(&self, customer_id: String) -> PyResult<Option<CustomerCreditSummary>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id: stateset_core::CustomerId =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let summary = commerce
            .credit()
            .get_customer_summary(cust_id)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(summary.map(Into::into))
    }

    /// Get credit aging report across all credit accounts.
    fn get_aging_report(&self) -> PyResult<Vec<CreditAgingEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let report = commerce
            .credit()
            .get_aging_report()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(report
            .into_iter()
            .map(|(customer_id, bucket)| CreditAgingEntry {
                customer_id: customer_id.to_string(),
                current: bucket.current.to_string(),
                days_1_30: bucket.days_1_30.to_string(),
                days_31_60: bucket.days_31_60.to_string(),
                days_61_90: bucket.days_61_90.to_string(),
                days_over_90: bucket.days_over_90.to_string(),
                total: bucket.total.to_string(),
            })
            .collect())
    }
}

/// Credit hold placed on a customer or order.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CreditHold {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) hold_type: String,
    #[pyo3(get)]
    pub(crate) hold_amount: String,
    #[pyo3(get)]
    pub(crate) reason: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) placed_by: Option<String>,
    #[pyo3(get)]
    pub(crate) placed_at: String,
    #[pyo3(get)]
    pub(crate) released_by: Option<String>,
    #[pyo3(get)]
    pub(crate) released_at: Option<String>,
    #[pyo3(get)]
    pub(crate) release_notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::CreditHold> for CreditHold {
    fn from(v: stateset_core::CreditHold) -> Self {
        Self {
            id: v.id.to_string(),
            customer_id: v.customer_id.to_string(),
            order_id: v.order_id.map(|id| id.to_string()),
            hold_type: v.hold_type.to_string(),
            hold_amount: v.hold_amount.to_string(),
            reason: v.reason,
            status: v.status.to_string(),
            placed_by: v.placed_by,
            placed_at: v.placed_at.to_rfc3339(),
            released_by: v.released_by,
            released_at: v.released_at.map(|d| d.to_rfc3339()),
            release_notes: v.release_notes,
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

/// B2B credit limit application.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CreditApplication {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) application_number: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) requested_limit: String,
    #[pyo3(get)]
    pub(crate) approved_limit: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) business_name: Option<String>,
    #[pyo3(get)]
    pub(crate) tax_id: Option<String>,
    #[pyo3(get)]
    pub(crate) years_in_business: Option<i32>,
    #[pyo3(get)]
    pub(crate) annual_revenue: Option<String>,
    #[pyo3(get)]
    pub(crate) bank_reference: Option<String>,
    #[pyo3(get)]
    pub(crate) trade_references: Option<String>,
    #[pyo3(get)]
    pub(crate) submitted_at: String,
    #[pyo3(get)]
    pub(crate) reviewed_by: Option<String>,
    #[pyo3(get)]
    pub(crate) reviewed_at: Option<String>,
    #[pyo3(get)]
    pub(crate) decision_notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::CreditApplication> for CreditApplication {
    fn from(v: stateset_core::CreditApplication) -> Self {
        Self {
            id: v.id.to_string(),
            application_number: v.application_number,
            customer_id: v.customer_id.to_string(),
            requested_limit: v.requested_limit.to_string(),
            approved_limit: v.approved_limit.map(|d| d.to_string()),
            status: v.status.to_string(),
            business_name: v.business_name,
            tax_id: v.tax_id,
            years_in_business: v.years_in_business,
            annual_revenue: v.annual_revenue.map(|d| d.to_string()),
            bank_reference: v.bank_reference,
            trade_references: v.trade_references,
            submitted_at: v.submitted_at.to_rfc3339(),
            reviewed_by: v.reviewed_by,
            reviewed_at: v.reviewed_at.map(|d| d.to_rfc3339()),
            decision_notes: v.decision_notes,
            created_at: v.created_at.to_rfc3339(),
            updated_at: v.updated_at.to_rfc3339(),
        }
    }
}

/// Credit account ledger transaction.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CreditTransaction {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) transaction_type: String,
    #[pyo3(get)]
    pub(crate) amount: String,
    #[pyo3(get)]
    pub(crate) running_balance: String,
    #[pyo3(get)]
    pub(crate) reference_type: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::CreditTransaction> for CreditTransaction {
    fn from(v: stateset_core::CreditTransaction) -> Self {
        Self {
            id: v.id.to_string(),
            customer_id: v.customer_id.to_string(),
            transaction_type: v.transaction_type.to_string(),
            amount: v.amount.to_string(),
            running_balance: v.running_balance.to_string(),
            reference_type: v.reference_type,
            reference_id: v.reference_id.map(|id| id.to_string()),
            notes: v.notes,
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

/// Consolidated customer credit account summary.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CustomerCreditSummary {
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) credit_limit: String,
    #[pyo3(get)]
    pub(crate) current_balance: String,
    #[pyo3(get)]
    pub(crate) available_credit: String,
    #[pyo3(get)]
    pub(crate) oldest_due_date: Option<String>,
    #[pyo3(get)]
    pub(crate) days_past_due: i32,
    #[pyo3(get)]
    pub(crate) hold_count: i32,
}

impl From<stateset_core::CustomerCreditSummary> for CustomerCreditSummary {
    fn from(v: stateset_core::CustomerCreditSummary) -> Self {
        Self {
            customer_id: v.customer_id.to_string(),
            credit_limit: v.credit_limit.to_string(),
            current_balance: v.current_balance.to_string(),
            available_credit: v.available_credit.to_string(),
            oldest_due_date: v.oldest_due_date.map(|d| d.to_rfc3339()),
            days_past_due: v.days_past_due,
            hold_count: v.hold_count,
        }
    }
}

/// Per-customer credit aging bucket row.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CreditAgingEntry {
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) current: String,
    #[pyo3(get)]
    pub(crate) days_1_30: String,
    #[pyo3(get)]
    pub(crate) days_31_60: String,
    #[pyo3(get)]
    pub(crate) days_61_90: String,
    #[pyo3(get)]
    pub(crate) days_over_90: String,
    #[pyo3(get)]
    pub(crate) total: String,
}
