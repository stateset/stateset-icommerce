#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Payment Types
// ============================================================================

/// Payment data returned from operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Payment {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) payment_number: String,
    #[pyo3(get)]
    pub(crate) order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) invoice_id: Option<String>,
    #[pyo3(get)]
    pub(crate) customer_id: Option<String>,
    #[pyo3(get)]
    pub(crate) idempotency_key: Option<String>,
    #[pyo3(get)]
    pub(crate) external_id: Option<String>,
    #[pyo3(get)]
    pub(crate) amount: f64,
    /// Exact base-10 amount. Prefer this field for calculations.
    #[pyo3(get)]
    pub(crate) amount_exact: String,
    /// Total of COMPLETED refunds (pending refunds are not included).
    #[pyo3(get)]
    pub(crate) amount_refunded: f64,
    #[pyo3(get)]
    pub(crate) amount_refunded_exact: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) payment_method: String,
    #[pyo3(get)]
    pub(crate) version: i32,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl Payment {
    fn __repr__(&self) -> String {
        format!(
            "Payment(number='{}', amount={} {}, status='{}')",
            self.payment_number, self.amount, self.currency, self.status
        )
    }
}

impl TryFrom<stateset_core::Payment> for Payment {
    type Error = PyErr;

    fn try_from(p: stateset_core::Payment) -> PyResult<Self> {
        let amount_exact = p.amount.to_string();
        Ok(Self {
            id: p.id.to_string(),
            payment_number: p.payment_number,
            order_id: p.order_id.map(|id| id.to_string()),
            invoice_id: p.invoice_id.map(|id| id.to_string()),
            customer_id: p.customer_id.map(|id| id.to_string()),
            idempotency_key: p.idempotency_key,
            external_id: p.external_id,
            amount: to_f64_result(p.amount, "payment amount")?,
            amount_exact,
            amount_refunded: to_f64_result(p.amount_refunded, "payment amount refunded")?,
            amount_refunded_exact: p.amount_refunded.to_string(),
            currency: p.currency.to_string(),
            status: format!("{}", p.status),
            payment_method: format!("{}", p.payment_method),
            version: p.version,
            created_at: p.created_at.to_rfc3339(),
            updated_at: p.updated_at.to_rfc3339(),
        })
    }
}

/// Refund data returned from operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Refund {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) payment_id: String,
    #[pyo3(get)]
    pub(crate) idempotency_key: Option<String>,
    #[pyo3(get)]
    pub(crate) amount: f64,
    /// Exact base-10 amount. Prefer this field for calculations.
    #[pyo3(get)]
    pub(crate) amount_exact: String,
    #[pyo3(get)]
    pub(crate) refund_number: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) reason: Option<String>,
    #[pyo3(get)]
    pub(crate) failure_reason: Option<String>,
    /// RFC 3339; set when `complete_refund` settles the refund.
    #[pyo3(get)]
    pub(crate) refunded_at: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl Refund {
    fn __repr__(&self) -> String {
        format!("Refund(id='{}', amount={}, status='{}')", self.id, self.amount, self.status)
    }
}

impl TryFrom<stateset_core::Refund> for Refund {
    type Error = PyErr;

    fn try_from(r: stateset_core::Refund) -> PyResult<Self> {
        let amount_exact = r.amount.to_string();
        Ok(Self {
            id: r.id.to_string(),
            payment_id: r.payment_id.to_string(),
            idempotency_key: r.idempotency_key,
            amount: to_f64_result(r.amount, "refund amount")?,
            amount_exact,
            refund_number: r.refund_number,
            currency: r.currency.to_string(),
            status: format!("{}", r.status),
            reason: r.reason,
            failure_reason: r.failure_reason,
            refunded_at: r.refunded_at.map(|t| t.to_rfc3339()),
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
        })
    }
}

/// A saved customer payment method.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PaymentMethod {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) method_type: String,
    #[pyo3(get)]
    pub(crate) is_default: bool,
    #[pyo3(get)]
    pub(crate) card_brand: Option<String>,
    #[pyo3(get)]
    pub(crate) card_last4: Option<String>,
    #[pyo3(get)]
    pub(crate) card_exp_month: Option<i32>,
    #[pyo3(get)]
    pub(crate) card_exp_year: Option<i32>,
    #[pyo3(get)]
    pub(crate) cardholder_name: Option<String>,
    #[pyo3(get)]
    pub(crate) bank_name: Option<String>,
    #[pyo3(get)]
    pub(crate) account_last4: Option<String>,
    #[pyo3(get)]
    pub(crate) wallet_address: Option<String>,
    #[pyo3(get)]
    pub(crate) blockchain_network: Option<String>,
    #[pyo3(get)]
    pub(crate) stablecoin_type: Option<String>,
    #[pyo3(get)]
    pub(crate) external_id: Option<String>,
    #[pyo3(get)]
    pub(crate) billing_address: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

#[pymethods]
impl PaymentMethod {
    fn __repr__(&self) -> String {
        format!(
            "PaymentMethod(id='{}', method_type='{}', is_default={})",
            self.id, self.method_type, self.is_default
        )
    }
}

impl From<stateset_core::PaymentMethod> for PaymentMethod {
    fn from(m: stateset_core::PaymentMethod) -> Self {
        Self {
            id: m.id.to_string(),
            customer_id: m.customer_id.to_string(),
            method_type: m.method_type.to_string(),
            is_default: m.is_default,
            card_brand: m.card_brand.map(|b| b.to_string()),
            card_last4: m.card_last4,
            card_exp_month: m.card_exp_month,
            card_exp_year: m.card_exp_year,
            cardholder_name: m.cardholder_name,
            bank_name: m.bank_name,
            account_last4: m.account_last4,
            wallet_address: m.wallet_address,
            blockchain_network: m.blockchain_network.map(|n| n.to_string()),
            stablecoin_type: m.stablecoin_type.map(|s| s.to_string()),
            external_id: m.external_id,
            billing_address: m.billing_address,
            created_at: m.created_at.to_rfc3339(),
            updated_at: m.updated_at.to_rfc3339(),
        }
    }
}

// ============================================================================
// Payments API
// ============================================================================

/// Payment processing operations.
#[pyclass]
pub struct Payments {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Payments {
    /// Create a new payment.
    ///
    /// Args:
    ///     amount: Payment amount
    ///     currency: Currency code (default "USD")
    ///     order_id: Associated order UUID (optional)
    ///     customer_id: Customer UUID (optional)
    ///     payment_method: Payment method type (optional)
    ///
    /// Returns:
    ///     Payment: The created payment
    #[pyo3(signature = (amount, currency=None, order_id=None, customer_id=None, payment_method=None, idempotency_key=None, external_id=None))]
    fn create(
        &self,
        amount: f64,
        currency: Option<String>,
        order_id: Option<String>,
        customer_id: Option<String>,
        payment_method: Option<String>,
        idempotency_key: Option<String>,
        external_id: Option<String>,
    ) -> PyResult<Payment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let order_uuid = order_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid order UUID"))?;

        let customer_uuid = customer_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;

        let method = payment_method
            .as_deref()
            .map(|m| match m.to_lowercase().as_str() {
                "credit_card" => Ok(stateset_core::PaymentMethodType::CreditCard),
                "debit_card" => Ok(stateset_core::PaymentMethodType::DebitCard),
                "bank_transfer" => Ok(stateset_core::PaymentMethodType::BankTransfer),
                "paypal" => Ok(stateset_core::PaymentMethodType::PayPal),
                "crypto" => Ok(stateset_core::PaymentMethodType::Crypto),
                other => Err(unknown_variant(
                    "payment_method",
                    other,
                    &["credit_card", "debit_card", "bank_transfer", "paypal", "crypto"],
                )),
            })
            .transpose()?
            .unwrap_or(stateset_core::PaymentMethodType::CreditCard);

        let payment = commerce
            .payments()
            .create(stateset_core::CreatePayment {
                order_id: order_uuid,
                customer_id: customer_uuid,
                idempotency_key,
                external_id,
                amount: decimal_from_f64(amount, "amount")?,
                currency: parse_optional_currency(currency.as_deref(), "currency")?,
                payment_method: method,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create payment: {}", e)))?;

        convert_output(payment)
    }

    /// Create a payment from an exact decimal string.
    #[pyo3(signature = (amount, currency=None, order_id=None, customer_id=None, payment_method=None, idempotency_key=None, external_id=None))]
    fn create_exact(
        &self,
        amount: String,
        currency: Option<String>,
        order_id: Option<String>,
        customer_id: Option<String>,
        payment_method: Option<String>,
        idempotency_key: Option<String>,
        external_id: Option<String>,
    ) -> PyResult<Payment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let order_uuid = order_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let customer_uuid = customer_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let currency = currency
            .unwrap_or_else(|| "USD".to_string())
            .parse::<CurrencyCode>()
            .map_err(|error| PyValueError::new_err(format!("Invalid currency: {error}")))?;
        let money = stateset_core::Money::from_decimal_str(&amount, currency)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        let method = payment_method
            .as_deref()
            .map(|value| {
                value.parse::<stateset_core::PaymentMethodType>().map_err(|_| {
                    unknown_variant("payment_method", value, PAYMENT_METHOD_TYPE_VALUES)
                })
            })
            .transpose()?
            .unwrap_or_default();
        let payment = commerce
            .payments()
            .create(stateset_core::CreatePayment {
                order_id: order_uuid,
                customer_id: customer_uuid,
                idempotency_key,
                external_id,
                amount: money.amount(),
                currency: Some(money.currency()),
                payment_method: method,
                ..Default::default()
            })
            .map_err(|error| {
                PyRuntimeError::new_err(format!("Failed to create payment: {error}"))
            })?;
        convert_output(payment)
    }

    /// Get a payment by ID.
    fn get(&self, id: String) -> PyResult<Option<Payment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let payment = commerce
            .payments()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get payment: {}", e)))?;

        convert_optional_output(payment)
    }

    /// List all payments.
    fn list(&self) -> PyResult<Vec<Payment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let payments = commerce
            .payments()
            .list(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list payments: {}", e)))?;

        convert_outputs(payments)
    }

    /// Mark payment as completed.
    fn complete(&self, id: String) -> PyResult<Payment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let payment = commerce
            .payments()
            .mark_completed(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to complete payment: {}", e)))?;

        convert_output(payment)
    }

    /// Mark payment as failed.
    #[pyo3(signature = (id, reason, code=None))]
    fn mark_failed(&self, id: String, reason: String, code: Option<String>) -> PyResult<Payment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let payment = commerce
            .payments()
            .mark_failed(uuid.into(), &reason, code.as_deref())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to fail payment: {}", e)))?;

        convert_output(payment)
    }

    /// Create a refund for a payment.
    #[pyo3(signature = (payment_id, amount, reason=None, idempotency_key=None))]
    fn create_refund(
        &self,
        payment_id: String,
        amount: f64,
        reason: Option<String>,
        idempotency_key: Option<String>,
    ) -> PyResult<Refund> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            payment_id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;

        let refund = commerce
            .payments()
            .create_refund(stateset_core::CreateRefund {
                payment_id: uuid.into(),
                amount: Some(decimal_from_f64(amount, "amount")?),
                reason,
                idempotency_key,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create refund: {}", e)))?;

        convert_output(refund)
    }

    /// Create a refund from an exact decimal string.
    #[pyo3(signature = (payment_id, amount, reason=None, idempotency_key=None))]
    fn create_refund_exact(
        &self,
        payment_id: String,
        amount: String,
        reason: Option<String>,
        idempotency_key: Option<String>,
    ) -> PyResult<Refund> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let payment_id =
            payment_id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;
        let payment = commerce
            .payments()
            .get(payment_id)
            .map_err(|error| PyRuntimeError::new_err(format!("Failed to get payment: {error}")))?
            .ok_or_else(|| PyValueError::new_err("Payment not found"))?;
        let money = stateset_core::Money::from_decimal_str(&amount, payment.currency)
            .map_err(|error| PyValueError::new_err(error.to_string()))?;
        let refund = commerce
            .payments()
            .create_refund(stateset_core::CreateRefund {
                payment_id,
                amount: Some(money.amount()),
                reason,
                idempotency_key,
                ..Default::default()
            })
            .map_err(|error| {
                PyRuntimeError::new_err(format!("Failed to create refund: {error}"))
            })?;
        convert_output(refund)
    }

    /// Get a refund by id. `None` when it does not exist.
    fn get_refund(&self, id: String) -> PyResult<Option<Refund>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid refund UUID"))?;
        let refund = commerce
            .payments()
            .get_refund(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get refund: {}", e)))?;
        convert_optional_output(refund)
    }

    /// Every refund recorded against a payment, in any status.
    fn get_refunds(&self, payment_id: String) -> PyResult<Vec<Refund>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            payment_id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;
        let refunds = commerce
            .payments()
            .get_refunds(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list refunds: {}", e)))?;
        refunds.into_iter().map(Refund::try_from).collect()
    }

    /// Settle a pending refund: `completed`, and its amount folds into the
    /// payment's `amount_refunded`.
    fn complete_refund(&self, id: String) -> PyResult<Refund> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid refund UUID"))?;
        let refund = commerce
            .payments()
            .complete_refund(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to complete refund: {}", e)))?;
        convert_output(refund)
    }

    /// Mark a pending refund as failed, releasing its reserved amount.
    fn fail_refund(&self, id: String, reason: String) -> PyResult<Refund> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid refund UUID"))?;
        let refund = commerce
            .payments()
            .fail_refund(uuid, &reason)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to fail refund: {}", e)))?;
        convert_output(refund)
    }

    /// Count payments.
    fn count(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let count = commerce
            .payments()
            .count(Default::default())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to count payments: {}", e)))?;

        Ok(count as u32)
    }

    /// Cancel a pending or authorized payment.
    fn cancel(&self, id: String) -> PyResult<Payment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let payment = commerce
            .payments()
            .cancel(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to cancel payment: {}", e)))?;
        convert_output(payment)
    }

    /// Look up a payment by its external processor ID (e.g. Stripe PaymentIntent ID `pi_*`).
    fn get_by_external_id(&self, external_id: String) -> PyResult<Option<Payment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let payment = commerce.payments().get_by_external_id(&external_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get payment by external ID: {}", e))
        })?;
        convert_optional_output(payment)
    }

    /// Update payment metadata or transition status (e.g. `disputed`, `completed`, `refunded`).
    #[pyo3(signature = (id, status=None, external_id=None, failure_reason=None, failure_code=None, metadata=None))]
    fn update(
        &self,
        id: String,
        status: Option<String>,
        external_id: Option<String>,
        failure_reason: Option<String>,
        failure_code: Option<String>,
        metadata: Option<String>,
    ) -> PyResult<Payment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::PaymentTransactionStatus>().map_err(|_| {
                    unknown_variant(
                        "status",
                        s,
                        &[
                            "pending",
                            "processing",
                            "requires_action",
                            "completed",
                            "failed",
                            "cancelled",
                            "partially_refunded",
                            "refunded",
                            "disputed",
                        ],
                    )
                })
            })
            .transpose()?;
        let payment = commerce
            .payments()
            .update(
                uuid.into(),
                stateset_core::UpdatePayment {
                    status: parsed_status,
                    external_id,
                    failure_reason,
                    failure_code,
                    metadata,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update payment: {}", e)))?;
        convert_output(payment)
    }

    /// Execute a server-side routed card operation (`authorize`, `capture`,
    /// `refund`, `selected`, `reconcile`, or `expire`) using operator-owned
    /// processor credentials provided as JSON (same schema as Node `routeCard`).
    fn route_card(&self, input_json: String) -> PyResult<String> {
        #[derive(serde::Deserialize)]
        struct CardProcessorAccountInput {
            pub(crate) account: String,
            pub(crate) provider: String,
            pub(crate) secret: String,
            pub(crate) location: Option<String>,
            pub(crate) merchant_account: Option<String>,
            pub(crate) live_prefix: Option<String>,
            pub(crate) processing_channel_id: Option<String>,
            pub(crate) return_url: Option<String>,
            pub(crate) sandbox: Option<bool>,
            pub(crate) currencies: Vec<String>,
            pub(crate) methods: Vec<String>,
            pub(crate) available: bool,
            pub(crate) token: Option<String>,
            pub(crate) customer: Option<String>,
        }
        #[derive(serde::Deserialize)]
        struct RouteCardJsonInput {
            pub(crate) payment_id: String,
            pub(crate) action: String,
            #[serde(default)]
            pub(crate) accounts: Vec<CardProcessorAccountInput>,
            pub(crate) amount: Option<String>,
            pub(crate) request_key: Option<String>,
            pub(crate) reason: Option<String>,
            pub(crate) account: Option<String>,
            pub(crate) reference: Option<String>,
        }
        #[derive(serde::Serialize, Default)]
        struct RouteCardJsonOutput {
            pub(crate) state: String,
            pub(crate) account: Option<String>,
            pub(crate) provider: Option<String>,
            pub(crate) reference: Option<String>,
            pub(crate) action_url: Option<String>,
            pub(crate) code: Option<String>,
            pub(crate) message: Option<String>,
            pub(crate) refund_id: Option<String>,
            pub(crate) amount: Option<String>,
            pub(crate) currency: Option<String>,
        }
        fn decision_out(decision: ::stateset_embedded::ProviderDecision) -> RouteCardJsonOutput {
            match decision {
                ::stateset_embedded::ProviderDecision::Authorized { reference } => {
                    RouteCardJsonOutput {
                        state: "authorized".to_string(),
                        reference: Some(reference),
                        ..Default::default()
                    }
                }
                ::stateset_embedded::ProviderDecision::Captured { reference } => {
                    RouteCardJsonOutput {
                        state: "captured".to_string(),
                        reference: Some(reference),
                        ..Default::default()
                    }
                }
                ::stateset_embedded::ProviderDecision::Pending { reference } => {
                    RouteCardJsonOutput {
                        state: "pending".to_string(),
                        reference: Some(reference),
                        ..Default::default()
                    }
                }
                ::stateset_embedded::ProviderDecision::RequiresAction { reference, action_url } => {
                    RouteCardJsonOutput {
                        state: "requires_action".to_string(),
                        reference: Some(reference),
                        action_url,
                        ..Default::default()
                    }
                }
                ::stateset_embedded::ProviderDecision::Declined { code, message } => {
                    RouteCardJsonOutput {
                        state: "declined".to_string(),
                        code: Some(code),
                        message: Some(message),
                        ..Default::default()
                    }
                }
            }
        }

        let input: RouteCardJsonInput = serde_json::from_str(&input_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid route_card JSON: {}", e)))?;
        let id: stateset_core::PaymentId = input
            .payment_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid payment_id UUID"))?;

        let providers = input
            .accounts
            .iter()
            .map(|route| -> PyResult<Box<dyn ::stateset_embedded::PaymentProvider>> {
                let make_err = |e: stateset_core::CommerceError| {
                    PyValueError::new_err(format!("Invalid card processor config: {}", e))
                };
                match route.provider.as_str() {
                    "stripe" => {
                        let client = ::stateset_embedded::StripeProvider::new(&route.secret)
                            .map_err(make_err)?;
                        Ok(Box::new(match &route.customer {
                            Some(cid) => client.with_customer(cid.clone()).map_err(make_err)?,
                            None => client,
                        }))
                    }
                    "square" => Ok(Box::new(
                        ::stateset_embedded::SquareProvider::new(
                            &route.secret,
                            route.location.as_deref().unwrap_or(""),
                            route.sandbox.unwrap_or(true),
                        )
                        .map_err(make_err)?,
                    )),
                    "adyen" => {
                        let merchant = route
                            .merchant_account
                            .as_deref()
                            .or(route.location.as_deref())
                            .unwrap_or("");
                        let mut client = ::stateset_embedded::AdyenProvider::new(
                            &route.secret,
                            merchant,
                            route.sandbox.unwrap_or(true),
                        )
                        .map_err(make_err)?;
                        if let Some(prefix) = &route.live_prefix {
                            client = client.with_live_prefix(prefix).map_err(make_err)?;
                        }
                        if let Some(return_url) = &route.return_url {
                            client = client.with_return_url(return_url);
                        }
                        if let Some(shopper) = &route.customer {
                            client = client.with_shopper_reference(shopper);
                        }
                        Ok(Box::new(client))
                    }
                    "checkout_com" | "checkout-com" | "checkout.com" => {
                        let mut client = ::stateset_embedded::CheckoutComProvider::new(
                            &route.secret,
                            route.sandbox.unwrap_or(true),
                        )
                        .map_err(make_err)?;
                        if let Some(channel_id) = &route.processing_channel_id {
                            client =
                                client.with_processing_channel_id(channel_id).map_err(make_err)?;
                        }
                        Ok(Box::new(client))
                    }
                    _ => Err(PyValueError::new_err("Unsupported card processor")),
                }
            })
            .collect::<PyResult<Vec<_>>>()?;

        let currencies: Vec<Vec<&str>> = input
            .accounts
            .iter()
            .map(|r| r.currencies.iter().map(String::as_str).collect())
            .collect();
        let methods: Vec<Vec<stateset_core::PaymentMethodType>> = input
            .accounts
            .iter()
            .map(|r| {
                r.methods
                    .iter()
                    .map(|m| {
                        m.parse().map_err(|_| PyValueError::new_err("Invalid route payment method"))
                    })
                    .collect()
            })
            .collect::<PyResult<_>>()?;
        let routes: Vec<::stateset_embedded::ProcessorRoute<'_>> = input
            .accounts
            .iter()
            .enumerate()
            .map(|(i, item)| ::stateset_embedded::ProcessorRoute {
                account: &item.account,
                provider: providers[i].as_ref(),
                currencies: &currencies[i],
                methods: &methods[i],
                available: item.available,
                token: item.token.as_deref().unwrap_or(""),
            })
            .collect();

        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let payments = commerce.payments();
        let failure = |e: stateset_core::CommerceError| {
            PyRuntimeError::new_err(format!("Card routing failed: {}", e))
        };
        let out = match input.action.as_str() {
            "expire" => RouteCardJsonOutput {
                state: if payments.expire_unstarted_authorization(id).map_err(failure)? {
                    "expired".to_string()
                } else {
                    "retained".to_string()
                },
                ..Default::default()
            },
            "selected" => match payments.selected_processor(id).map_err(failure)? {
                Some((account, provider, reference)) => RouteCardJsonOutput {
                    state: "selected".to_string(),
                    account: Some(account),
                    provider: Some(provider),
                    reference: Some(reference),
                    ..Default::default()
                },
                None => {
                    RouteCardJsonOutput { state: "unselected".to_string(), ..Default::default() }
                }
            },
            "authorize" | "reconcile" => match (if input.action == "reconcile" {
                payments.reconcile_routed_authorization(
                    id,
                    &routes,
                    input.account.as_deref().unwrap_or(""),
                    input.reference.as_deref().unwrap_or(""),
                )
            } else {
                payments.authorize_interactive(id, &routes)
            })
            .map_err(failure)?
            {
                ::stateset_embedded::RoutedAuthorization::CollectToken { account } => {
                    RouteCardJsonOutput {
                        state: "collect_token".to_string(),
                        account: Some(account),
                        ..Default::default()
                    }
                }
                ::stateset_embedded::RoutedAuthorization::Decision { account, decision } => {
                    let mut val = decision_out(decision);
                    val.account = account;
                    val
                }
            },
            "capture" => decision_out(payments.capture_routed(id, &routes).map_err(failure)?),
            "refund" => {
                let amount = input
                    .amount
                    .as_deref()
                    .unwrap_or("")
                    .parse::<Decimal>()
                    .map_err(|_| PyValueError::new_err("Invalid refund amount decimal"))?;
                let refund = payments
                    .refund_routed(
                        id,
                        &routes,
                        amount,
                        input.request_key.as_deref().unwrap_or(""),
                        input.reason.as_deref().unwrap_or("Merchant refund"),
                    )
                    .map_err(failure)?;
                RouteCardJsonOutput {
                    state: refund.status.to_string(),
                    refund_id: Some(refund.id.to_string()),
                    amount: Some(refund.amount.normalize().to_string()),
                    currency: Some(refund.currency.to_string()),
                    ..Default::default()
                }
            }
            _ => return Err(PyValueError::new_err("Unknown card routing action")),
        };
        serialize_json(&out, "route_card output")
    }

    /// Get a payment by its payment number.
    fn get_by_number(&self, payment_number: String) -> PyResult<Option<Payment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let payment = commerce.payments().get_by_number(&payment_number).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get payment by number: {}", e))
        })?;
        convert_optional_output(payment)
    }

    /// List all payments associated with an order.
    fn for_order(&self, order_id: String) -> PyResult<Vec<Payment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let payments = commerce.payments().for_order(ord_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list payments for order: {}", e))
        })?;
        convert_outputs(payments)
    }

    /// List all payments associated with an invoice.
    fn for_invoice(&self, invoice_id: String) -> PyResult<Vec<Payment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            invoice_id.parse().map_err(|_| PyValueError::new_err("Invalid invoice UUID"))?;
        let payments = commerce.payments().for_invoice(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list payments for invoice: {}", e))
        })?;
        convert_outputs(payments)
    }

    /// List open/captured payments against an order.
    fn open_captures_for_order(&self, order_id: String) -> PyResult<Vec<Payment>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let ord_id = order_id.parse().map_err(|_| PyValueError::new_err("Invalid order UUID"))?;
        let payments = commerce.payments().open_captures_for_order(ord_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list open captures for order: {}", e))
        })?;
        convert_outputs(payments)
    }

    /// Mark a payment as processing.
    fn mark_processing(&self, id: String) -> PyResult<Payment> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let pay_id = id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;
        let payment = commerce.payments().mark_processing(pay_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark payment processing: {}", e))
        })?;
        convert_output(payment)
    }

    /// Save a customer payment method (card, bank account, or crypto wallet).
    #[pyo3(signature = (
        customer_id,
        method_type=None,
        is_default=None,
        card_brand=None,
        card_last4=None,
        card_exp_month=None,
        card_exp_year=None,
        cardholder_name=None,
        bank_name=None,
        account_last4=None,
        wallet_address=None,
        blockchain_network=None,
        stablecoin_type=None,
        external_id=None,
        billing_address=None
    ))]
    #[allow(clippy::too_many_arguments)]
    fn create_payment_method(
        &self,
        customer_id: String,
        method_type: Option<String>,
        is_default: Option<bool>,
        card_brand: Option<String>,
        card_last4: Option<String>,
        card_exp_month: Option<i32>,
        card_exp_year: Option<i32>,
        cardholder_name: Option<String>,
        bank_name: Option<String>,
        account_last4: Option<String>,
        wallet_address: Option<String>,
        blockchain_network: Option<String>,
        stablecoin_type: Option<String>,
        external_id: Option<String>,
        billing_address: Option<String>,
    ) -> PyResult<PaymentMethod> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let parsed_type = method_type
            .as_deref()
            .map(|v| {
                v.parse::<stateset_core::PaymentMethodType>()
                    .map_err(|_| unknown_variant("method_type", v, PAYMENT_METHOD_TYPE_VALUES))
            })
            .transpose()?
            .unwrap_or_default();
        let parsed_brand = card_brand
            .as_deref()
            .map(|v| {
                v.parse::<stateset_core::CardBrand>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid card_brand: {v}")))
            })
            .transpose()?;
        let parsed_network = blockchain_network
            .as_deref()
            .map(|v| {
                v.parse::<stateset_core::BlockchainNetwork>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid blockchain_network: {v}")))
            })
            .transpose()?;
        let parsed_stablecoin = stablecoin_type
            .as_deref()
            .map(|v| {
                v.parse::<stateset_core::StablecoinType>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid stablecoin_type: {v}")))
            })
            .transpose()?;
        let method = commerce
            .payments()
            .create_payment_method(stateset_core::CreatePaymentMethod {
                customer_id: cust_id,
                method_type: parsed_type,
                is_default,
                card_brand: parsed_brand,
                card_last4,
                card_exp_month,
                card_exp_year,
                cardholder_name,
                bank_name,
                account_last4,
                wallet_address,
                blockchain_network: parsed_network,
                stablecoin_type: parsed_stablecoin,
                external_id,
                billing_address,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create payment method: {}", e))
            })?;
        Ok(method.into())
    }

    /// List all saved payment methods for a customer.
    fn get_payment_methods(&self, customer_id: String) -> PyResult<Vec<PaymentMethod>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let methods = commerce.payments().get_payment_methods(cust_id).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to list payment methods: {}", e))
        })?;
        Ok(methods.into_iter().map(Into::into).collect())
    }

    /// Delete a saved payment method by ID.
    fn delete_payment_method(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid payment method UUID"))?;
        commerce
            .payments()
            .delete_payment_method(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete payment method: {}", e)))
    }

    /// Set a customer's default saved payment method.
    fn set_default_payment_method(&self, customer_id: String, method_id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cust_id =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let meth_uuid: uuid::Uuid =
            method_id.parse().map_err(|_| PyValueError::new_err("Invalid payment method UUID"))?;
        commerce.payments().set_default_payment_method(cust_id, meth_uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to set default payment method: {}", e))
        })
    }
}
