#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// General Ledger Types
// ============================================================================

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct GlAccount {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) account_number: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) account_type: String,
    #[pyo3(get)]
    pub(crate) current_balance: f64,
    #[pyo3(get)]
    pub(crate) current_balance_exact: String,
    #[pyo3(get)]
    pub(crate) status: String,
}

impl TryFrom<stateset_core::GlAccount> for GlAccount {
    type Error = PyErr;

    fn try_from(a: stateset_core::GlAccount) -> PyResult<Self> {
        let current_balance_exact = a.current_balance.to_string();
        Ok(Self {
            id: a.id.to_string(),
            account_number: a.account_number,
            name: a.name,
            account_type: format!("{:?}", a.account_type),
            current_balance: to_f64_result(a.current_balance, "account balance")?,
            current_balance_exact,
            status: format!("{:?}", a.status),
        })
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct JournalEntryLine {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) account_id: String,
    #[pyo3(get)]
    pub(crate) debit_amount: String,
    #[pyo3(get)]
    pub(crate) credit_amount: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) transaction_currency: Option<String>,
    #[pyo3(get)]
    pub(crate) transaction_debit_amount: Option<String>,
    #[pyo3(get)]
    pub(crate) transaction_credit_amount: Option<String>,
    #[pyo3(get)]
    pub(crate) exchange_rate: Option<String>,
}
impl From<stateset_core::JournalEntryLine> for JournalEntryLine {
    fn from(l: stateset_core::JournalEntryLine) -> Self {
        Self {
            id: l.id.to_string(),
            account_id: l.account_id.to_string(),
            debit_amount: l.debit_amount.to_string(),
            credit_amount: l.credit_amount.to_string(),
            currency: l.currency.to_string(),
            transaction_currency: l.transaction_currency.map(|v| v.to_string()),
            transaction_debit_amount: l.transaction_debit_amount.map(|v| v.to_string()),
            transaction_credit_amount: l.transaction_credit_amount.map(|v| v.to_string()),
            exchange_rate: l.exchange_rate.map(|v| v.to_string()),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct JournalEntry {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) entry_number: String,
    #[pyo3(get)]
    pub(crate) description: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) entry_date: String,
    #[pyo3(get)]
    pub(crate) lines: Vec<JournalEntryLine>,
    #[pyo3(get)]
    pub(crate) total_debits: String,
    #[pyo3(get)]
    pub(crate) total_credits: String,
}

impl From<stateset_core::JournalEntry> for JournalEntry {
    fn from(e: stateset_core::JournalEntry) -> Self {
        Self {
            lines: e.lines.into_iter().map(Into::into).collect(),
            total_debits: e.total_debits.to_string(),
            total_credits: e.total_credits.to_string(),
            id: e.id.to_string(),
            entry_number: e.entry_number,
            description: e.description,
            status: format!("{:?}", e.status),
            entry_date: e.entry_date.to_string(),
        }
    }
}

#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct TrialBalance {
    #[pyo3(get)]
    pub(crate) total_debits: f64,
    #[pyo3(get)]
    pub(crate) total_debits_exact: String,
    #[pyo3(get)]
    pub(crate) total_credits: f64,
    #[pyo3(get)]
    pub(crate) total_credits_exact: String,
    #[pyo3(get)]
    pub(crate) is_balanced: bool,
}

impl TryFrom<stateset_core::TrialBalance> for TrialBalance {
    type Error = PyErr;

    fn try_from(t: stateset_core::TrialBalance) -> PyResult<Self> {
        let total_debits_exact = t.total_debits.to_string();
        let total_credits_exact = t.total_credits.to_string();
        Ok(Self {
            total_debits: to_f64_result(t.total_debits, "trial balance total debits")?,
            total_debits_exact,
            total_credits: to_f64_result(t.total_credits, "trial balance total credits")?,
            total_credits_exact,
            is_balanced: t.is_balanced,
        })
    }
}

// ============================================================================
// General Ledger API
// ============================================================================

#[pyclass]
pub struct GeneralLedgerApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl GeneralLedgerApi {
    /// Read posting configuration as JSON with snake_case field names.
    fn get_auto_posting_config(&self) -> PyResult<Option<String>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let config = commerce
            .general_ledger()
            .get_auto_posting_config()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        config.as_ref().map(|value| serialize_json(value, "posting configuration")).transpose()
    }

    /// Set validated posting configuration from JSON. Required before month-end close.
    fn set_auto_posting_config(&self, config_json: &str) -> PyResult<String> {
        let config: stateset_core::CreateAutoPostingConfig = serde_json::from_str(config_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid posting configuration: {}", e)))?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let config = commerce
            .general_ledger()
            .set_auto_posting_config(config)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        serialize_json(&config, "posting configuration")
    }

    #[pyo3(signature = (account_number, name, account_type, description=None))]
    fn create_account(
        &self,
        account_number: String,
        name: String,
        account_type: String,
        description: Option<String>,
    ) -> PyResult<GlAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let acct_type = match account_type.to_lowercase().as_str() {
            "asset" => stateset_core::AccountType::Asset,
            "liability" => stateset_core::AccountType::Liability,
            "equity" => stateset_core::AccountType::Equity,
            "revenue" => stateset_core::AccountType::Revenue,
            "expense" => stateset_core::AccountType::Expense,
            other => {
                return Err(unknown_variant(
                    "account_type",
                    other,
                    &["asset", "liability", "equity", "revenue", "expense"],
                ));
            }
        };
        let account = commerce
            .general_ledger()
            .create_account(stateset_core::CreateGlAccount {
                account_number,
                name,
                account_type: acct_type,
                description,
                account_sub_type: None,
                parent_account_id: None,
                is_header: None,
                is_posting: None,
                currency: None,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    fn get_account(&self, id: String) -> PyResult<Option<GlAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let account = commerce
            .general_ledger()
            .get_account(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(account)
    }

    fn get_account_by_number(&self, account_number: String) -> PyResult<Option<GlAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let account = commerce
            .general_ledger()
            .get_account_by_number(&account_number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(account)
    }

    fn list_accounts(&self) -> PyResult<Vec<GlAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let accounts = commerce
            .general_ledger()
            .list_accounts(Default::default())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(accounts)
    }

    fn get_journal_entry(&self, id: String) -> PyResult<Option<JournalEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let entry = commerce
            .general_ledger()
            .get_journal_entry(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.map(|e| e.into()))
    }

    fn post_journal_entry(&self, id: String, posted_by: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let entry = commerce
            .general_ledger()
            .post_journal_entry(uuid, &posted_by)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    #[pyo3(signature = (as_of_date=None))]
    fn get_trial_balance(&self, as_of_date: Option<String>) -> PyResult<TrialBalance> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let date = parse_optional_date(as_of_date.as_deref(), "as_of_date")?
            .unwrap_or_else(|| chrono::Utc::now().date_naive());
        let balance = commerce
            .general_ledger()
            .get_trial_balance(date)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(balance)
    }

    /// Initialize the standard chart of accounts.
    fn initialize_chart_of_accounts(&self) -> PyResult<Vec<GlAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let accounts = commerce
            .general_ledger()
            .initialize_chart_of_accounts()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(accounts)
    }

    /// Create an accounting period. Dates are ISO strings (YYYY-MM-DD).
    fn create_period(
        &self,
        period_name: String,
        fiscal_year: i32,
        period_number: i32,
        start_date: String,
        end_date: String,
    ) -> PyResult<GlPeriod> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let period = commerce
            .general_ledger()
            .create_period(stateset_core::CreateGlPeriod {
                period_name,
                fiscal_year,
                period_number,
                start_date: parse_iso_date_py(&start_date, "start_date")?,
                end_date: parse_iso_date_py(&end_date, "end_date")?,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create period: {}", e)))?;
        Ok(period.into())
    }

    /// Open a period (transition from future to open).
    fn open_period(&self, id: String) -> PyResult<GlPeriod> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let period = commerce
            .general_ledger()
            .open_period(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to open period: {}", e)))?;
        Ok(period.into())
    }

    /// Revalue foreign-currency account balances at the as-of exchange rate.
    ///
    /// `as_of_date` is an ISO date (YYYY-MM-DD); `base_currency` defaults to
    /// the store's configured base currency.
    #[pyo3(signature = (as_of_date, base_currency=None))]
    fn revalue(
        &self,
        as_of_date: String,
        base_currency: Option<String>,
    ) -> PyResult<RevaluationResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let date = chrono::NaiveDate::parse_from_str(&as_of_date, "%Y-%m-%d")
            .map_err(|_| PyValueError::new_err("Invalid date format"))?;
        let base = base_currency
            .map(|s| {
                s.parse::<stateset_core::Currency>()
                    .map_err(|_| PyValueError::new_err("Invalid base currency code"))
            })
            .transpose()?;
        let result = commerce
            .general_ledger()
            .revalue(date, base)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to revalue: {}", e)))?;
        Ok(result.into())
    }

    /// Close the month: post scheduled depreciation, recognize revenue
    /// through period end, revalue foreign-currency balances, then run the
    /// period close (closing entries + close period).
    ///
    /// Pass `dry_run=True` to compute per-step counts and amounts without
    /// writing anything.
    #[pyo3(signature = (
        period_id,
        dry_run=None,
        skip_depreciation=None,
        skip_revenue_recognition=None,
        skip_fx_revaluation=None,
        skip_period_close=None,
        fail_on_warnings=None,
        closed_by=None,
    ))]
    fn close_month(
        &self,
        period_id: String,
        dry_run: Option<bool>,
        skip_depreciation: Option<bool>,
        skip_revenue_recognition: Option<bool>,
        skip_fx_revaluation: Option<bool>,
        skip_period_close: Option<bool>,
        fail_on_warnings: Option<bool>,
        closed_by: Option<String>,
    ) -> PyResult<CloseMonthReport> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            period_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let report = commerce
            .general_ledger()
            .close_month(
                uuid,
                stateset_core::CloseMonthOptions {
                    dry_run: dry_run.unwrap_or(false),
                    skip_depreciation: skip_depreciation.unwrap_or(false),
                    skip_revenue_recognition: skip_revenue_recognition.unwrap_or(false),
                    skip_fx_revaluation: skip_fx_revaluation.unwrap_or(false),
                    skip_period_close: skip_period_close.unwrap_or(false),
                    fail_on_warnings: fail_on_warnings.unwrap_or(false),
                    closed_by,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to close month: {}", e)))?;
        Ok(report.into())
    }

    /// Get a GL accounting period by ID.
    fn get_period(&self, id: String) -> PyResult<Option<GlPeriod>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let period = commerce
            .general_ledger()
            .get_period(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(period.map(Into::into))
    }

    /// List GL accounting periods with optional filtering.
    #[pyo3(signature = (fiscal_year=None, status=None, limit=None, offset=None))]
    fn list_periods(
        &self,
        fiscal_year: Option<i32>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<GlPeriod>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "future" => Ok(stateset_core::PeriodStatus::Future),
                "open" => Ok(stateset_core::PeriodStatus::Open),
                "closed" => Ok(stateset_core::PeriodStatus::Closed),
                "locked" => Ok(stateset_core::PeriodStatus::Locked),
                other => {
                    Err(unknown_variant("status", other, &["future", "open", "closed", "locked"]))
                }
            })
            .transpose()?;
        let periods = commerce
            .general_ledger()
            .list_periods(stateset_core::GlPeriodFilter {
                fiscal_year,
                status: parsed_status,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(periods.into_iter().map(Into::into).collect())
    }

    /// Close an open accounting period.
    fn close_period(&self, id: String, closed_by: String) -> PyResult<GlPeriod> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let period = commerce
            .general_ledger()
            .close_period(uuid, &closed_by)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(period.into())
    }

    /// Permanently lock a closed accounting period.
    fn lock_period(&self, id: String, locked_by: String) -> PyResult<GlPeriod> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let period = commerce
            .general_ledger()
            .lock_period(uuid, &locked_by)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(period.into())
    }

    /// Reopen a closed accounting period for adjustments.
    fn reopen_period(&self, id: String) -> PyResult<GlPeriod> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let period = commerce
            .general_ledger()
            .reopen_period(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(period.into())
    }

    /// Re-close a reopened period (voids standing closing entry and posts fresh close).
    fn reclose_period(&self, period_id: String, closed_by: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            period_id.parse().map_err(|_| PyValueError::new_err("Invalid period UUID"))?;
        let entry = commerce
            .general_ledger()
            .reclose_period(uuid, &closed_by)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Create a balanced double-entry journal entry.
    #[pyo3(signature = (entry_date, description, lines, auto_post=None, source_document_type=None, source_document_id=None))]
    fn create_journal_entry(
        &self,
        entry_date: String,
        description: String,
        lines: Vec<CreateJournalEntryLineInput>,
        auto_post: Option<bool>,
        source_document_type: Option<String>,
        source_document_id: Option<String>,
    ) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let input = build_create_journal_entry(
            &entry_date,
            description,
            lines,
            auto_post,
            source_document_type,
            source_document_id,
        )?;
        let entry = commerce
            .general_ledger()
            .create_journal_entry(input)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Create a balanced journal entry recording an explicit authenticated actor.
    #[pyo3(signature = (entry_date, description, lines, actor, auto_post=None, source_document_type=None, source_document_id=None))]
    #[allow(clippy::too_many_arguments)]
    fn create_journal_entry_as(
        &self,
        entry_date: String,
        description: String,
        lines: Vec<CreateJournalEntryLineInput>,
        actor: String,
        auto_post: Option<bool>,
        source_document_type: Option<String>,
        source_document_id: Option<String>,
    ) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let input = build_create_journal_entry(
            &entry_date,
            description,
            lines,
            auto_post,
            source_document_type,
            source_document_id,
        )?;
        let entry = commerce
            .general_ledger()
            .create_journal_entry_as(input, &actor)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// List journal entries with optional filtering.
    #[pyo3(signature = (period_id=None, status=None, account_id=None, from_date=None, to_date=None, source_document_type=None, limit=None, offset=None))]
    #[allow(clippy::too_many_arguments)]
    fn list_journal_entries(
        &self,
        period_id: Option<String>,
        status: Option<String>,
        account_id: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        source_document_type: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<JournalEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "draft" => Ok(stateset_core::JournalEntryStatus::Draft),
                "pending" => Ok(stateset_core::JournalEntryStatus::Pending),
                "posted" => Ok(stateset_core::JournalEntryStatus::Posted),
                "voided" => Ok(stateset_core::JournalEntryStatus::Voided),
                "reversed" => Ok(stateset_core::JournalEntryStatus::Reversed),
                other => Err(unknown_variant(
                    "status",
                    other,
                    &["draft", "pending", "posted", "voided", "reversed"],
                )),
            })
            .transpose()?;
        let entries = commerce
            .general_ledger()
            .list_journal_entries(stateset_core::JournalEntryFilter {
                period_id: parse_optional_uuid(period_id.as_deref(), "period_id")?,
                status: parsed_status,
                account_id: parse_optional_uuid(account_id.as_deref(), "account_id")?,
                from_date: parse_optional_date(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_date(to_date.as_deref(), "to_date")?,
                source_document_type,
                limit,
                offset,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entries.into_iter().map(Into::into).collect())
    }

    /// Void a journal entry.
    fn void_journal_entry(&self, id: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let entry = commerce
            .general_ledger()
            .void_journal_entry(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Reverse a posted journal entry on `reversal_date` (YYYY-MM-DD).
    fn reverse_journal_entry(&self, id: String, reversal_date: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let date = parse_iso_date_py(&reversal_date, "reversal_date")?;
        let entry = commerce
            .general_ledger()
            .reverse_journal_entry(uuid, date)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Generate a balance sheet as of `as_of_date` (YYYY-MM-DD, defaults to today).
    #[pyo3(signature = (as_of_date=None))]
    fn get_balance_sheet(&self, as_of_date: Option<String>) -> PyResult<BalanceSheet> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let date = parse_optional_date(as_of_date.as_deref(), "as_of_date")?
            .unwrap_or_else(|| chrono::Utc::now().date_naive());
        let sheet = commerce
            .general_ledger()
            .get_balance_sheet(date)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(sheet)
    }

    /// Generate an income statement for `start_date`..`end_date` (YYYY-MM-DD).
    fn get_income_statement(
        &self,
        start_date: String,
        end_date: String,
    ) -> PyResult<IncomeStatement> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let start = parse_iso_date_py(&start_date, "start_date")?;
        let end = parse_iso_date_py(&end_date, "end_date")?;
        let stmt = commerce
            .general_ledger()
            .get_income_statement(start, end)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(stmt)
    }

    /// Get the balance of an account as of an optional ISO date (YYYY-MM-DD).
    #[pyo3(signature = (account_id, as_of_date=None))]
    fn get_account_balance(
        &self,
        account_id: String,
        as_of_date: Option<String>,
    ) -> PyResult<Option<f64>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            account_id.parse().map_err(|_| PyValueError::new_err("Invalid account UUID"))?;
        let date = parse_optional_date(as_of_date.as_deref(), "as_of_date")?;
        let bal = commerce
            .general_ledger()
            .get_account_balance(uuid, date)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        bal.map(|d| to_f64_result(d, "account balance")).transpose()
    }

    /// Update a GL account.
    #[pyo3(signature = (id, name=None, description=None, parent_account_id=None, status=None))]
    fn update_account(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        parent_account_id: Option<String>,
        status: Option<String>,
    ) -> PyResult<GlAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid account UUID"))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::AccountStatus>()
                    .map_err(|_| unknown_variant("status", s, &["active", "inactive", "archived"]))
            })
            .transpose()?;
        let account = commerce
            .general_ledger()
            .update_account(
                uuid,
                stateset_core::UpdateGlAccount {
                    name,
                    description,
                    parent_account_id: parse_optional_uuid(
                        parent_account_id.as_deref(),
                        "parent_account_id",
                    )?,
                    status: parsed_status,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(account)
    }

    /// Delete a GL account (only when it has no transactions).
    fn delete_account(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid account UUID"))?;
        commerce
            .general_ledger()
            .delete_account(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Get the full GL account hierarchy.
    fn get_account_hierarchy(&self) -> PyResult<Vec<GlAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let accounts = commerce
            .general_ledger()
            .get_account_hierarchy()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(accounts)
    }

    /// Create multiple GL accounts in a batch.
    fn create_accounts_batch(
        &self,
        inputs: Vec<CreateGlAccountInput>,
    ) -> PyResult<GlAccountBatchResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mut core_inputs = Vec::with_capacity(inputs.len());
        for input in inputs {
            let acct_type = match input.account_type.to_lowercase().as_str() {
                "asset" => stateset_core::AccountType::Asset,
                "liability" => stateset_core::AccountType::Liability,
                "equity" => stateset_core::AccountType::Equity,
                "revenue" => stateset_core::AccountType::Revenue,
                "expense" => stateset_core::AccountType::Expense,
                other => {
                    return Err(unknown_variant(
                        "account_type",
                        other,
                        &["asset", "liability", "equity", "revenue", "expense"],
                    ));
                }
            };
            core_inputs.push(stateset_core::CreateGlAccount {
                account_number: input.account_number,
                name: input.name,
                description: input.description,
                account_type: acct_type,
                account_sub_type: None,
                parent_account_id: None,
                is_header: None,
                is_posting: Some(true),
                currency: parse_optional_currency(input.currency.as_deref(), "currency")?,
            });
        }
        let batch = commerce
            .general_ledger()
            .create_accounts_batch(core_inputs)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        let succeeded = convert_outputs(batch.succeeded)?;
        let failed = batch
            .failed
            .into_iter()
            .map(|err| GlAccountBatchError {
                index: u32::try_from(err.index).unwrap_or(u32::MAX),
                id: err.id,
                error: err.error,
            })
            .collect();
        Ok(GlAccountBatchResult {
            succeeded,
            failed,
            total_attempted: u32::try_from(batch.total_attempted).unwrap_or(u32::MAX),
            success_count: u32::try_from(batch.success_count).unwrap_or(u32::MAX),
            failure_count: u32::try_from(batch.failure_count).unwrap_or(u32::MAX),
        })
    }

    /// Fetch multiple GL accounts by IDs.
    fn get_accounts_batch(&self, ids: Vec<String>) -> PyResult<Vec<GlAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuids: Vec<uuid::Uuid> = ids
            .into_iter()
            .map(|s| s.parse().map_err(|_| PyValueError::new_err("Invalid account UUID")))
            .collect::<PyResult<_>>()?;
        let accounts = commerce
            .general_ledger()
            .get_accounts_batch(uuids)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(accounts)
    }

    /// Get the current open accounting period.
    fn get_current_period(&self) -> PyResult<Option<GlPeriod>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let period = commerce
            .general_ledger()
            .get_current_period()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(period.map(Into::into))
    }

    /// Get the accounting period covering an ISO date (`YYYY-MM-DD`).
    fn get_period_for_date(&self, date: String) -> PyResult<Option<GlPeriod>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed = parse_iso_date_py(&date, "date")?;
        let period = commerce
            .general_ledger()
            .get_period_for_date(parsed)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(period.map(Into::into))
    }

    /// Run period close (generate closing entry and close the period).
    fn run_period_close(&self, period_id: String, closed_by: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            period_id.parse().map_err(|_| PyValueError::new_err("Invalid period UUID"))?;
        let entry = commerce
            .general_ledger()
            .run_period_close(uuid, &closed_by)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Get a journal entry by entry number.
    fn get_journal_entry_by_number(&self, number: String) -> PyResult<Option<JournalEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let entry = commerce
            .general_ledger()
            .get_journal_entry_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.map(Into::into))
    }

    /// Get all lines for a journal entry.
    fn get_journal_entry_lines(&self, journal_entry_id: String) -> PyResult<Vec<JournalEntryLine>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = journal_entry_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid journal entry UUID"))?;
        let lines = commerce
            .general_ledger()
            .get_journal_entry_lines(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(lines.into_iter().map(Into::into).collect())
    }

    /// Get journal entry lines for an account with optional filtering.
    #[pyo3(signature = (account_id, period_id=None, status=None, from_date=None, to_date=None, source_document_type=None, limit=None, offset=None))]
    #[allow(clippy::too_many_arguments)]
    fn get_account_transactions(
        &self,
        account_id: String,
        period_id: Option<String>,
        status: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        source_document_type: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<JournalEntryLine>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            account_id.parse().map_err(|_| PyValueError::new_err("Invalid account UUID"))?;
        let parsed_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "draft" => Ok(stateset_core::JournalEntryStatus::Draft),
                "pending" => Ok(stateset_core::JournalEntryStatus::Pending),
                "posted" => Ok(stateset_core::JournalEntryStatus::Posted),
                "voided" => Ok(stateset_core::JournalEntryStatus::Voided),
                "reversed" => Ok(stateset_core::JournalEntryStatus::Reversed),
                other => Err(unknown_variant(
                    "status",
                    other,
                    &["draft", "pending", "posted", "voided", "reversed"],
                )),
            })
            .transpose()?;
        let lines = commerce
            .general_ledger()
            .get_account_transactions(
                uuid,
                stateset_core::JournalEntryFilter {
                    period_id: parse_optional_uuid(period_id.as_deref(), "period_id")?,
                    status: parsed_status,
                    from_date: parse_optional_date(from_date.as_deref(), "from_date")?,
                    to_date: parse_optional_date(to_date.as_deref(), "to_date")?,
                    source_document_type,
                    limit,
                    offset,
                    ..Default::default()
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(lines.into_iter().map(Into::into).collect())
    }

    /// Auto-post a customer invoice (debit AR, credit Revenue).
    fn auto_post_invoice(&self, invoice_id: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            invoice_id.parse().map_err(|_| PyValueError::new_err("Invalid invoice UUID"))?;
        let entry = commerce
            .general_ledger()
            .auto_post_invoice(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Auto-post a received payment (debit Cash, credit AR).
    fn auto_post_payment_received(&self, payment_id: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            payment_id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;
        let entry = commerce
            .general_ledger()
            .auto_post_payment_received(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Auto-post a supplier bill (debit Inventory/Expense, credit AP).
    fn auto_post_bill(&self, bill_id: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            bill_id.parse().map_err(|_| PyValueError::new_err("Invalid bill UUID"))?;
        let entry = commerce
            .general_ledger()
            .auto_post_bill(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Auto-post a supplier bill payment (debit AP, credit Cash).
    fn auto_post_bill_payment(&self, payment_id: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            payment_id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;
        let entry = commerce
            .general_ledger()
            .auto_post_bill_payment(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Auto-post inventory cost (COGS on sale).
    fn auto_post_inventory_cost(
        &self,
        cost_transaction_id: String,
    ) -> PyResult<Option<JournalEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = cost_transaction_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid cost transaction UUID"))?;
        let entry = commerce
            .general_ledger()
            .auto_post_inventory_cost(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.map(Into::into))
    }

    /// Auto-post a customer credit memo.
    fn auto_post_credit_memo(&self, credit_memo_id: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = credit_memo_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid credit memo UUID"))?;
        let entry = commerce
            .general_ledger()
            .auto_post_credit_memo(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }

    /// Auto-post a bad-debt write-off.
    fn auto_post_write_off(&self, write_off_id: String) -> PyResult<JournalEntry> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            write_off_id.parse().map_err(|_| PyValueError::new_err("Invalid write-off UUID"))?;
        let entry = commerce
            .general_ledger()
            .auto_post_write_off(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entry.into())
    }
}

fn build_create_journal_entry(
    entry_date: &str,
    description: String,
    lines: Vec<CreateJournalEntryLineInput>,
    auto_post: Option<bool>,
    source_document_type: Option<String>,
    source_document_id: Option<String>,
) -> PyResult<stateset_core::CreateJournalEntry> {
    let date = parse_iso_date_py(entry_date, "entry_date")?;
    let parsed_lines = lines
        .into_iter()
        .map(|l| {
            let account_id = l
                .account_id
                .parse()
                .map_err(|_| PyValueError::new_err("Invalid account UUID in journal line"))?;
            Ok(stateset_core::CreateJournalEntryLine {
                account_id,
                description: l.description,
                debit_amount: decimal_from_f64(l.debit_amount, "debit_amount")?,
                credit_amount: decimal_from_f64(l.credit_amount, "credit_amount")?,
                reference_type: l.reference_type,
                reference_id: parse_optional_uuid(l.reference_id.as_deref(), "reference_id")?,
            })
        })
        .collect::<PyResult<Vec<_>>>()?;
    Ok(stateset_core::CreateJournalEntry {
        entry_date: date,
        entry_type: None,
        description,
        lines: parsed_lines,
        source_document_type,
        source_document_id: parse_optional_uuid(
            source_document_id.as_deref(),
            "source_document_id",
        )?,
        auto_post,
        fx: None,
    })
}

/// Input line for creating a double-entry journal entry.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateJournalEntryLineInput {
    #[pyo3(get, set)]
    pub(crate) account_id: String,
    #[pyo3(get, set)]
    pub(crate) debit_amount: f64,
    #[pyo3(get, set)]
    pub(crate) credit_amount: f64,
    #[pyo3(get, set)]
    pub(crate) description: Option<String>,
    #[pyo3(get, set)]
    pub(crate) reference_type: Option<String>,
    #[pyo3(get, set)]
    pub(crate) reference_id: Option<String>,
}

#[pymethods]
impl CreateJournalEntryLineInput {
    #[new]
    #[pyo3(signature = (account_id, debit_amount=0.0, credit_amount=0.0, description=None, reference_type=None, reference_id=None))]
    fn new(
        account_id: String,
        debit_amount: f64,
        credit_amount: f64,
        description: Option<String>,
        reference_type: Option<String>,
        reference_id: Option<String>,
    ) -> Self {
        Self { account_id, debit_amount, credit_amount, description, reference_type, reference_id }
    }
}

/// Balance sheet report.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BalanceSheet {
    #[pyo3(get)]
    pub(crate) as_of_date: String,
    #[pyo3(get)]
    pub(crate) total_assets: f64,
    #[pyo3(get)]
    pub(crate) total_assets_exact: String,
    #[pyo3(get)]
    pub(crate) total_liabilities: f64,
    #[pyo3(get)]
    pub(crate) total_liabilities_exact: String,
    #[pyo3(get)]
    pub(crate) total_equity: f64,
    #[pyo3(get)]
    pub(crate) total_equity_exact: String,
    #[pyo3(get)]
    pub(crate) is_balanced: bool,
}

impl TryFrom<stateset_core::BalanceSheet> for BalanceSheet {
    type Error = PyErr;

    fn try_from(b: stateset_core::BalanceSheet) -> PyResult<Self> {
        let is_balanced = b.is_balanced();
        let total_assets_exact = b.total_assets.to_string();
        let total_liabilities_exact = b.total_liabilities.to_string();
        let total_equity_exact = b.total_equity.to_string();
        Ok(Self {
            as_of_date: b.as_of_date.to_string(),
            total_assets: to_f64_result(b.total_assets, "total_assets")?,
            total_assets_exact,
            total_liabilities: to_f64_result(b.total_liabilities, "total_liabilities")?,
            total_liabilities_exact,
            total_equity: to_f64_result(b.total_equity, "total_equity")?,
            total_equity_exact,
            is_balanced,
        })
    }
}

/// Income statement report.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct IncomeStatement {
    #[pyo3(get)]
    pub(crate) period_start: String,
    #[pyo3(get)]
    pub(crate) period_end: String,
    #[pyo3(get)]
    pub(crate) total_revenue: f64,
    #[pyo3(get)]
    pub(crate) total_revenue_exact: String,
    #[pyo3(get)]
    pub(crate) total_expenses: f64,
    #[pyo3(get)]
    pub(crate) total_expenses_exact: String,
    #[pyo3(get)]
    pub(crate) net_income: f64,
    #[pyo3(get)]
    pub(crate) net_income_exact: String,
}

impl TryFrom<stateset_core::IncomeStatement> for IncomeStatement {
    type Error = PyErr;

    fn try_from(s: stateset_core::IncomeStatement) -> PyResult<Self> {
        let total_revenue_exact = s.total_revenue.to_string();
        let total_expenses_exact = s.total_expenses.to_string();
        let net_income_exact = s.net_income.to_string();
        Ok(Self {
            period_start: s.period_start.to_string(),
            period_end: s.period_end.to_string(),
            total_revenue: to_f64_result(s.total_revenue, "total_revenue")?,
            total_revenue_exact,
            total_expenses: to_f64_result(s.total_expenses, "total_expenses")?,
            total_expenses_exact,
            net_income: to_f64_result(s.net_income, "net_income")?,
            net_income_exact,
        })
    }
}

// ============================================================================
// General Ledger: periods, FX revaluation, month-end close
// ============================================================================

/// An accounting period.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct GlPeriod {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) period_name: String,
    #[pyo3(get)]
    pub(crate) fiscal_year: i32,
    #[pyo3(get)]
    pub(crate) period_number: i32,
    /// ISO date (YYYY-MM-DD)
    #[pyo3(get)]
    pub(crate) start_date: String,
    /// ISO date (YYYY-MM-DD)
    #[pyo3(get)]
    pub(crate) end_date: String,
    /// One of `future`, `open`, `closed`, `locked`
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) closed_by: Option<String>,
}

impl From<stateset_core::GlPeriod> for GlPeriod {
    fn from(p: stateset_core::GlPeriod) -> Self {
        Self {
            id: p.id.to_string(),
            period_name: p.period_name,
            fiscal_year: p.fiscal_year,
            period_number: p.period_number,
            start_date: p.start_date.to_string(),
            end_date: p.end_date.to_string(),
            status: p.status.to_string(),
            closed_by: p.closed_by,
        }
    }
}

/// One revalued account line. Money values are exact decimal strings.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RevaluationLine {
    #[pyo3(get)]
    pub(crate) account_id: String,
    #[pyo3(get)]
    pub(crate) account_number: String,
    #[pyo3(get)]
    pub(crate) account_name: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    /// Side that increases this account: debit or credit
    #[pyo3(get)]
    pub(crate) normal_balance: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) foreign_balance: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) carrying_value: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) rate: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) revalued_value: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) adjustment: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) unrealized_gain_loss: String,
}

impl From<stateset_core::RevaluationLine> for RevaluationLine {
    fn from(l: stateset_core::RevaluationLine) -> Self {
        Self {
            account_id: l.account_id.to_string(),
            account_number: l.account_number,
            account_name: l.account_name,
            currency: l.currency.to_string(),
            normal_balance: match l.normal_balance {
                stateset_core::BalanceSide::Debit => "debit".to_string(),
                stateset_core::BalanceSide::Credit => "credit".to_string(),
                _ => "unknown".to_string(),
            },
            foreign_balance: l.foreign_balance.to_string(),
            carrying_value: l.carrying_value.to_string(),
            rate: l.rate.to_string(),
            revalued_value: l.revalued_value.to_string(),
            adjustment: l.adjustment.to_string(),
            unrealized_gain_loss: l.unrealized_gain_loss.to_string(),
        }
    }
}

/// Result of an FX revaluation run.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RevaluationResult {
    /// ISO date (YYYY-MM-DD)
    #[pyo3(get)]
    pub(crate) as_of_date: String,
    #[pyo3(get)]
    pub(crate) base_currency: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) total_unrealized_gain_loss: String,
    #[pyo3(get)]
    pub(crate) lines: Vec<RevaluationLine>,
    /// Balanced adjusting entry; None when no adjustment was required.
    #[pyo3(get)]
    pub(crate) journal_entry: Option<JournalEntry>,
}

impl From<stateset_core::RevaluationResult> for RevaluationResult {
    fn from(r: stateset_core::RevaluationResult) -> Self {
        Self {
            as_of_date: r.as_of_date.to_string(),
            base_currency: r.base_currency.to_string(),
            total_unrealized_gain_loss: r.total_unrealized_gain_loss.to_string(),
            lines: r.lines.into_iter().map(Into::into).collect(),
            journal_entry: r.journal_entry.map(Into::into),
        }
    }
}

/// One step of a month-end close run.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CloseMonthStep {
    /// One of `executed`, `skipped`, `dry_run`
    #[pyo3(get)]
    pub(crate) status: String,
    /// Entries posted (or that would be posted in a dry run)
    #[pyo3(get)]
    pub(crate) entry_count: i64,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) total_amount: String,
    /// Per-item failures that did not abort the close
    #[pyo3(get)]
    pub(crate) warnings: Vec<String>,
    /// Warnings that record a per-item failure (vs informational skip notes)
    #[pyo3(get)]
    pub(crate) failed_item_count: i64,
}

impl From<stateset_core::CloseMonthStepReport> for CloseMonthStep {
    fn from(step: stateset_core::CloseMonthStepReport) -> Self {
        Self {
            status: step.status.to_string(),
            entry_count: i64::try_from(step.entry_count).unwrap_or(i64::MAX),
            total_amount: step.total_amount.to_string(),
            warnings: step.warnings,
            failed_item_count: i64::try_from(step.failed_item_count).unwrap_or(i64::MAX),
        }
    }
}

/// Report from a month-end close run.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CloseMonthReport {
    #[pyo3(get)]
    pub(crate) period_id: String,
    #[pyo3(get)]
    pub(crate) period_name: String,
    #[pyo3(get)]
    pub(crate) dry_run: bool,
    /// Step 1: scheduled depreciation due through period end
    #[pyo3(get)]
    pub(crate) depreciation: CloseMonthStep,
    /// Step 2: deferred revenue recognized through period end
    #[pyo3(get)]
    pub(crate) revenue_recognition: CloseMonthStep,
    /// Step 3: FX revaluation as of period end
    #[pyo3(get)]
    pub(crate) fx_revaluation: CloseMonthStep,
    /// Step 4: closing entries + close period
    #[pyo3(get)]
    pub(crate) period_close: CloseMonthStep,
    /// Posted closing entry; None for dry runs or skipped closes
    #[pyo3(get)]
    pub(crate) closing_entry: Option<JournalEntry>,
    /// Period status after the run (`closed` after a real close)
    #[pyo3(get)]
    pub(crate) period_status: String,
}

impl From<stateset_core::CloseMonthReport> for CloseMonthReport {
    fn from(r: stateset_core::CloseMonthReport) -> Self {
        Self {
            period_id: r.period_id.to_string(),
            period_name: r.period_name,
            dry_run: r.dry_run,
            depreciation: r.depreciation.into(),
            revenue_recognition: r.revenue_recognition.into(),
            fx_revaluation: r.fx_revaluation.into(),
            period_close: r.period_close.into(),
            closing_entry: r.closing_entry.map(Into::into),
            period_status: r.period_status.to_string(),
        }
    }
}

/// Input item for `create_accounts_batch`.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct CreateGlAccountInput {
    #[pyo3(get, set)]
    pub(crate) account_number: String,
    #[pyo3(get, set)]
    pub(crate) name: String,
    #[pyo3(get, set)]
    pub(crate) account_type: String,
    #[pyo3(get, set)]
    pub(crate) description: Option<String>,
    #[pyo3(get, set)]
    pub(crate) currency: Option<String>,
}

#[pymethods]
impl CreateGlAccountInput {
    #[new]
    #[pyo3(signature = (account_number, name, account_type, description=None, currency=None))]
    fn new(
        account_number: String,
        name: String,
        account_type: String,
        description: Option<String>,
        currency: Option<String>,
    ) -> Self {
        Self { account_number, name, account_type, description, currency }
    }
}

/// One failed item inside a `GlAccountBatchResult`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct GlAccountBatchError {
    #[pyo3(get)]
    pub(crate) index: u32,
    #[pyo3(get)]
    pub(crate) id: Option<String>,
    #[pyo3(get)]
    pub(crate) error: String,
}

/// Result of creating GL accounts in a batch.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct GlAccountBatchResult {
    #[pyo3(get)]
    pub(crate) succeeded: Vec<GlAccount>,
    #[pyo3(get)]
    pub(crate) failed: Vec<GlAccountBatchError>,
    #[pyo3(get)]
    pub(crate) total_attempted: u32,
    #[pyo3(get)]
    pub(crate) success_count: u32,
    #[pyo3(get)]
    pub(crate) failure_count: u32,
}
