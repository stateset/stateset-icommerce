#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Accounts Receivable Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ArAgingSummary {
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

impl TryFrom<stateset_core::ArAgingSummary> for ArAgingSummary {
    type Error = PyErr;

    fn try_from(s: stateset_core::ArAgingSummary) -> PyResult<Self> {
        let total_exact = s.total.to_string();
        Ok(Self {
            current: to_f64_result(s.current, "accounts receivable aging current")?,
            days_1_30: to_f64_result(s.days_1_30, "accounts receivable aging 1-30 days")?,
            days_31_60: to_f64_result(s.days_31_60, "accounts receivable aging 31-60 days")?,
            days_61_90: to_f64_result(s.days_61_90, "accounts receivable aging 61-90 days")?,
            days_over_90: to_f64_result(s.days_over_90, "accounts receivable aging over 90 days")?,
            total: to_f64_result(s.total, "accounts receivable aging total")?,
            total_exact,
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CreditMemo {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) credit_memo_number: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) amount: f64,
    #[pyo3(get)]
    pub(crate) amount_exact: String,
    #[pyo3(get)]
    pub(crate) reason: String,
    #[pyo3(get)]
    pub(crate) status: String,
}

impl TryFrom<stateset_core::CreditMemo> for CreditMemo {
    type Error = PyErr;

    fn try_from(m: stateset_core::CreditMemo) -> PyResult<Self> {
        let amount_exact = m.amount.to_string();
        Ok(Self {
            id: m.id.to_string(),
            credit_memo_number: m.credit_memo_number,
            customer_id: m.customer_id.to_string(),
            amount: to_f64_result(m.amount, "credit memo amount")?,
            amount_exact,
            reason: format!("{:?}", m.reason),
            status: format!("{:?}", m.status),
        })
    }
}

// ============================================================================
// Accounts Receivable API
// ============================================================================

#[pyclass]
pub struct AccountsReceivableApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl AccountsReceivableApi {
    fn get_aging_summary(&self) -> PyResult<ArAgingSummary> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let summary = commerce
            .accounts_receivable()
            .get_aging_summary()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(summary)
    }

    fn create_credit_memo(
        &self,
        customer_id: String,
        amount: f64,
        reason: String,
    ) -> PyResult<CreditMemo> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = customer_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let r = match reason.to_lowercase().as_str() {
            "returned_goods" | "return" => stateset_core::CreditMemoReason::ReturnedGoods,
            "pricing_error" | "price" => stateset_core::CreditMemoReason::PricingError,
            "overpayment" => stateset_core::CreditMemoReason::Overpayment,
            "damaged" => stateset_core::CreditMemoReason::Damaged,
            "service_credit" | "service" => stateset_core::CreditMemoReason::ServiceCredit,
            "goodwill" | "adjustment" => stateset_core::CreditMemoReason::GoodwillAdjustment,
            "other" => stateset_core::CreditMemoReason::Other,
            other => {
                return Err(unknown_variant(
                    "reason",
                    other,
                    &[
                        "returned_goods",
                        "return",
                        "pricing_error",
                        "price",
                        "overpayment",
                        "damaged",
                        "service_credit",
                        "service",
                        "goodwill",
                        "adjustment",
                        "other",
                    ],
                ));
            }
        };
        let memo = commerce
            .accounts_receivable()
            .create_credit_memo(stateset_core::CreateCreditMemo {
                customer_id: uuid,
                amount: decimal_from_f64(amount, "amount")?,
                reason: r,
                original_invoice_id: None,
                notes: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(memo)
    }

    #[pyo3(signature = (days=None))]
    fn get_dso(&self, days: Option<i32>) -> PyResult<f64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let dso = commerce
            .accounts_receivable()
            .get_dso(days.unwrap_or(30))
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        to_f64_result(dso, "days sales outstanding")
    }

    /// Create a bad-debt write-off against an invoice.
    #[pyo3(signature = (invoice_id, amount, reason, notes=None, approved_by=None))]
    fn create_write_off(
        &self,
        invoice_id: String,
        amount: f64,
        reason: String,
        notes: Option<String>,
        approved_by: Option<String>,
    ) -> PyResult<WriteOff> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let inv_uuid: uuid::Uuid =
            invoice_id.parse().map_err(|_| PyValueError::new_err("Invalid invoice UUID"))?;
        let parsed_reason = parse_write_off_reason(&reason)?;
        let wo = commerce
            .accounts_receivable()
            .create_write_off(stateset_core::CreateWriteOff {
                invoice_id: inv_uuid,
                amount: decimal_from_f64(amount, "amount")?,
                reason: parsed_reason,
                notes,
                approved_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(wo)
    }

    /// List AR write-offs with optional filtering.
    #[pyo3(signature = (customer_id=None, invoice_id=None, reason=None, include_reversed=None, limit=None, offset=None))]
    fn list_write_offs(
        &self,
        customer_id: Option<String>,
        invoice_id: Option<String>,
        reason: Option<String>,
        include_reversed: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<WriteOff>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_reason = reason.as_deref().map(parse_write_off_reason).transpose()?;
        let items = commerce
            .accounts_receivable()
            .list_write_offs(stateset_core::WriteOffFilter {
                customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?,
                invoice_id: parse_optional_uuid(invoice_id.as_deref(), "invoice_id")?,
                reason: parsed_reason,
                include_reversed,
                limit,
                offset,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(items)
    }

    /// Reverse a bad-debt write-off.
    fn reverse_write_off(&self, id: String) -> PyResult<WriteOff> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let wo = commerce
            .accounts_receivable()
            .reverse_write_off(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(wo)
    }

    /// Get a credit memo by ID.
    fn get_credit_memo(&self, id: String) -> PyResult<Option<CreditMemo>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let memo = commerce
            .accounts_receivable()
            .get_credit_memo(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(memo)
    }

    /// List credit memos with optional filtering.
    #[pyo3(signature = (customer_id=None, status=None, has_unapplied=None, limit=None, offset=None))]
    fn list_credit_memos(
        &self,
        customer_id: Option<String>,
        status: Option<String>,
        has_unapplied: Option<bool>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CreditMemo>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "open" => Ok(stateset_core::CreditMemoStatus::Open),
                "partially_applied" => Ok(stateset_core::CreditMemoStatus::PartiallyApplied),
                "fully_applied" => Ok(stateset_core::CreditMemoStatus::FullyApplied),
                "voided" => Ok(stateset_core::CreditMemoStatus::Voided),
                other => Err(unknown_variant(
                    "status",
                    other,
                    &["open", "partially_applied", "fully_applied", "voided"],
                )),
            })
            .transpose()?;
        let memos = commerce
            .accounts_receivable()
            .list_credit_memos(stateset_core::CreditMemoFilter {
                customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?,
                status: parsed_status,
                has_unapplied,
                limit,
                offset,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(memos)
    }

    /// Apply a credit memo toward an invoice.
    fn apply_credit_memo(
        &self,
        credit_memo_id: String,
        invoice_id: String,
        amount: f64,
    ) -> PyResult<CreditMemo> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cm_uuid: uuid::Uuid = credit_memo_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid credit memo UUID"))?;
        let inv_uuid: uuid::Uuid =
            invoice_id.parse().map_err(|_| PyValueError::new_err("Invalid invoice UUID"))?;
        let memo = commerce
            .accounts_receivable()
            .apply_credit_memo(stateset_core::ApplyCreditMemo {
                credit_memo_id: cm_uuid,
                invoice_id: inv_uuid,
                amount: decimal_from_f64(amount, "amount")?,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(memo)
    }

    /// Void a credit memo.
    fn void_credit_memo(&self, id: String) -> PyResult<CreditMemo> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let memo = commerce
            .accounts_receivable()
            .void_credit_memo(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(memo)
    }

    /// List unapplied credit memos for a customer.
    fn get_unapplied_credits(&self, customer_id: String) -> PyResult<Vec<CreditMemo>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let memos = commerce
            .accounts_receivable()
            .get_unapplied_credits(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(memos)
    }

    /// Apply a customer payment across one or more invoices.
    fn apply_payment_to_invoices(
        &self,
        payment_id: String,
        applications: Vec<PaymentApplicationLineInput>,
    ) -> PyResult<Vec<ArPaymentApplication>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let pay_uuid: uuid::Uuid =
            payment_id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;
        let lines = applications
            .into_iter()
            .map(|line| {
                let invoice_id = line
                    .invoice_id
                    .parse()
                    .map_err(|_| PyValueError::new_err("Invalid invoice UUID"))?;
                Ok(stateset_core::PaymentApplicationLine {
                    invoice_id,
                    amount: decimal_from_f64(line.amount, "application amount")?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let apps = commerce
            .accounts_receivable()
            .apply_payment_to_invoices(stateset_core::ApplyPaymentToInvoices {
                payment_id: pay_uuid,
                applications: lines,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(apps)
    }

    /// Get invoice applications for a payment.
    fn get_payment_applications(&self, payment_id: String) -> PyResult<Vec<ArPaymentApplication>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            payment_id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;
        let apps = commerce
            .accounts_receivable()
            .get_payment_applications(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(apps)
    }

    /// Remove an AR payment application by application ID.
    fn unapply_payment(&self, application_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = application_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid application UUID"))?;
        commerce
            .accounts_receivable()
            .unapply_payment(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(())
    }

    /// Get total outstanding accounts receivable balance.
    fn get_total_outstanding(&self) -> PyResult<f64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let total = commerce
            .accounts_receivable()
            .get_total_outstanding()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        to_f64_result(total, "total AR outstanding")
    }

    /// Get AR aging breakdown for a specific customer.
    fn get_customer_aging(&self, customer_id: String) -> PyResult<Option<CustomerArAging>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&customer_id, "customer")?;
        let aging = commerce
            .accounts_receivable()
            .get_customer_aging(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(aging.map(Into::into))
    }

    /// Get AR aging report across customers with optional filters.
    #[pyo3(signature = (customer_id=None, min_balance=None, overdue_only=None, aging_bucket=None, limit=None, offset=None))]
    fn get_aging_report(
        &self,
        customer_id: Option<String>,
        min_balance: Option<String>,
        overdue_only: Option<bool>,
        aging_bucket: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CustomerArAging>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let bucket = aging_bucket.as_deref().map(parse_py_aging_bucket).transpose()?;
        let rows = commerce
            .accounts_receivable()
            .get_aging_report(stateset_core::ArAgingFilter {
                customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?,
                min_balance: parse_decimal_arg(min_balance.as_deref(), "min_balance")?,
                overdue_only,
                aging_bucket: bucket,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// Log a collections activity against an invoice.
    #[pyo3(signature = (
        invoice_id,
        activity_type,
        dunning_letter_type=None,
        notes=None,
        contact_method=None,
        contact_result=None,
        promise_to_pay_date=None,
        promise_to_pay_amount=None,
        performed_by=None
    ))]
    #[allow(clippy::too_many_arguments)]
    fn log_collection_activity(
        &self,
        invoice_id: String,
        activity_type: String,
        dunning_letter_type: Option<String>,
        notes: Option<String>,
        contact_method: Option<String>,
        contact_result: Option<String>,
        promise_to_pay_date: Option<String>,
        promise_to_pay_amount: Option<String>,
        performed_by: Option<String>,
    ) -> PyResult<CollectionActivity> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let act_type =
            activity_type.trim().parse::<stateset_core::CollectionActivityType>().map_err(
                |_| PyValueError::new_err(format!("Invalid activity_type: {activity_type}")),
            )?;
        let dunning = dunning_letter_type
            .as_deref()
            .map(|d| {
                d.trim()
                    .parse::<stateset_core::DunningLetterType>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid dunning_letter_type: {d}")))
            })
            .transpose()?;
        let activity = commerce
            .accounts_receivable()
            .log_collection_activity(stateset_core::CreateCollectionActivity {
                invoice_id: parse_uuid_str(&invoice_id, "invoice_id")?,
                activity_type: act_type,
                dunning_letter_type: dunning,
                notes,
                contact_method,
                contact_result,
                promise_to_pay_date: parse_optional_datetime(
                    promise_to_pay_date.as_deref(),
                    "promise_to_pay_date",
                )?,
                promise_to_pay_amount: parse_decimal_arg(
                    promise_to_pay_amount.as_deref(),
                    "promise_to_pay_amount",
                )?,
                performed_by,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(activity.into())
    }

    /// List collection activities with optional filtering.
    #[pyo3(signature = (invoice_id=None, customer_id=None, activity_type=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_collection_activities(
        &self,
        invoice_id: Option<String>,
        customer_id: Option<String>,
        activity_type: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<CollectionActivity>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let act_type = activity_type
            .as_deref()
            .map(|a| {
                a.trim()
                    .parse::<stateset_core::CollectionActivityType>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid activity_type: {a}")))
            })
            .transpose()?;
        let rows = commerce
            .accounts_receivable()
            .list_collection_activities(stateset_core::CollectionActivityFilter {
                invoice_id: parse_optional_uuid(invoice_id.as_deref(), "invoice_id")?,
                customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?,
                activity_type: act_type,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    /// Update the collections status on an invoice.
    fn update_collection_status(&self, invoice_id: String, status: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&invoice_id, "invoice_id")?;
        let parsed = status
            .trim()
            .parse::<stateset_core::CollectionStatus>()
            .map_err(|_| PyValueError::new_err(format!("Invalid collection status: {status}")))?;
        commerce
            .accounts_receivable()
            .update_collection_status(uuid, parsed)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// List overdue invoices eligible for dunning.
    fn get_invoices_due_for_dunning(&self) -> PyResult<Vec<Invoice>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let invoices = commerce
            .accounts_receivable()
            .get_invoices_due_for_dunning()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(invoices)
    }

    /// Record sending a dunning letter for an invoice.
    #[pyo3(signature = (invoice_id, letter_type, sent_by=None))]
    fn send_dunning_letter(
        &self,
        invoice_id: String,
        letter_type: String,
        sent_by: Option<String>,
    ) -> PyResult<CollectionActivity> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&invoice_id, "invoice_id")?;
        let parsed =
            letter_type.trim().parse::<stateset_core::DunningLetterType>().map_err(|_| {
                PyValueError::new_err(format!("Invalid dunning letter_type: {letter_type}"))
            })?;
        let activity = commerce
            .accounts_receivable()
            .send_dunning_letter(uuid, parsed, sent_by.as_deref())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(activity.into())
    }

    /// Get a bad-debt write-off by ID.
    fn get_write_off(&self, id: String) -> PyResult<Option<WriteOff>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "write_off")?;
        let wo = commerce
            .accounts_receivable()
            .get_write_off(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(wo)
    }

    /// Get a credit memo by its credit memo number.
    fn get_credit_memo_by_number(&self, number: String) -> PyResult<Option<CreditMemo>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let memo = commerce
            .accounts_receivable()
            .get_credit_memo_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(memo)
    }

    /// Get a customer's consolidated AR summary.
    fn get_customer_summary(&self, customer_id: String) -> PyResult<Option<CustomerArSummary>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&customer_id, "customer_id")?;
        let summary = commerce
            .accounts_receivable()
            .get_customer_summary(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(summary.map(Into::into))
    }

    /// Generate a point-in-time customer AR statement.
    #[pyo3(signature = (customer_id, period_start=None, period_end=None, include_paid_invoices=None, currency=None))]
    fn generate_statement(
        &self,
        customer_id: String,
        period_start: Option<String>,
        period_end: Option<String>,
        include_paid_invoices: Option<bool>,
        currency: Option<String>,
    ) -> PyResult<CustomerStatement> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let statement = commerce
            .accounts_receivable()
            .generate_statement(stateset_core::GenerateStatementRequest {
                customer_id: parse_uuid_str(&customer_id, "customer_id")?,
                currency: parse_optional_currency(currency.as_deref(), "currency")?,
                period_start: parse_optional_datetime(period_start.as_deref(), "period_start")?,
                period_end: parse_optional_datetime(period_end.as_deref(), "period_end")?,
                include_paid_invoices,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(statement.into())
    }

    /// Compute a customer's average days to pay across settled invoices.
    fn get_average_days_to_pay(&self, customer_id: String) -> PyResult<Option<i32>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&customer_id, "customer_id")?;
        commerce
            .accounts_receivable()
            .get_average_days_to_pay(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Fetch AR summaries for a batch of customers.
    fn get_customers_batch(&self, ids: Vec<String>) -> PyResult<Vec<CustomerArSummary>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuids = parse_id_list(&ids, "customer_id")?;
        let summaries = commerce
            .accounts_receivable()
            .get_customers_batch(uuids)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(summaries.into_iter().map(Into::into).collect())
    }
}

fn parse_py_aging_bucket(value: &str) -> PyResult<stateset_core::AgingBucket> {
    let normalized = value.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "days_1_30" => Ok(stateset_core::AgingBucket::Days1To30),
        "days_31_60" => Ok(stateset_core::AgingBucket::Days31To60),
        "days_61_90" => Ok(stateset_core::AgingBucket::Days61To90),
        _ => normalized
            .parse::<stateset_core::AgingBucket>()
            .map_err(|_| PyValueError::new_err(format!("Invalid aging_bucket: {value}"))),
    }
}

/// Per-customer AR aging breakdown (exact decimal strings).
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CustomerArAging {
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) customer_name: Option<String>,
    #[pyo3(get)]
    pub(crate) customer_email: Option<String>,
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
    pub(crate) total_outstanding: String,
    #[pyo3(get)]
    pub(crate) invoice_count: i32,
    #[pyo3(get)]
    pub(crate) oldest_invoice_date: Option<String>,
    #[pyo3(get)]
    pub(crate) last_payment_date: Option<String>,
}

impl From<stateset_core::CustomerArAging> for CustomerArAging {
    fn from(v: stateset_core::CustomerArAging) -> Self {
        Self {
            customer_id: v.customer_id.to_string(),
            customer_name: v.customer_name,
            customer_email: v.customer_email,
            current: v.current.to_string(),
            days_1_30: v.days_1_30.to_string(),
            days_31_60: v.days_31_60.to_string(),
            days_61_90: v.days_61_90.to_string(),
            days_over_90: v.days_over_90.to_string(),
            total_outstanding: v.total_outstanding.to_string(),
            invoice_count: v.invoice_count,
            oldest_invoice_date: v.oldest_invoice_date.map(|d| d.to_rfc3339()),
            last_payment_date: v.last_payment_date.map(|d| d.to_rfc3339()),
        }
    }
}

/// AR collections activity record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CollectionActivity {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) invoice_id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) activity_type: String,
    #[pyo3(get)]
    pub(crate) activity_date: String,
    #[pyo3(get)]
    pub(crate) dunning_letter_type: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) contact_method: Option<String>,
    #[pyo3(get)]
    pub(crate) contact_result: Option<String>,
    #[pyo3(get)]
    pub(crate) promise_to_pay_date: Option<String>,
    #[pyo3(get)]
    pub(crate) promise_to_pay_amount: Option<String>,
    #[pyo3(get)]
    pub(crate) performed_by: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::CollectionActivity> for CollectionActivity {
    fn from(v: stateset_core::CollectionActivity) -> Self {
        Self {
            id: v.id.to_string(),
            invoice_id: v.invoice_id.to_string(),
            customer_id: v.customer_id.to_string(),
            activity_type: v.activity_type.to_string(),
            activity_date: v.activity_date.to_rfc3339(),
            dunning_letter_type: v.dunning_letter_type.map(|d| d.to_string()),
            notes: v.notes,
            contact_method: v.contact_method,
            contact_result: v.contact_result,
            promise_to_pay_date: v.promise_to_pay_date.map(|d| d.to_rfc3339()),
            promise_to_pay_amount: v.promise_to_pay_amount.map(|d| d.to_string()),
            performed_by: v.performed_by,
            created_at: v.created_at.to_rfc3339(),
        }
    }
}

/// Consolidated AR summary for a customer.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CustomerArSummary {
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) customer_name: Option<String>,
    #[pyo3(get)]
    pub(crate) total_outstanding: String,
    #[pyo3(get)]
    pub(crate) total_overdue: String,
    #[pyo3(get)]
    pub(crate) credit_limit: Option<String>,
    #[pyo3(get)]
    pub(crate) available_credit: Option<String>,
    #[pyo3(get)]
    pub(crate) unapplied_credits: String,
    #[pyo3(get)]
    pub(crate) unapplied_payments: String,
    #[pyo3(get)]
    pub(crate) average_days_to_pay: Option<i32>,
    #[pyo3(get)]
    pub(crate) oldest_open_invoice: Option<String>,
    #[pyo3(get)]
    pub(crate) last_activity_date: Option<String>,
    #[pyo3(get)]
    pub(crate) collection_status: String,
}

impl From<stateset_core::CustomerArSummary> for CustomerArSummary {
    fn from(v: stateset_core::CustomerArSummary) -> Self {
        Self {
            customer_id: v.customer_id.to_string(),
            customer_name: v.customer_name,
            total_outstanding: v.total_outstanding.to_string(),
            total_overdue: v.total_overdue.to_string(),
            credit_limit: v.credit_limit.map(|d| d.to_string()),
            available_credit: v.available_credit.map(|d| d.to_string()),
            unapplied_credits: v.unapplied_credits.to_string(),
            unapplied_payments: v.unapplied_payments.to_string(),
            average_days_to_pay: v.average_days_to_pay,
            oldest_open_invoice: v.oldest_open_invoice.map(|d| d.to_rfc3339()),
            last_activity_date: v.last_activity_date.map(|d| d.to_rfc3339()),
            collection_status: v.collection_status.to_string(),
        }
    }
}

/// Line item on a customer AR statement.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct StatementLineItem {
    #[pyo3(get)]
    pub(crate) date: String,
    #[pyo3(get)]
    pub(crate) transaction_type: String,
    #[pyo3(get)]
    pub(crate) reference_number: String,
    #[pyo3(get)]
    pub(crate) description: String,
    #[pyo3(get)]
    pub(crate) debit: Option<String>,
    #[pyo3(get)]
    pub(crate) credit: Option<String>,
    #[pyo3(get)]
    pub(crate) balance: String,
}

impl From<stateset_core::StatementLineItem> for StatementLineItem {
    fn from(v: stateset_core::StatementLineItem) -> Self {
        Self {
            date: v.date.to_rfc3339(),
            transaction_type: v.transaction_type.to_string(),
            reference_number: v.reference_number,
            description: v.description,
            debit: v.debit.map(|d| d.to_string()),
            credit: v.credit.map(|d| d.to_string()),
            balance: v.balance.to_string(),
        }
    }
}

/// Point-in-time customer AR statement.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CustomerStatement {
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) customer_name: String,
    #[pyo3(get)]
    pub(crate) customer_email: Option<String>,
    #[pyo3(get)]
    pub(crate) billing_address: Option<String>,
    #[pyo3(get)]
    pub(crate) statement_date: String,
    #[pyo3(get)]
    pub(crate) period_start: String,
    #[pyo3(get)]
    pub(crate) period_end: String,
    #[pyo3(get)]
    pub(crate) opening_balance: String,
    #[pyo3(get)]
    pub(crate) total_invoices: String,
    #[pyo3(get)]
    pub(crate) total_payments: String,
    #[pyo3(get)]
    pub(crate) total_credits: String,
    #[pyo3(get)]
    pub(crate) closing_balance: String,
    #[pyo3(get)]
    pub(crate) aging: CustomerArAging,
    #[pyo3(get)]
    pub(crate) line_items: Vec<StatementLineItem>,
}

impl From<stateset_core::CustomerStatement> for CustomerStatement {
    fn from(v: stateset_core::CustomerStatement) -> Self {
        Self {
            currency: v.currency.to_string(),
            customer_id: v.customer_id.to_string(),
            customer_name: v.customer_name,
            customer_email: v.customer_email,
            billing_address: v.billing_address,
            statement_date: v.statement_date.to_rfc3339(),
            period_start: v.period_start.to_rfc3339(),
            period_end: v.period_end.to_rfc3339(),
            opening_balance: v.opening_balance.to_string(),
            total_invoices: v.total_invoices.to_string(),
            total_payments: v.total_payments.to_string(),
            total_credits: v.total_credits.to_string(),
            closing_balance: v.closing_balance.to_string(),
            aging: v.aging.into(),
            line_items: v.line_items.into_iter().map(Into::into).collect(),
        }
    }
}

fn parse_write_off_reason(reason: &str) -> PyResult<stateset_core::WriteOffReason> {
    match reason.to_lowercase().as_str() {
        "uncollectible" => Ok(stateset_core::WriteOffReason::Uncollectible),
        "bankruptcy" => Ok(stateset_core::WriteOffReason::Bankruptcy),
        "customer_dispute" | "dispute" => Ok(stateset_core::WriteOffReason::CustomerDispute),
        "small_balance" => Ok(stateset_core::WriteOffReason::SmallBalance),
        "account_closed" => Ok(stateset_core::WriteOffReason::AccountClosed),
        "other" => Ok(stateset_core::WriteOffReason::Other),
        other => Err(unknown_variant(
            "reason",
            other,
            &[
                "uncollectible",
                "bankruptcy",
                "customer_dispute",
                "small_balance",
                "account_closed",
                "other",
            ],
        )),
    }
}

/// AR bad-debt write-off record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct WriteOff {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) write_off_number: String,
    #[pyo3(get)]
    pub(crate) invoice_id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) amount: f64,
    #[pyo3(get)]
    pub(crate) amount_exact: String,
    #[pyo3(get)]
    pub(crate) reason: String,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) approved_by: Option<String>,
    #[pyo3(get)]
    pub(crate) reversed_at: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl TryFrom<stateset_core::WriteOff> for WriteOff {
    type Error = PyErr;

    fn try_from(w: stateset_core::WriteOff) -> PyResult<Self> {
        let amount_exact = w.amount.to_string();
        Ok(Self {
            id: w.id.to_string(),
            write_off_number: w.write_off_number,
            invoice_id: w.invoice_id.to_string(),
            customer_id: w.customer_id.to_string(),
            amount: to_f64_result(w.amount, "write-off amount")?,
            amount_exact,
            reason: format!("{:?}", w.reason),
            notes: w.notes,
            approved_by: w.approved_by,
            reversed_at: w.reversed_at.map(|d| d.to_rfc3339()),
            created_at: w.created_at.to_rfc3339(),
        })
    }
}

/// Input line applying part of a customer payment to an invoice.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct PaymentApplicationLineInput {
    #[pyo3(get, set)]
    pub(crate) invoice_id: String,
    #[pyo3(get, set)]
    pub(crate) amount: f64,
}

#[pymethods]
impl PaymentApplicationLineInput {
    #[new]
    fn new(invoice_id: String, amount: f64) -> Self {
        Self { invoice_id, amount }
    }
}

/// Applied customer payment record against an invoice.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ArPaymentApplication {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) payment_id: String,
    #[pyo3(get)]
    pub(crate) invoice_id: String,
    #[pyo3(get)]
    pub(crate) applied_amount: f64,
    #[pyo3(get)]
    pub(crate) applied_amount_exact: String,
    #[pyo3(get)]
    pub(crate) applied_date: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl TryFrom<stateset_core::ArPaymentApplication> for ArPaymentApplication {
    type Error = PyErr;

    fn try_from(a: stateset_core::ArPaymentApplication) -> PyResult<Self> {
        let applied_amount_exact = a.applied_amount.to_string();
        Ok(Self {
            id: a.id.to_string(),
            payment_id: a.payment_id.to_string(),
            invoice_id: a.invoice_id.to_string(),
            applied_amount: to_f64_result(a.applied_amount, "applied_amount")?,
            applied_amount_exact,
            applied_date: a.applied_date.to_rfc3339(),
            created_at: a.created_at.to_rfc3339(),
        })
    }
}
