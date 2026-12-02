#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Gift Cards  (money as exact decimal STRINGS, not f64)
// ============================================================================

#[pyclass]
pub struct GiftCard {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) code: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) initial_balance: String,
    /// Exact decimal string
    #[pyo3(get)]
    pub(crate) current_balance: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) recipient_email: Option<String>,
    #[pyo3(get)]
    pub(crate) sender_name: Option<String>,
    #[pyo3(get)]
    pub(crate) message: Option<String>,
    #[pyo3(get)]
    pub(crate) expires_at: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::GiftCard> for GiftCard {
    fn from(g: stateset_core::GiftCard) -> Self {
        Self {
            id: g.id.to_string(),
            code: g.code,
            initial_balance: g.initial_balance.to_string(),
            current_balance: g.current_balance.to_string(),
            currency: g.currency.to_string(),
            status: format!("{}", g.status),
            recipient_email: g.recipient_email,
            sender_name: g.sender_name,
            message: g.message,
            expires_at: g.expires_at.map(|d| d.to_rfc3339()),
            created_at: g.created_at.to_rfc3339(),
            updated_at: g.updated_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct GiftCardTransaction {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) gift_card_id: String,
    /// Exact decimal string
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

impl From<stateset_core::GiftCardTransaction> for GiftCardTransaction {
    fn from(t: stateset_core::GiftCardTransaction) -> Self {
        Self {
            id: t.id.to_string(),
            gift_card_id: t.gift_card_id.to_string(),
            amount: t.amount.to_string(),
            balance_after: t.balance_after.to_string(),
            transaction_type: format!("{}", t.transaction_type),
            reference_id: t.reference_id,
            created_at: t.created_at.to_rfc3339(),
        }
    }
}

#[pyclass]
pub struct GiftCards {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl GiftCards {
    /// Whether the gift-cards backend is available on this engine build.
    fn is_supported(&self) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.gift_cards().is_supported())
    }

    /// Create a gift card. `initial_balance` and money amounts are exact
    /// decimal strings (e.g. "50.00"). `expires_at` is an RFC 3339 timestamp.
    #[pyo3(signature = (initial_balance, currency, code=None, recipient_email=None, sender_name=None, message=None, expires_at=None))]
    #[allow(clippy::too_many_arguments)]
    fn create(
        &self,
        initial_balance: String,
        currency: String,
        code: Option<String>,
        recipient_email: Option<String>,
        sender_name: Option<String>,
        message: Option<String>,
        expires_at: Option<String>,
    ) -> PyResult<GiftCard> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let initial_balance = initial_balance
            .parse::<Decimal>()
            .map_err(|_| PyValueError::new_err("Invalid initial_balance decimal"))?;
        let currency = currency
            .parse::<CurrencyCode>()
            .map_err(|_| PyValueError::new_err("Invalid currency code"))?;
        let expires_at = match expires_at.as_deref() {
            Some(s) => Some(
                chrono::DateTime::parse_from_rfc3339(s)
                    .map_err(|_| PyValueError::new_err("Invalid expires_at RFC 3339 timestamp"))?
                    .with_timezone(&chrono::Utc),
            ),
            None => None,
        };
        let card = commerce
            .gift_cards()
            .create(stateset_core::CreateGiftCard {
                code,
                initial_balance,
                currency,
                recipient_email,
                sender_name,
                message,
                expires_at,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create gift card: {}", e)))?;
        Ok(card.into())
    }

    /// Get a gift card by ID.
    fn get(&self, id: String) -> PyResult<Option<GiftCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let card = commerce
            .gift_cards()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get gift card: {}", e)))?;
        Ok(card.map(Into::into))
    }

    /// Get a gift card by its redemption code.
    fn get_by_code(&self, code: String) -> PyResult<Option<GiftCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let card = commerce
            .gift_cards()
            .get_by_code(&code)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get gift card: {}", e)))?;
        Ok(card.map(Into::into))
    }

    /// Update a gift card's status and/or recipient email.
    #[pyo3(signature = (id, status=None, recipient_email=None))]
    fn update(
        &self,
        id: String,
        status: Option<String>,
        recipient_email: Option<String>,
    ) -> PyResult<GiftCard> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let status = match status.as_deref() {
            Some(s) => Some(
                s.parse::<stateset_core::GiftCardStatus>()
                    .map_err(|_| PyValueError::new_err("Invalid gift card status"))?,
            ),
            None => None,
        };
        let card = commerce
            .gift_cards()
            .update(
                uuid.into(),
                stateset_core::UpdateGiftCard { status, recipient_email, ..Default::default() },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update gift card: {}", e)))?;
        Ok(card.into())
    }

    /// List gift cards, optionally filtered by status and/or code.
    #[pyo3(signature = (status=None, code=None, limit=None, offset=None))]
    fn list(
        &self,
        status: Option<String>,
        code: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<GiftCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let status = match status.as_deref() {
            Some(s) => Some(
                s.parse::<stateset_core::GiftCardStatus>()
                    .map_err(|_| PyValueError::new_err("Invalid gift card status"))?,
            ),
            None => None,
        };
        let cards = commerce
            .gift_cards()
            .list(stateset_core::GiftCardFilter { status, code, limit, offset })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list gift cards: {}", e)))?;
        Ok(cards.into_iter().map(Into::into).collect())
    }

    /// Charge (debit) an amount from a gift card. `amount` is a decimal string.
    #[pyo3(signature = (id, amount, reference_id=None))]
    fn charge(
        &self,
        id: String,
        amount: String,
        reference_id: Option<String>,
    ) -> PyResult<GiftCardTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let amount = amount
            .parse::<Decimal>()
            .map_err(|_| PyValueError::new_err("Invalid amount decimal"))?;
        let txn = commerce
            .gift_cards()
            .charge(uuid.into(), amount, reference_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to charge gift card: {}", e)))?;
        Ok(txn.into())
    }

    /// Refund (credit) an amount to a gift card. `amount` is a decimal string.
    #[pyo3(signature = (id, amount, reference_id=None))]
    fn refund(
        &self,
        id: String,
        amount: String,
        reference_id: Option<String>,
    ) -> PyResult<GiftCardTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let amount = amount
            .parse::<Decimal>()
            .map_err(|_| PyValueError::new_err("Invalid amount decimal"))?;
        let txn = commerce
            .gift_cards()
            .refund(uuid.into(), amount, reference_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to refund gift card: {}", e)))?;
        Ok(txn.into())
    }

    /// Disable a gift card so it can no longer be used.
    fn disable(&self, id: String) -> PyResult<GiftCard> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let card = commerce
            .gift_cards()
            .disable(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to disable gift card: {}", e)))?;
        Ok(card.into())
    }

    /// Get the transaction history for a gift card.
    fn get_transactions(&self, gift_card_id: String) -> PyResult<Vec<GiftCardTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            gift_card_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let txns = commerce
            .gift_cards()
            .get_transactions(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get transactions: {}", e)))?;
        Ok(txns.into_iter().map(Into::into).collect())
    }
}
