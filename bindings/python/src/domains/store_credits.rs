#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Store Credits  (money as exact decimal STRINGS, not f64)
// ============================================================================

#[pyclass]
pub struct StoreCredit {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) original_balance: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) current_balance: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) reason: String,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) note: Option<String>,
    #[pyo3(get)]
    pub(crate) expires_at: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::StoreCredit> for StoreCredit {
    fn from(c: stateset_core::StoreCredit) -> Self {
        Self {
            id: c.id.to_string(),
            customer_id: c.customer_id.to_string(),
            original_balance: c.original_balance.to_string(),
            current_balance: c.current_balance.to_string(),
            currency: c.currency.to_string(),
            status: format!("{}", c.status),
            reason: format!("{}", c.reason),
            reference_id: c.reference_id,
            note: c.note,
            expires_at: c.expires_at.map(|d| d.to_rfc3339()),
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct StoreCreditTransaction {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) store_credit_id: String,
    /// Exact decimal string (positive = credit, negative = debit)
    #[pyo3(get)]
    pub(crate) amount: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) balance_after: String,
    #[pyo3(get)]
    pub(crate) transaction_type: String,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::StoreCreditTransaction> for StoreCreditTransaction {
    fn from(t: stateset_core::StoreCreditTransaction) -> Self {
        Self {
            id: t.id.to_string(),
            store_credit_id: t.store_credit_id.to_string(),
            amount: t.amount.to_string(),
            balance_after: t.balance_after.to_string(),
            transaction_type: format!("{}", t.transaction_type),
            reference_id: t.reference_id,
            created_at: t.created_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct StoreCredits {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl StoreCredits {
    /// Whether the store-credits backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.store_credits().is_supported())
    }

    /// Issue a store credit to a customer. `amount` is an exact decimal string
    /// (e.g. "25.00"). `reason` is one of return, loyalty, compensation,
    /// promotion, manual, gift_card (defaults to "return"). `expires_at` is an
    /// RFC 3339 timestamp.
    #[pyo3(signature = (customer_id, amount, currency, reason=None, reference_id=None, note=None, expires_at=None))]
    #[allow(clippy::too_many_arguments)]
    fn create(
        &self,
        customer_id: String,
        amount: String,
        currency: String,
        reason: Option<String>,
        reference_id: Option<String>,
        note: Option<String>,
        expires_at: Option<String>,
    ) -> PyResult<StoreCredit> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let customer_uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let amount = amount
            .parse::<Decimal>()
            .map_err(|_| PyValueError::new_err("Invalid amount decimal"))?;
        let currency = currency
            .parse::<CurrencyCode>()
            .map_err(|_| PyValueError::new_err("Invalid currency code"))?;
        let reason = match reason.as_deref() {
            Some(s) => s
                .parse::<stateset_core::StoreCreditReason>()
                .map_err(|_| PyValueError::new_err("Invalid store credit reason"))?,
            None => stateset_core::StoreCreditReason::default(),
        };
        let expires_at = match expires_at.as_deref() {
            Some(s) => Some(
                chrono::DateTime::parse_from_rfc3339(s)
                    .map_err(|_| PyValueError::new_err("Invalid expires_at RFC 3339 timestamp"))?
                    .with_timezone(&chrono::Utc),
            ),
            None => None,
        };
        let credit = commerce
            .store_credits()
            .create(stateset_core::CreateStoreCredit {
                customer_id: customer_uuid.into(),
                amount,
                currency,
                reason,
                reference_id,
                note,
                expires_at,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create store credit: {}", e))
            })?;
        Ok(credit.into())
    }

    /// Get a store credit by ID.
    fn get(&self, id: String) -> PyResult<Option<StoreCredit>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let credit = commerce
            .store_credits()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get store credit: {}", e)))?;
        Ok(credit.map(Into::into))
    }

    /// List store credits, optionally filtered by customer, status, or reason.
    #[pyo3(signature = (customer_id=None, status=None, reason=None, limit=None, offset=None))]
    fn list(
        &self,
        customer_id: Option<String>,
        status: Option<String>,
        reason: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<StoreCredit>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let customer_id = match customer_id.as_deref() {
            Some(s) => Some(
                s.parse::<uuid::Uuid>()
                    .map_err(|_| PyValueError::new_err("Invalid customer UUID"))?
                    .into(),
            ),
            None => None,
        };
        let status = match status.as_deref() {
            Some(s) => Some(
                s.parse::<stateset_core::StoreCreditStatus>()
                    .map_err(|_| PyValueError::new_err("Invalid store credit status"))?,
            ),
            None => None,
        };
        let reason = match reason.as_deref() {
            Some(s) => Some(
                s.parse::<stateset_core::StoreCreditReason>()
                    .map_err(|_| PyValueError::new_err("Invalid store credit reason"))?,
            ),
            None => None,
        };
        let credits = commerce
            .store_credits()
            .list(stateset_core::StoreCreditFilter { customer_id, status, reason, limit, offset })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list store credits: {}", e)))?;
        Ok(credits.into_iter().map(Into::into).collect())
    }

    /// Adjust a store credit balance. `amount` is a signed decimal string
    /// ("10.00" adds, "-10.00" subtracts). The balance may not go below zero.
    #[pyo3(signature = (id, amount, note=None, reference_id=None))]
    fn adjust(
        &self,
        id: String,
        amount: String,
        note: Option<String>,
        reference_id: Option<String>,
    ) -> PyResult<StoreCredit> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let amount = amount
            .parse::<Decimal>()
            .map_err(|_| PyValueError::new_err("Invalid amount decimal"))?;
        let credit = commerce
            .store_credits()
            .adjust(uuid.into(), stateset_core::AdjustStoreCredit { amount, note, reference_id })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to adjust store credit: {}", e))
            })?;
        Ok(credit.into())
    }

    /// Apply (redeem) an amount from a store credit, returning the ledger
    /// transaction. `amount` is a decimal string.
    #[pyo3(signature = (id, amount, reference_id=None))]
    fn apply(
        &self,
        id: String,
        amount: String,
        reference_id: Option<String>,
    ) -> PyResult<StoreCreditTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let amount = amount
            .parse::<Decimal>()
            .map_err(|_| PyValueError::new_err("Invalid amount decimal"))?;
        let txn = commerce
            .store_credits()
            .apply(uuid.into(), amount, reference_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to apply store credit: {}", e)))?;
        Ok(txn.into())
    }

    /// Get the transaction history for a store credit.
    fn get_transactions(&self, store_credit_id: String) -> PyResult<Vec<StoreCreditTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            store_credit_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let txns = commerce
            .store_credits()
            .get_transactions(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get transactions: {}", e)))?;
        Ok(txns.into_iter().map(Into::into).collect())
    }
}
