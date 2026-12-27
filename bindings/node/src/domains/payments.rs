//! Payments API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]

use super::*;
#[path = "card_routing.rs"]
mod card_routing;
use card_routing::{RouteCardInput, RouteCardOutput};

// ============================================================================
// Payments API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreatePaymentInput {
    pub order_id: Option<String>,
    pub invoice_id: Option<String>,
    pub customer_id: Option<String>,
    pub idempotency_key: Option<String>,
    pub external_id: Option<String>,
    /// Float amount. Optional: send `amount_exact` instead for exact money.
    pub amount: Option<f64>,
    /// Exact base-10 amount. Takes precedence over `amount` when present.
    pub amount_exact: Option<String>,
    pub currency: Option<String>,
    /// Defaults to `credit_card`.
    #[napi(ts_type = "PaymentMethodType")]
    pub payment_method: Option<String>,
}

/// Exact-money payment input for agent and financial integrations.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreatePaymentExactInput {
    pub order_id: Option<String>,
    pub invoice_id: Option<String>,
    pub customer_id: Option<String>,
    pub idempotency_key: Option<String>,
    pub external_id: Option<String>,
    pub amount: String,
    pub currency: Option<String>,
    /// Defaults to `credit_card`.
    #[napi(ts_type = "PaymentMethodType")]
    pub payment_method: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UpdatePaymentInput {
    #[napi(ts_type = "PaymentTransactionStatus")]
    pub status: Option<String>,
    pub external_id: Option<String>,
    pub failure_reason: Option<String>,
    pub failure_code: Option<String>,
    pub metadata: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct PaymentOutput {
    pub id: String,
    pub payment_number: String,
    pub order_id: Option<String>,
    pub invoice_id: Option<String>,
    pub customer_id: Option<String>,
    pub idempotency_key: Option<String>,
    pub external_id: Option<String>,
    /// @deprecated Use the `amountExact` twin; float money will be removed in 2.0.
    pub amount: f64,
    /// Exact base-10 amount. Prefer this field for all calculations.
    pub amount_exact: String,
    /// @deprecated Use the `amountRefundedExact` twin; float money will be removed in 2.0.
    pub amount_refunded: f64,
    /// Exact base-10 total of COMPLETED refunds. A refund only counts here
    /// once `completeRefund` settles it; pending refunds are not included.
    pub amount_refunded_exact: String,
    pub currency: String,
    #[napi(ts_type = "PaymentTransactionStatus")]
    pub status: String,
    pub version: i32,
    pub created_at: String,
    pub updated_at: String,
}

impl TryFrom<stateset_core::Payment> for PaymentOutput {
    type Error = Error;

    fn try_from(p: stateset_core::Payment) -> Result<Self> {
        let (amount, amount_exact) = money_pair(p.amount, "payment amount")?;
        let (amount_refunded, amount_refunded_exact) =
            money_pair(p.amount_refunded, "payment amount refunded")?;
        Ok(Self {
            id: p.id.to_string(),
            payment_number: p.payment_number,
            order_id: p.order_id.map(|id| id.to_string()),
            invoice_id: p.invoice_id.map(|id| id.to_string()),
            customer_id: p.customer_id.map(|id| id.to_string()),
            idempotency_key: p.idempotency_key,
            external_id: p.external_id,
            amount,
            amount_exact,
            amount_refunded,
            amount_refunded_exact,
            currency: p.currency.to_string(),
            status: format!("{}", p.status),
            version: p.version,
            created_at: p.created_at.to_rfc3339(),
            updated_at: p.updated_at.to_rfc3339(),
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateRefundInput {
    pub payment_id: String,
    /// Float amount. Optional: send `amount_exact` instead for exact money.
    pub amount: Option<f64>,
    /// Exact base-10 amount. Takes precedence over `amount` when present.
    pub amount_exact: Option<String>,
    pub reason: Option<String>,
    pub idempotency_key: Option<String>,
}

/// Exact-money refund input for agent and financial integrations.
#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreateRefundExactInput {
    pub payment_id: String,
    /// Exact base-10 amount. Omit for a full refund or to replay a completed
    /// refund by `idempotency_key`.
    pub amount: Option<String>,
    pub reason: Option<String>,
    pub idempotency_key: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct RefundOutput {
    pub id: String,
    pub refund_number: String,
    pub payment_id: String,
    /// @deprecated Use the `amountExact` twin; float money will be removed in 2.0.
    pub amount: f64,
    /// Exact base-10 amount. Prefer this field for all calculations.
    pub amount_exact: String,
    pub currency: String,
    #[napi(ts_type = "RefundStatus")]
    pub status: String,
    pub reason: Option<String>,
    pub external_id: Option<String>,
    /// Why the refund failed (set by `failRefund`).
    pub failure_reason: Option<String>,
    /// RFC 3339; set when `completeRefund` settles the refund.
    pub refunded_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub idempotency_key: Option<String>,
}

impl TryFrom<stateset_core::Refund> for RefundOutput {
    type Error = Error;

    fn try_from(r: stateset_core::Refund) -> Result<Self> {
        let (amount, amount_exact) = money_pair(r.amount, "refund amount")?;
        Ok(Self {
            id: r.id.to_string(),
            refund_number: r.refund_number,
            payment_id: r.payment_id.to_string(),
            amount,
            amount_exact,
            currency: r.currency.to_string(),
            status: format!("{}", r.status),
            reason: r.reason,
            external_id: r.external_id,
            failure_reason: r.failure_reason,
            refunded_at: r.refunded_at.map(|t| t.to_rfc3339()),
            created_at: r.created_at.to_rfc3339(),
            updated_at: r.updated_at.to_rfc3339(),
            idempotency_key: r.idempotency_key,
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CreatePaymentMethodInput {
    pub customer_id: String,
    #[napi(ts_type = "PaymentMethodType")]
    pub method_type: Option<String>,
    pub is_default: Option<bool>,
    pub card_brand: Option<String>,
    pub card_last4: Option<String>,
    pub card_exp_month: Option<i32>,
    pub card_exp_year: Option<i32>,
    pub cardholder_name: Option<String>,
    pub bank_name: Option<String>,
    pub account_last4: Option<String>,
    pub wallet_address: Option<String>,
    pub blockchain_network: Option<String>,
    pub stablecoin_type: Option<String>,
    pub external_id: Option<String>,
    pub billing_address: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct PaymentMethodOutput {
    pub id: String,
    pub customer_id: String,
    #[napi(ts_type = "PaymentMethodType")]
    pub method_type: String,
    pub is_default: bool,
    pub card_brand: Option<String>,
    pub card_last4: Option<String>,
    pub card_exp_month: Option<i32>,
    pub card_exp_year: Option<i32>,
    pub cardholder_name: Option<String>,
    pub bank_name: Option<String>,
    pub account_last4: Option<String>,
    pub wallet_address: Option<String>,
    pub blockchain_network: Option<String>,
    pub stablecoin_type: Option<String>,
    pub external_id: Option<String>,
    pub billing_address: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::PaymentMethod> for PaymentMethodOutput {
    fn from(m: stateset_core::PaymentMethod) -> Self {
        Self {
            id: m.id.to_string(),
            customer_id: m.customer_id.to_string(),
            method_type: m.method_type.to_string(),
            is_default: m.is_default,
            card_brand: m.card_brand.map(|v| v.to_string()),
            card_last4: m.card_last4,
            card_exp_month: m.card_exp_month,
            card_exp_year: m.card_exp_year,
            cardholder_name: m.cardholder_name,
            bank_name: m.bank_name,
            account_last4: m.account_last4,
            wallet_address: m.wallet_address,
            blockchain_network: m.blockchain_network.map(|v| v.to_string()),
            stablecoin_type: m.stablecoin_type.map(|v| v.to_string()),
            external_id: m.external_id,
            billing_address: m.billing_address,
            created_at: m.created_at.to_rfc3339(),
            updated_at: m.updated_at.to_rfc3339(),
        }
    }
}

#[napi]
pub struct Payments {
    pub(crate) commerce: Handle,
}

#[napi]
impl Payments {
    /// Route a card operation through operator-owned accounts. Network calls run outside the async runtime.
    #[napi]
    pub async fn route_card(&self, input: RouteCardInput) -> Result<RouteCardOutput> {
        let engine = self.commerce.get()?;
        tokio::task::spawn_blocking(move || card_routing::run(&engine, input))
            .await
            .map_err(|error| wrap(ErrCode::Internal, "Card routing worker failed", error))?
    }

    /// Atomic request-key deduplication and guarded completion for payment write-back.
    #[napi]
    pub fn supports_payment_idempotency(&self) -> bool {
        true
    }

    /// Immutable-key refund replay and atomic, idempotent refund completion.
    #[napi]
    pub fn supports_refund_idempotency(&self) -> bool {
        true
    }

    #[napi]
    pub async fn create(&self, input: CreatePaymentInput) -> Result<PaymentOutput> {
        let commerce = self.commerce.get()?;

        let customer_id = input
            .customer_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;

        let order_id = input
            .order_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;

        let invoice_id = input
            .invoice_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| coded(ErrCode::Validation, "Invalid invoice UUID"))?;

        let payment_method = input
            .payment_method
            .map(|method| {
                method.parse::<stateset_core::PaymentMethodType>().map_err(|_| {
                    coded(ErrCode::Validation, format!("Invalid payment method '{method}'"))
                })
            })
            .transpose()?
            .unwrap_or_default();

        let payment = commerce
            .payments()
            .create(stateset_core::CreatePayment {
                order_id,
                invoice_id,
                customer_id,
                idempotency_key: input.idempotency_key,
                external_id: input.external_id,
                amount: money_input(input.amount_exact.as_deref(), input.amount, "payment amount")?,
                currency: parse_optional_currency(input.currency)?,
                payment_method,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create payment", e))?;

        convert_output(payment)
    }

    /// Create a payment without any floating-point conversion.
    #[napi]
    pub async fn create_exact(&self, input: CreatePaymentExactInput) -> Result<PaymentOutput> {
        let commerce = self.commerce.get()?;
        let customer_id = input
            .customer_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let order_id = input
            .order_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let invoice_id = input
            .invoice_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| coded(ErrCode::Validation, "Invalid invoice UUID"))?;
        let currency = input
            .currency
            .unwrap_or_else(|| "USD".to_string())
            .parse::<CurrencyCode>()
            .map_err(|error| wrap(ErrCode::Validation, "Invalid currency", error))?;
        // `MoneyWireError` is a stateset-primitives error, not a `CommerceError`,
        // so `classify_cause` cannot recognise it and the fallback code is what
        // the caller sees. A malformed `amount` is bad input, not a bug in the
        // binding: `Internal` reported it as INTERNAL/500.
        let money = stateset_core::Money::from_decimal_str(&input.amount, currency)
            .map_err(|error| from_cause(ErrCode::Validation, error))?;
        let payment_method = input
            .payment_method
            .map(|method| {
                method.parse::<stateset_core::PaymentMethodType>().map_err(|_| {
                    coded(ErrCode::Validation, format!("Invalid payment method '{method}'"))
                })
            })
            .transpose()?
            .unwrap_or_default();
        let payment = commerce
            .payments()
            .create(stateset_core::CreatePayment {
                order_id,
                invoice_id,
                customer_id,
                idempotency_key: input.idempotency_key,
                external_id: input.external_id,
                amount: money.amount(),
                currency: Some(money.currency()),
                payment_method,
                ..Default::default()
            })
            .map_err(|error| wrap(ErrCode::Internal, "Failed to create payment", error))?;
        convert_output(payment)
    }

    #[napi]
    pub async fn get(&self, id: String) -> Result<Option<PaymentOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let payment = commerce
            .payments()
            .get(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get payment", e))?;

        convert_optional_output(payment)
    }

    /// List payments, optionally filtered/paginated.
    ///
    /// Calling with no argument keeps the previous behaviour (every payment).
    #[napi]
    pub async fn list(&self, filter: Option<PaymentFilterInput>) -> Result<Vec<PaymentOutput>> {
        let commerce = self.commerce.get()?;
        let filter = payment_filter_from_input(filter)?;
        let payments = commerce
            .payments()
            .list(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list payments", e))?;

        convert_outputs(payments)
    }

    #[napi]
    pub async fn mark_completed(&self, id: String) -> Result<PaymentOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let payment = commerce
            .payments()
            .mark_completed(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete payment", e))?;

        convert_output(payment)
    }

    #[napi]
    pub async fn mark_failed(
        &self,
        id: String,
        reason: String,
        code: Option<String>,
    ) -> Result<PaymentOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let payment = commerce
            .payments()
            .mark_failed(uuid.into(), &reason, code.as_deref())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to fail payment", e))?;

        convert_output(payment)
    }

    #[napi]
    pub async fn cancel(&self, id: String) -> Result<PaymentOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;

        let payment = commerce
            .payments()
            .cancel(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel payment", e))?;

        convert_output(payment)
    }

    #[napi]
    pub async fn create_refund(&self, input: CreateRefundInput) -> Result<RefundOutput> {
        let commerce = self.commerce.get()?;
        let payment_id = input
            .payment_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid payment UUID"))?;

        let amount = if input.amount_exact.is_none() && input.amount.is_none() {
            None
        } else {
            Some(money_input(input.amount_exact.as_deref(), input.amount, "refund amount")?)
        };

        let refund = commerce
            .payments()
            .create_refund(stateset_core::CreateRefund {
                payment_id,
                amount,
                reason: input.reason,
                idempotency_key: input.idempotency_key,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create refund", e))?;

        convert_output(refund)
    }

    /// Create a refund without any floating-point conversion.
    #[napi]
    pub async fn create_refund_exact(&self, input: CreateRefundExactInput) -> Result<RefundOutput> {
        let commerce = self.commerce.get()?;
        let payment_id = input
            .payment_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid payment UUID"))?;
        let payment = commerce
            .payments()
            .get(payment_id)
            .map_err(|error| wrap(ErrCode::Internal, "Failed to get payment", error))?
            .ok_or_else(|| coded(ErrCode::NotFound, "Payment not found"))?;
        // As above: a malformed refund `amount` is VALIDATION, not INTERNAL.
        let amount = input
            .amount
            .as_deref()
            .map(|raw| {
                stateset_core::Money::from_decimal_str(raw, payment.currency)
                    .map(|m| m.amount())
                    .map_err(|error| from_cause(ErrCode::Validation, error))
            })
            .transpose()?;
        let refund = commerce
            .payments()
            .create_refund(stateset_core::CreateRefund {
                payment_id,
                amount,
                reason: input.reason,
                idempotency_key: input.idempotency_key,
                ..Default::default()
            })
            .map_err(|error| wrap(ErrCode::Internal, "Failed to create refund", error))?;
        convert_output(refund)
    }

    /// Get a refund by id. `null` when it does not exist.
    #[napi]
    pub async fn get_refund(&self, id: String) -> Result<Option<RefundOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid refund UUID"))?;
        let refund = commerce
            .payments()
            .get_refund(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get refund", e))?;
        convert_optional_output(refund)
    }

    /// Every refund recorded against a payment, in any status.
    #[napi]
    pub async fn get_refunds(&self, payment_id: String) -> Result<Vec<RefundOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            payment_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid payment UUID"))?;
        let refunds = commerce
            .payments()
            .get_refunds(uuid.into())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list refunds", e))?;
        convert_outputs(refunds)
    }

    /// Settle a pending refund: marks it `completed` and folds its amount
    /// into the payment's `amountRefunded` (moving the payment to
    /// `partially_refunded` or `refunded`).
    #[napi]
    pub async fn complete_refund(&self, id: String) -> Result<RefundOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid refund UUID"))?;
        let refund = commerce
            .payments()
            .complete_refund(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to complete refund", e))?;
        convert_output(refund)
    }

    /// Mark a pending refund as failed, releasing its reserved amount.
    #[napi]
    pub async fn fail_refund(&self, id: String, reason: String) -> Result<RefundOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid refund UUID"))?;
        let refund = commerce
            .payments()
            .fail_refund(uuid, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to fail refund", e))?;
        convert_output(refund)
    }

    #[napi]
    pub async fn count(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .payments()
            .count(Default::default())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count payments", e))?;

        Ok(count as u32)
    }

    /// Look up a payment by its external processor ID (e.g. Stripe PaymentIntent ID `pi_*`).
    #[napi]
    pub async fn get_by_external_id(&self, external_id: String) -> Result<Option<PaymentOutput>> {
        let commerce = self.commerce.get()?;
        let payment = commerce
            .payments()
            .get_by_external_id(&external_id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get payment by external ID", e))?;
        convert_optional_output(payment)
    }

    /// Update payment metadata or transition status (e.g. `disputed`, `completed`, `refunded`).
    #[napi]
    pub async fn update(&self, id: String, input: UpdatePaymentInput) -> Result<PaymentOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid payment UUID"))?;
        let status = parse_optional_enum(input.status, "payment status")?;
        let payment = commerce
            .payments()
            .update(
                uuid.into(),
                stateset_core::UpdatePayment {
                    status,
                    external_id: input.external_id,
                    failure_reason: input.failure_reason,
                    failure_code: input.failure_code,
                    metadata: input.metadata,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update payment", e))?;
        convert_output(payment)
    }

    #[napi]
    pub async fn get_by_number(&self, payment_number: String) -> Result<Option<PaymentOutput>> {
        let commerce = self.commerce.get()?;
        let payment = commerce
            .payments()
            .get_by_number(&payment_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get payment by number", e))?;
        convert_optional_output(payment)
    }

    #[napi]
    pub async fn for_order(&self, order_id: String) -> Result<Vec<PaymentOutput>> {
        let commerce = self.commerce.get()?;
        let id = order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let payments = commerce
            .payments()
            .for_order(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list payments for order", e))?;
        convert_outputs(payments)
    }

    #[napi]
    pub async fn for_invoice(&self, invoice_id: String) -> Result<Vec<PaymentOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            invoice_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid invoice UUID"))?;
        let payments = commerce
            .payments()
            .for_invoice(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list payments for invoice", e))?;
        convert_outputs(payments)
    }

    #[napi]
    pub async fn open_captures_for_order(&self, order_id: String) -> Result<Vec<PaymentOutput>> {
        let commerce = self.commerce.get()?;
        let id = order_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid order UUID"))?;
        let payments = commerce
            .payments()
            .open_captures_for_order(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list open captures for order", e))?;
        convert_outputs(payments)
    }

    #[napi]
    pub async fn mark_processing(&self, id: String) -> Result<PaymentOutput> {
        let commerce = self.commerce.get()?;
        let id = id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid payment UUID"))?;
        let payment = commerce
            .payments()
            .mark_processing(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark payment processing", e))?;
        convert_output(payment)
    }

    #[napi]
    pub async fn create_payment_method(
        &self,
        input: CreatePaymentMethodInput,
    ) -> Result<PaymentMethodOutput> {
        let commerce = self.commerce.get()?;
        let customer_id = input
            .customer_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let method_type =
            parse_optional_enum(input.method_type, "payment method type")?.unwrap_or_default();
        let method = commerce
            .payments()
            .create_payment_method(stateset_core::CreatePaymentMethod {
                customer_id,
                method_type,
                is_default: input.is_default,
                card_brand: parse_optional_enum(input.card_brand, "card brand")?,
                card_last4: input.card_last4,
                card_exp_month: input.card_exp_month,
                card_exp_year: input.card_exp_year,
                cardholder_name: input.cardholder_name,
                bank_name: input.bank_name,
                account_last4: input.account_last4,
                wallet_address: input.wallet_address,
                blockchain_network: parse_optional_enum(
                    input.blockchain_network,
                    "blockchain network",
                )?,
                stablecoin_type: parse_optional_enum(input.stablecoin_type, "stablecoin type")?,
                external_id: input.external_id,
                billing_address: input.billing_address,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create payment method", e))?;
        Ok(method.into())
    }

    #[napi]
    pub async fn get_payment_methods(
        &self,
        customer_id: String,
    ) -> Result<Vec<PaymentMethodOutput>> {
        let commerce = self.commerce.get()?;
        let id =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let methods = commerce
            .payments()
            .get_payment_methods(id)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list payment methods", e))?;
        Ok(methods.into_iter().map(Into::into).collect())
    }

    #[napi]
    pub async fn delete_payment_method(&self, id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid payment method UUID"))?;
        commerce
            .payments()
            .delete_payment_method(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete payment method", e))
    }

    #[napi]
    pub async fn set_default_payment_method(
        &self,
        customer_id: String,
        method_id: String,
    ) -> Result<()> {
        let commerce = self.commerce.get()?;
        let cust_id =
            customer_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid customer UUID"))?;
        let meth_uuid: uuid::Uuid = method_id
            .parse()
            .map_err(|_| coded(ErrCode::Validation, "Invalid payment method UUID"))?;
        commerce
            .payments()
            .set_default_payment_method(cust_id, meth_uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to set default payment method", e))
    }
}
