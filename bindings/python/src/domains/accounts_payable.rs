#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Accounts Payable Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Bill {
    #[pyo3(get)]
    pub(crate) created_by: Option<String>,
    #[pyo3(get)]
    pub(crate) approved_by: Option<String>,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) bill_number: String,
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    #[pyo3(get)]
    pub(crate) total_amount: f64,
    #[pyo3(get)]
    pub(crate) total_amount_exact: String,
    #[pyo3(get)]
    pub(crate) amount_paid: f64,
    #[pyo3(get)]
    pub(crate) amount_paid_exact: String,
    #[pyo3(get)]
    pub(crate) amount_due: f64,
    #[pyo3(get)]
    pub(crate) amount_due_exact: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) due_date: String,
    #[pyo3(get)]
    pub(crate) match_override_reason: Option<String>,
}

impl TryFrom<stateset_core::Bill> for Bill {
    type Error = PyErr;

    fn try_from(b: stateset_core::Bill) -> PyResult<Self> {
        let total_amount_exact = b.total_amount.to_string();
        let amount_paid_exact = b.amount_paid.to_string();
        let amount_due_exact = b.amount_due.to_string();
        Ok(Self {
            id: b.id.to_string(),
            created_by: b.created_by,
            approved_by: b.approved_by,
            currency: b.currency.to_string(),
            match_override_reason: b.match_override_reason,
            bill_number: b.bill_number,
            supplier_id: b.supplier_id.to_string(),
            total_amount: to_f64_result(b.total_amount, "bill total amount")?,
            total_amount_exact,
            amount_paid: to_f64_result(b.amount_paid, "bill amount paid")?,
            amount_paid_exact,
            amount_due: to_f64_result(b.amount_due, "bill amount due")?,
            amount_due_exact,
            status: format!("{:?}", b.status),
            due_date: b.due_date.to_rfc3339(),
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ApAgingSummary {
    #[pyo3(get)]
    pub(crate) current: f64,
    #[pyo3(get)]
    pub(crate) days_1_30: f64,
    #[pyo3(get)]
    pub(crate) days_31_60: f64,
    #[pyo3(get)]
    pub(crate) days_61_90: f64,
    #[pyo3(get)]
    pub(crate) days_over_90: f64,
    #[pyo3(get)]
    pub(crate) total: f64,
    #[pyo3(get)]
    pub(crate) total_exact: String,
}

impl TryFrom<stateset_core::ApAgingSummary> for ApAgingSummary {
    type Error = PyErr;

    fn try_from(s: stateset_core::ApAgingSummary) -> PyResult<Self> {
        let total_exact = s.total.to_string();
        Ok(Self {
            current: to_f64_result(s.current, "accounts payable aging current")?,
            days_1_30: to_f64_result(s.days_1_30, "accounts payable aging 1-30 days")?,
            days_31_60: to_f64_result(s.days_31_60, "accounts payable aging 31-60 days")?,
            days_61_90: to_f64_result(s.days_61_90, "accounts payable aging 61-90 days")?,
            days_over_90: to_f64_result(s.days_over_90, "accounts payable aging over 90 days")?,
            total: to_f64_result(s.total, "accounts payable aging total")?,
            total_exact,
        })
    }
}

// ============================================================================
// Accounts Payable API
// ============================================================================

#[pyclass]
pub struct AccountsPayableApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl AccountsPayableApi {
    #[pyo3(signature=(supplier_id,due_date,created_by=None))]
    fn create_bill(
        &self,
        supplier_id: String,
        due_date: String,
        created_by: Option<String>,
    ) -> PyResult<Bill> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = supplier_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let due = chrono::DateTime::parse_from_rfc3339(&due_date)
            .map_err(|_| PyValueError::new_err("Invalid due_date format"))?
            .with_timezone(&chrono::Utc);
        let bill = commerce
            .accounts_payable()
            .create_bill(stateset_core::CreateBill {
                supplier_id: uuid,
                created_by,
                due_date: due,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(bill)
    }

    fn get_bill(&self, id: String) -> PyResult<Option<Bill>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let bill = commerce
            .accounts_payable()
            .get_bill(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(bill)
    }

    fn list_bills(&self) -> PyResult<Vec<Bill>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bills = commerce
            .accounts_payable()
            .list_bills(Default::default())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(bills)
    }

    #[pyo3(signature=(id,override_reason=None,actor=None))]
    fn approve_bill(
        &self,
        id: String,
        override_reason: Option<String>,
        actor: Option<String>,
    ) -> PyResult<Bill> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let bill = if let Some(actor) = actor.as_deref() {
            commerce.accounts_payable().approve_bill_as(uuid, actor, override_reason.as_deref())
        } else {
            match override_reason.as_deref() {
                Some(reason) => {
                    commerce.accounts_payable().approve_bill_with_override(uuid, reason)
                }
                None => commerce.accounts_payable().approve_bill(uuid),
            }
        }
        .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(bill)
    }

    #[pyo3(signature = (id, amount, payment_method=None))]
    fn pay_bill(&self, id: String, amount: f64, payment_method: Option<String>) -> PyResult<Bill> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let pm = payment_method
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "check" => Ok(stateset_core::PaymentMethodAP::Check),
                "ach" => Ok(stateset_core::PaymentMethodAP::Ach),
                "wire" => Ok(stateset_core::PaymentMethodAP::Wire),
                "credit_card" => Ok(stateset_core::PaymentMethodAP::CreditCard),
                "cash" => Ok(stateset_core::PaymentMethodAP::Cash),
                "other" => Ok(stateset_core::PaymentMethodAP::Other),
                other => Err(unknown_variant(
                    "payment_method",
                    other,
                    &["check", "ach", "wire", "credit_card", "cash", "other"],
                )),
            })
            .transpose()?
            .unwrap_or(stateset_core::PaymentMethodAP::Check);
        let bill = commerce
            .accounts_payable()
            .pay_bill(
                uuid,
                stateset_core::PayBill {
                    amount: decimal_from_f64(amount, "amount")?,
                    payment_method: pm,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(bill)
    }

    fn get_aging_summary(&self) -> PyResult<ApAgingSummary> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let summary = commerce
            .accounts_payable()
            .get_aging_summary()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(summary)
    }

    fn get_overdue_bills(&self) -> PyResult<Vec<Bill>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bills = commerce
            .accounts_payable()
            .get_overdue_bills()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(bills)
    }

    /// Three-way match a bill against its purchase order and receipts.
    ///
    /// `tolerance_percent` is an exact decimal string (e.g. "5" for 5%);
    /// omit it for exact matching.
    #[pyo3(signature = (bill_id, tolerance_percent=None))]
    fn three_way_match(
        &self,
        bill_id: String,
        tolerance_percent: Option<String>,
    ) -> PyResult<ThreeWayMatchResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            bill_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let tolerance = tolerance_percent
            .map(|s| {
                s.parse::<Decimal>()
                    .map_err(|_| PyValueError::new_err("Invalid tolerance_percent decimal"))
            })
            .transpose()?;
        let result = commerce.accounts_payable().three_way_match(uuid, tolerance).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to three-way match bill: {}", e))
        })?;
        Ok(result.into())
    }

    /// Get a bill by its bill number.
    fn get_bill_by_number(&self, number: String) -> PyResult<Option<Bill>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bill = commerce
            .accounts_payable()
            .get_bill_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(bill)
    }

    /// Cancel a bill.
    fn cancel_bill(&self, id: String) -> PyResult<Bill> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let bill = commerce
            .accounts_payable()
            .cancel_bill(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(bill)
    }

    /// Mark a bill as disputed.
    fn dispute_bill(&self, id: String) -> PyResult<Bill> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let bill = commerce
            .accounts_payable()
            .dispute_bill(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(bill)
    }

    /// Resolve a bill dispute without bypassing its prior approval state.
    fn resolve_bill_dispute(&self, id: String) -> PyResult<Bill> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let bill = commerce
            .accounts_payable()
            .resolve_bill_dispute(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(bill)
    }

    /// Get line items for a bill.
    fn get_bill_items(&self, bill_id: String) -> PyResult<Vec<BillItem>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            bill_id.parse().map_err(|_| PyValueError::new_err("Invalid bill UUID"))?;
        let items = commerce
            .accounts_payable()
            .get_bill_items(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(items)
    }

    /// Count bills matching optional filters.
    #[pyo3(signature = (supplier_id=None, status=None, overdue_only=None))]
    fn count_bills(
        &self,
        supplier_id: Option<String>,
        status: Option<String>,
        overdue_only: Option<bool>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "draft" => Ok(stateset_core::BillStatus::Draft),
                "pending" => Ok(stateset_core::BillStatus::Pending),
                "approved" => Ok(stateset_core::BillStatus::Approved),
                "partially_paid" => Ok(stateset_core::BillStatus::PartiallyPaid),
                "paid" => Ok(stateset_core::BillStatus::Paid),
                "overdue" => Ok(stateset_core::BillStatus::Overdue),
                "cancelled" | "canceled" => Ok(stateset_core::BillStatus::Cancelled),
                "disputed" => Ok(stateset_core::BillStatus::Disputed),
                other => Err(unknown_variant(
                    "status",
                    other,
                    &[
                        "draft",
                        "pending",
                        "approved",
                        "partially_paid",
                        "paid",
                        "overdue",
                        "cancelled",
                        "disputed",
                    ],
                )),
            })
            .transpose()?;
        let count = commerce
            .accounts_payable()
            .count_bills(stateset_core::BillFilter {
                supplier_id: parse_optional_uuid(supplier_id.as_deref(), "supplier_id")?,
                status: parsed_status,
                overdue_only,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(count as u32)
    }

    /// Get bills due within the next `days` calendar days.
    fn get_bills_due_soon(&self, days: i32) -> PyResult<Vec<Bill>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bills = commerce
            .accounts_payable()
            .get_bills_due_soon(days)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(bills)
    }

    /// Create a supplier bill payment with explicit allocations.
    #[pyo3(signature = (
        supplier_id,
        amount,
        payment_method=None,
        allocations=None,
        payment_date=None,
        currency=None,
        reference_number=None,
        bank_account=None,
        check_number=None,
        memo=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn create_payment(
        &self,
        supplier_id: String,
        amount: f64,
        payment_method: Option<String>,
        allocations: Option<Vec<PaymentAllocationInput>>,
        payment_date: Option<String>,
        currency: Option<String>,
        reference_number: Option<String>,
        bank_account: Option<String>,
        check_number: Option<String>,
        memo: Option<String>,
    ) -> PyResult<BillPayment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let supp_uuid: uuid::Uuid =
            supplier_id.parse().map_err(|_| PyValueError::new_err("Invalid supplier UUID"))?;
        let pm = parse_ap_payment_method(payment_method.as_deref())?;
        let parsed_allocs = allocations
            .unwrap_or_default()
            .into_iter()
            .map(|a| {
                let bill_id = a
                    .bill_id
                    .parse()
                    .map_err(|_| PyValueError::new_err("Invalid bill UUID in allocation"))?;
                Ok(stateset_core::PaymentAllocationInput {
                    bill_id,
                    amount: decimal_from_f64(a.amount, "allocation amount")?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let payment = commerce
            .accounts_payable()
            .create_payment(stateset_core::CreateBillPayment {
                supplier_id: supp_uuid,
                payment_date: parse_optional_datetime(payment_date.as_deref(), "payment_date")?,
                payment_method: pm,
                amount: decimal_from_f64(amount, "amount")?,
                currency: parse_optional_currency(currency.as_deref(), "currency")?,
                reference_number,
                bank_account,
                check_number,
                memo,
                allocations: parsed_allocs,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(payment)
    }

    /// Get an AP bill payment by ID.
    fn get_payment(&self, id: String) -> PyResult<Option<BillPayment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let payment = commerce
            .accounts_payable()
            .get_payment(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(payment)
    }

    /// Void an AP bill payment, reversing its bill allocations.
    fn void_payment(&self, id: String) -> PyResult<BillPayment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let payment = commerce
            .accounts_payable()
            .void_payment(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(payment)
    }

    /// Create a scheduled payment run batching approved bills.
    #[pyo3(signature = (payment_date, bill_ids, payment_method=None, created_by=None, notes=None))]
    fn create_payment_run(
        &self,
        payment_date: String,
        bill_ids: Vec<String>,
        payment_method: Option<String>,
        created_by: Option<String>,
        notes: Option<String>,
    ) -> PyResult<PaymentRun> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let dt = chrono::DateTime::parse_from_rfc3339(&payment_date)
            .map_err(|_| PyValueError::new_err("Invalid payment_date RFC3339 format"))?
            .with_timezone(&chrono::Utc);
        let parsed_ids = bill_ids
            .into_iter()
            .map(|id| id.parse().map_err(|_| PyValueError::new_err("Invalid bill UUID")))
            .collect::<PyResult<Vec<uuid::Uuid>>>()?;
        let pm = parse_ap_payment_method(payment_method.as_deref())?;
        let run = commerce
            .accounts_payable()
            .create_payment_run(stateset_core::CreatePaymentRun {
                payment_date: dt,
                payment_method: pm,
                bill_ids: parsed_ids,
                created_by,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(run)
    }

    /// Get a payment run by ID.
    fn get_payment_run(&self, id: String) -> PyResult<Option<PaymentRun>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let run = commerce
            .accounts_payable()
            .get_payment_run(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(run)
    }

    /// List payment runs with optional filtering.
    #[pyo3(signature = (status=None, limit=None, offset=None))]
    fn list_payment_runs(
        &self,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PaymentRun>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "draft" => Ok(stateset_core::PaymentRunStatus::Draft),
                "pending" => Ok(stateset_core::PaymentRunStatus::Pending),
                "approved" => Ok(stateset_core::PaymentRunStatus::Approved),
                "processing" => Ok(stateset_core::PaymentRunStatus::Processing),
                "completed" => Ok(stateset_core::PaymentRunStatus::Completed),
                "cancelled" | "canceled" => Ok(stateset_core::PaymentRunStatus::Cancelled),
                other => Err(unknown_variant(
                    "status",
                    other,
                    &["draft", "pending", "approved", "processing", "completed", "cancelled"],
                )),
            })
            .transpose()?;
        let runs = commerce
            .accounts_payable()
            .list_payment_runs(stateset_core::PaymentRunFilter {
                status: parsed_status,
                limit,
                offset,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(runs)
    }

    /// Approve a payment run for disbursement.
    fn approve_payment_run(&self, id: String, approved_by: String) -> PyResult<PaymentRun> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let run = commerce
            .accounts_payable()
            .approve_payment_run(uuid, &approved_by)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(run)
    }

    /// Process an approved payment run atomically.
    fn process_payment_run(&self, id: String) -> PyResult<PaymentRun> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let run = commerce
            .accounts_payable()
            .process_payment_run(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(run)
    }

    /// Cancel a payment run prior to processing.
    fn cancel_payment_run(&self, id: String) -> PyResult<PaymentRun> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let run = commerce
            .accounts_payable()
            .cancel_payment_run(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(run)
    }

    /// Get total outstanding accounts payable balance.
    fn get_total_outstanding(&self) -> PyResult<f64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let total = commerce
            .accounts_payable()
            .get_total_outstanding()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        to_f64_result(total, "total AP outstanding")
    }

    /// Update a draft bill's due date, payment terms, reference number, or memo.
    #[pyo3(signature = (id, due_date=None, payment_terms=None, reference_number=None, memo=None))]
    fn update_bill(
        &self,
        id: String,
        due_date: Option<String>,
        payment_terms: Option<String>,
        reference_number: Option<String>,
        memo: Option<String>,
    ) -> PyResult<Bill> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "bill")?;
        let bill = commerce
            .accounts_payable()
            .update_bill(
                uuid,
                stateset_core::UpdateBill {
                    due_date: parse_optional_datetime(due_date.as_deref(), "due_date")?,
                    payment_terms,
                    reference_number,
                    memo,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(bill)
    }

    /// Delete a draft bill by ID.
    fn delete_bill(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "bill")?;
        commerce
            .accounts_payable()
            .delete_bill(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Add a line item to an existing bill.
    fn add_bill_item(&self, bill_id: String, item: CreateBillItemInput) -> PyResult<BillItem> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&bill_id, "bill")?;
        let created = commerce
            .accounts_payable()
            .add_bill_item(uuid, item.into_core()?)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(created)
    }

    /// Remove a line item from a bill by item ID.
    fn remove_bill_item(&self, item_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&item_id, "bill_item")?;
        commerce
            .accounts_payable()
            .remove_bill_item(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Get a supplier payment by its payment number.
    fn get_payment_by_number(&self, number: String) -> PyResult<Option<BillPayment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let payment = commerce
            .accounts_payable()
            .get_payment_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(payment)
    }

    /// List AP payments with optional filters.
    #[pyo3(signature = (supplier_id=None, status=None, payment_method=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_payments(
        &self,
        supplier_id: Option<String>,
        status: Option<String>,
        payment_method: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<BillPayment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let payments = commerce
            .accounts_payable()
            .list_payments(build_ap_payment_filter(
                supplier_id,
                status,
                payment_method,
                from_date,
                to_date,
                limit,
                offset,
            )?)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(payments)
    }

    /// Mark a bill payment as cleared.
    fn clear_payment(&self, id: String) -> PyResult<BillPayment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "payment")?;
        let payment = commerce
            .accounts_payable()
            .clear_payment(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(payment)
    }

    /// List bill allocations for an AP payment.
    fn get_payment_allocations(&self, payment_id: String) -> PyResult<Vec<PaymentAllocation>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&payment_id, "payment")?;
        let rows = commerce
            .accounts_payable()
            .get_payment_allocations(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// List all AP payments applied to a bill.
    fn get_payments_for_bill(&self, bill_id: String) -> PyResult<Vec<BillPayment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&bill_id, "bill")?;
        let rows = commerce
            .accounts_payable()
            .get_payments_for_bill(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(rows)
    }

    /// Count AP payments matching optional filters.
    #[pyo3(signature = (supplier_id=None, status=None, payment_method=None, from_date=None, to_date=None))]
    fn count_payments(
        &self,
        supplier_id: Option<String>,
        status: Option<String>,
        payment_method: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .accounts_payable()
            .count_payments(build_ap_payment_filter(
                supplier_id,
                status,
                payment_method,
                from_date,
                to_date,
                None,
                None,
            )?)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// List bills included in a payment run.
    fn get_payment_run_bills(&self, run_id: String) -> PyResult<Vec<Bill>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&run_id, "payment_run")?;
        let bills = commerce
            .accounts_payable()
            .get_payment_run_bills(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(bills)
    }

    /// Get outstanding/overdue AP summary for a supplier.
    fn get_supplier_summary(&self, supplier_id: String) -> PyResult<Option<SupplierApSummary>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&supplier_id, "supplier")?;
        let summary = commerce
            .accounts_payable()
            .get_supplier_summary(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(summary.map(Into::into))
    }

    /// Create multiple bills in a single batch.
    fn create_bills_batch(&self, inputs: Vec<CreateBillInput>) -> PyResult<BillBatchResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let core_inputs: Vec<stateset_core::CreateBill> =
            inputs.into_iter().map(CreateBillInput::into_core).collect::<PyResult<Vec<_>>>()?;
        let batch = commerce
            .accounts_payable()
            .create_bills_batch(core_inputs)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(BillBatchResult {
            succeeded: convert_outputs(batch.succeeded)?,
            failed: batch
                .failed
                .into_iter()
                .map(|err| BillBatchError {
                    index: u32::try_from(err.index).unwrap_or(u32::MAX),
                    id: err.id,
                    error: err.error,
                })
                .collect(),
            total_attempted: u32::try_from(batch.total_attempted).unwrap_or(u32::MAX),
            success_count: u32::try_from(batch.success_count).unwrap_or(u32::MAX),
            failure_count: u32::try_from(batch.failure_count).unwrap_or(u32::MAX),
        })
    }

    /// Fetch multiple bills by ID in a single batch query.
    fn get_bills_batch(&self, ids: Vec<String>) -> PyResult<Vec<Bill>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuids = parse_id_list(&ids, "bill_id")?;
        let bills = commerce
            .accounts_payable()
            .get_bills_batch(uuids)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(bills)
    }
}

fn build_ap_payment_filter(
    supplier_id: Option<String>,
    status: Option<String>,
    payment_method: Option<String>,
    from_date: Option<String>,
    to_date: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> PyResult<stateset_core::BillPaymentFilter> {
    let parsed_status = status
        .as_deref()
        .map(|s| {
            s.parse::<stateset_core::PaymentStatusAP>()
                .map_err(|_| PyValueError::new_err(format!("Invalid payment status: {s}")))
        })
        .transpose()?;
    let parsed_method = payment_method
        .as_deref()
        .map(|m| {
            m.parse::<stateset_core::PaymentMethodAP>()
                .map_err(|_| PyValueError::new_err(format!("Invalid payment_method: {m}")))
        })
        .transpose()?;
    Ok(stateset_core::BillPaymentFilter {
        supplier_id: parse_optional_uuid(supplier_id.as_deref(), "supplier_id")?,
        status: parsed_status,
        payment_method: parsed_method,
        from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
        to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
        limit,
        offset,
    })
}

/// Input line item for adding or batch-creating supplier bills. Decimals are exact strings.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateBillItemInput {
    #[pyo3(get, set)]
    pub(crate) description: String,
    #[pyo3(get, set)]
    pub(crate) quantity: String,
    #[pyo3(get, set)]
    pub(crate) unit_price: String,
    #[pyo3(get, set)]
    pub(crate) account_code: Option<String>,
    #[pyo3(get, set)]
    pub(crate) tax_rate: Option<String>,
    #[pyo3(get, set)]
    pub(crate) po_line_id: Option<String>,
}

#[pymethods]
impl CreateBillItemInput {
    #[new]
    #[pyo3(signature = (description, quantity, unit_price, account_code=None, tax_rate=None, po_line_id=None))]
    fn new(
        description: String,
        quantity: String,
        unit_price: String,
        account_code: Option<String>,
        tax_rate: Option<String>,
        po_line_id: Option<String>,
    ) -> Self {
        Self { description, quantity, unit_price, account_code, tax_rate, po_line_id }
    }
}

impl CreateBillItemInput {
    fn into_core(self) -> PyResult<stateset_core::CreateBillItem> {
        Ok(stateset_core::CreateBillItem {
            description: self.description,
            account_code: self.account_code,
            quantity: parse_decimal_py(&self.quantity, "quantity")?,
            unit_price: parse_decimal_py(&self.unit_price, "unit_price")?,
            tax_rate: parse_decimal_arg(self.tax_rate.as_deref(), "tax_rate")?,
            po_line_id: parse_optional_uuid(self.po_line_id.as_deref(), "po_line_id")?,
        })
    }
}

/// Input for batch-creating supplier bills via `create_bills_batch`.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateBillInput {
    #[pyo3(get, set)]
    pub(crate) supplier_id: String,
    #[pyo3(get, set)]
    pub(crate) due_date: String,
    #[pyo3(get, set)]
    pub(crate) bill_number: Option<String>,
    #[pyo3(get, set)]
    pub(crate) purchase_order_id: Option<String>,
    #[pyo3(get, set)]
    pub(crate) bill_date: Option<String>,
    #[pyo3(get, set)]
    pub(crate) payment_terms: Option<String>,
    #[pyo3(get, set)]
    pub(crate) currency: Option<String>,
    #[pyo3(get, set)]
    pub(crate) reference_number: Option<String>,
    #[pyo3(get, set)]
    pub(crate) memo: Option<String>,
    #[pyo3(get, set)]
    pub(crate) created_by: Option<String>,
    #[pyo3(get, set)]
    pub(crate) items: Option<Vec<CreateBillItemInput>>,
}

#[pymethods]
impl CreateBillInput {
    #[new]
    #[pyo3(signature = (
        supplier_id,
        due_date,
        bill_number=None,
        purchase_order_id=None,
        bill_date=None,
        payment_terms=None,
        currency=None,
        reference_number=None,
        memo=None,
        created_by=None,
        items=None
    ))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        supplier_id: String,
        due_date: String,
        bill_number: Option<String>,
        purchase_order_id: Option<String>,
        bill_date: Option<String>,
        payment_terms: Option<String>,
        currency: Option<String>,
        reference_number: Option<String>,
        memo: Option<String>,
        created_by: Option<String>,
        items: Option<Vec<CreateBillItemInput>>,
    ) -> Self {
        Self {
            supplier_id,
            due_date,
            bill_number,
            purchase_order_id,
            bill_date,
            payment_terms,
            currency,
            reference_number,
            memo,
            created_by,
            items,
        }
    }
}

impl CreateBillInput {
    fn into_core(self) -> PyResult<stateset_core::CreateBill> {
        Ok(stateset_core::CreateBill {
            bill_number: self.bill_number,
            supplier_id: parse_uuid_str(&self.supplier_id, "supplier_id")?,
            purchase_order_id: parse_optional_uuid(
                self.purchase_order_id.as_deref(),
                "purchase_order_id",
            )?,
            bill_date: parse_optional_datetime(self.bill_date.as_deref(), "bill_date")?,
            due_date: parse_datetime_str(&self.due_date, "due_date")?,
            payment_terms: self.payment_terms,
            currency: parse_optional_currency(self.currency.as_deref(), "currency")?,
            reference_number: self.reference_number,
            memo: self.memo,
            created_by: self.created_by,
            items: self
                .items
                .unwrap_or_default()
                .into_iter()
                .map(CreateBillItemInput::into_core)
                .collect::<PyResult<Vec<_>>>()?,
        })
    }
}

/// Payment allocation linking an AP payment to a bill.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PaymentAllocation {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) payment_id: String,
    #[pyo3(get)]
    pub(crate) bill_id: String,
    #[pyo3(get)]
    pub(crate) amount: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::PaymentAllocation> for PaymentAllocation {
    fn from(v: stateset_core::PaymentAllocation) -> Self {
        Self {
            id: v.id.to_string(),
            payment_id: v.payment_id.to_string(),
            bill_id: v.bill_id.to_string(),
            amount: v.amount.to_string(),
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

/// Supplier accounts payable balance summary.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SupplierApSummary {
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    #[pyo3(get)]
    pub(crate) supplier_name: Option<String>,
    #[pyo3(get)]
    pub(crate) total_outstanding: String,
    #[pyo3(get)]
    pub(crate) total_overdue: String,
    #[pyo3(get)]
    pub(crate) bill_count: i32,
}

impl From<stateset_core::SupplierApSummary> for SupplierApSummary {
    fn from(v: stateset_core::SupplierApSummary) -> Self {
        Self {
            supplier_id: v.supplier_id.to_string(),
            supplier_name: v.supplier_name,
            total_outstanding: v.total_outstanding.to_string(),
            total_overdue: v.total_overdue.to_string(),
            bill_count: v.bill_count,
        }
    }
}

/// Per-item error from `create_bills_batch`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BillBatchError {
    #[pyo3(get)]
    pub(crate) index: u32,
    #[pyo3(get)]
    pub(crate) id: Option<String>,
    #[pyo3(get)]
    pub(crate) error: String,
}

/// Batch result from `create_bills_batch`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BillBatchResult {
    #[pyo3(get)]
    pub(crate) succeeded: Vec<Bill>,
    #[pyo3(get)]
    pub(crate) failed: Vec<BillBatchError>,
    #[pyo3(get)]
    pub(crate) total_attempted: u32,
    #[pyo3(get)]
    pub(crate) success_count: u32,
    #[pyo3(get)]
    pub(crate) failure_count: u32,
}

fn parse_ap_payment_method(
    payment_method: Option<&str>,
) -> PyResult<stateset_core::PaymentMethodAP> {
    Ok(payment_method
        .map(|s| match s.to_lowercase().as_str() {
            "check" => Ok(stateset_core::PaymentMethodAP::Check),
            "ach" => Ok(stateset_core::PaymentMethodAP::Ach),
            "wire" => Ok(stateset_core::PaymentMethodAP::Wire),
            "credit_card" => Ok(stateset_core::PaymentMethodAP::CreditCard),
            "cash" => Ok(stateset_core::PaymentMethodAP::Cash),
            "other" => Ok(stateset_core::PaymentMethodAP::Other),
            other => Err(unknown_variant(
                "payment_method",
                other,
                &["check", "ach", "wire", "credit_card", "cash", "other"],
            )),
        })
        .transpose()?
        .unwrap_or(stateset_core::PaymentMethodAP::Check))
}

/// Line item on a supplier bill.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BillItem {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) bill_id: String,
    #[pyo3(get)]
    pub(crate) line_number: i32,
    #[pyo3(get)]
    pub(crate) description: String,
    #[pyo3(get)]
    pub(crate) account_code: Option<String>,
    #[pyo3(get)]
    pub(crate) quantity: f64,
    #[pyo3(get)]
    pub(crate) unit_price: f64,
    #[pyo3(get)]
    pub(crate) amount: f64,
    #[pyo3(get)]
    pub(crate) amount_exact: String,
    #[pyo3(get)]
    pub(crate) tax_amount: f64,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl TryFrom<stateset_core::BillItem> for BillItem {
    type Error = PyErr;

    fn try_from(item: stateset_core::BillItem) -> PyResult<Self> {
        let amount_exact = item.amount.to_string();
        Ok(Self {
            id: item.id.to_string(),
            bill_id: item.bill_id.to_string(),
            line_number: item.line_number,
            description: item.description,
            account_code: item.account_code,
            quantity: to_f64_result(item.quantity, "bill item quantity")?,
            unit_price: to_f64_result(item.unit_price, "bill item unit_price")?,
            amount: to_f64_result(item.amount, "bill item amount")?,
            amount_exact,
            tax_amount: to_f64_result(item.tax_amount, "bill item tax_amount")?,
            created_at: item.created_at.to_rfc3339(),
        })
    }
}

/// Input allocating part of an AP payment to a bill.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct PaymentAllocationInput {
    #[pyo3(get, set)]
    pub(crate) bill_id: String,
    #[pyo3(get, set)]
    pub(crate) amount: f64,
}

#[pymethods]
impl PaymentAllocationInput {
    #[new]
    fn new(bill_id: String, amount: f64) -> Self {
        Self { bill_id, amount }
    }
}

/// Accounts payable supplier payment.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BillPayment {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) payment_number: String,
    #[pyo3(get)]
    pub(crate) supplier_id: String,
    #[pyo3(get)]
    pub(crate) payment_date: String,
    #[pyo3(get)]
    pub(crate) payment_method: String,
    #[pyo3(get)]
    pub(crate) amount: f64,
    #[pyo3(get)]
    pub(crate) amount_exact: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) reference_number: Option<String>,
    #[pyo3(get)]
    pub(crate) check_number: Option<String>,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl TryFrom<stateset_core::BillPayment> for BillPayment {
    type Error = PyErr;

    fn try_from(p: stateset_core::BillPayment) -> PyResult<Self> {
        let amount_exact = p.amount.to_string();
        Ok(Self {
            id: p.id.to_string(),
            payment_number: p.payment_number,
            supplier_id: p.supplier_id.to_string(),
            payment_date: p.payment_date.to_rfc3339(),
            payment_method: format!("{:?}", p.payment_method),
            amount: to_f64_result(p.amount, "bill payment amount")?,
            amount_exact,
            currency: p.currency.to_string(),
            reference_number: p.reference_number,
            check_number: p.check_number,
            status: format!("{:?}", p.status),
            created_at: p.created_at.to_rfc3339(),
        })
    }
}

/// Scheduled batch payment run.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PaymentRun {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) run_number: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) payment_date: String,
    #[pyo3(get)]
    pub(crate) payment_method: String,
    #[pyo3(get)]
    pub(crate) currency: Option<String>,
    #[pyo3(get)]
    pub(crate) total_amount: f64,
    #[pyo3(get)]
    pub(crate) total_amount_exact: String,
    #[pyo3(get)]
    pub(crate) payment_count: i32,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) created_by: Option<String>,
    #[pyo3(get)]
    pub(crate) approved_by: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl TryFrom<stateset_core::PaymentRun> for PaymentRun {
    type Error = PyErr;

    fn try_from(r: stateset_core::PaymentRun) -> PyResult<Self> {
        let total_amount_exact = r.total_amount.to_string();
        Ok(Self {
            id: r.id.to_string(),
            run_number: r.run_number,
            status: format!("{:?}", r.status),
            payment_date: r.payment_date.to_rfc3339(),
            payment_method: format!("{:?}", r.payment_method),
            currency: r.currency.map(|c| c.to_string()),
            total_amount: to_f64_result(r.total_amount, "payment run total_amount")?,
            total_amount_exact,
            payment_count: r.payment_count,
            notes: r.notes,
            created_by: r.created_by,
            approved_by: r.approved_by,
            created_at: r.created_at.to_rfc3339(),
        })
    }
}

// ============================================================================
// Three-Way Match (Accounts Payable)
// ============================================================================

/// One line of a three-way match. Quantities and costs are decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ThreeWayMatchLine {
    #[pyo3(get)]
    pub(crate) po_line_id: Option<String>,
    #[pyo3(get)]
    pub(crate) bill_item_id: String,
    #[pyo3(get)]
    pub(crate) description: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) ordered_quantity: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) ordered_unit_cost: Option<String>,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) received_quantity: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) billed_quantity: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) billed_unit_cost: String,
    /// Exact decimal string: billed_quantity - received_quantity
    #[pyo3(get)]
    pub(crate) quantity_variance: String,
    /// Exact decimal string: billed_unit_cost - ordered_unit_cost
    #[pyo3(get)]
    pub(crate) price_variance: String,
    #[pyo3(get)]
    pub(crate) matched: bool,
    #[pyo3(get)]
    pub(crate) issues: Vec<String>,
}

impl From<stateset_core::ThreeWayMatchLine> for ThreeWayMatchLine {
    fn from(l: stateset_core::ThreeWayMatchLine) -> Self {
        Self {
            po_line_id: l.po_line_id.map(|id| id.to_string()),
            bill_item_id: l.bill_item_id.to_string(),
            description: l.description,
            ordered_quantity: l.ordered_quantity.map(|d| d.to_string()),
            ordered_unit_cost: l.ordered_unit_cost.map(|d| d.to_string()),
            received_quantity: l.received_quantity.to_string(),
            billed_quantity: l.billed_quantity.to_string(),
            billed_unit_cost: l.billed_unit_cost.to_string(),
            quantity_variance: l.quantity_variance.to_string(),
            price_variance: l.price_variance.to_string(),
            matched: l.matched,
            issues: l.issues,
        }
    }
}

/// Result of a three-way match run.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ThreeWayMatchResult {
    /// Overall status: not_required, pending, matched, variance
    #[pyo3(get)]
    pub(crate) match_status: String,
    /// Number of variance lines (set when match_status is "variance")
    #[pyo3(get)]
    pub(crate) variance_line_count: Option<u32>,
    /// Tolerance applied, as an exact decimal string percentage (e.g. "5")
    #[pyo3(get)]
    pub(crate) tolerance_percent: String,
    #[pyo3(get)]
    pub(crate) lines: Vec<ThreeWayMatchLine>,
}

impl From<stateset_core::ThreeWayMatchResult> for ThreeWayMatchResult {
    fn from(r: stateset_core::ThreeWayMatchResult) -> Self {
        let (match_status, variance_line_count) = match r.match_status {
            stateset_core::MatchStatus::NotRequired => ("not_required".to_string(), None),
            stateset_core::MatchStatus::Pending => ("pending".to_string(), None),
            stateset_core::MatchStatus::Matched => ("matched".to_string(), None),
            stateset_core::MatchStatus::Variance { variance_line_count } => {
                ("variance".to_string(), Some(variance_line_count as u32))
            }
            _ => ("unknown".to_string(), None),
        };
        Self {
            match_status,
            variance_line_count,
            tolerance_percent: r.tolerance_percent.to_string(),
            lines: r.lines.into_iter().map(Into::into).collect(),
        }
    }
}
