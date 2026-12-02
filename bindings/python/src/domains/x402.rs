#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// x402 Payment Protocol, Agent Cards & Credit Ledger Types & API
// ============================================================================

/// x402 payment intent record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402Intent {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) version: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) payer_address: String,
    #[pyo3(get)]
    pub(crate) payee_address: String,
    #[pyo3(get)]
    pub(crate) amount: u64,
    #[pyo3(get)]
    pub(crate) amount_decimal: f64,
    #[pyo3(get)]
    pub(crate) amount_decimal_exact: String,
    #[pyo3(get)]
    pub(crate) asset: String,
    #[pyo3(get)]
    pub(crate) network: String,
    #[pyo3(get)]
    pub(crate) chain_id: u64,
    #[pyo3(get)]
    pub(crate) valid_until: u64,
    #[pyo3(get)]
    pub(crate) nonce: u64,
    #[pyo3(get)]
    pub(crate) cart_id: Option<String>,
    #[pyo3(get)]
    pub(crate) order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) signing_hash: Option<String>,
    #[pyo3(get)]
    pub(crate) sequence_number: Option<u64>,
    #[pyo3(get)]
    pub(crate) sequenced_at: Option<String>,
    #[pyo3(get)]
    pub(crate) batch_id: Option<String>,
    #[pyo3(get)]
    pub(crate) batch_merkle_root: Option<String>,
    #[pyo3(get)]
    pub(crate) inclusion_proof: Option<Vec<String>>,
    #[pyo3(get)]
    pub(crate) tx_hash: Option<String>,
    #[pyo3(get)]
    pub(crate) block_number: Option<u64>,
    #[pyo3(get)]
    pub(crate) settled_at: Option<String>,
    #[pyo3(get)]
    pub(crate) metadata: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl TryFrom<stateset_core::X402PaymentIntent> for X402Intent {
    type Error = PyErr;

    fn try_from(i: stateset_core::X402PaymentIntent) -> PyResult<Self> {
        let amount_decimal_exact = i.amount_decimal.to_string();
        Ok(Self {
            id: i.id.to_string(),
            version: i.version,
            status: i.status.to_string(),
            payer_address: i.payer_address,
            payee_address: i.payee_address,
            amount: i.amount,
            amount_decimal: to_f64_result(i.amount_decimal, "x402 intent amount_decimal")?,
            amount_decimal_exact,
            asset: i.asset.to_string().to_lowercase(),
            network: i.network.to_string(),
            chain_id: i.chain_id,
            valid_until: i.valid_until,
            nonce: i.nonce,
            cart_id: i.cart_id.map(|id| id.to_string()),
            order_id: i.order_id.map(|id| id.to_string()),
            signing_hash: i.signing_hash,
            sequence_number: i.sequence_number,
            sequenced_at: i.sequenced_at.map(|d| d.to_rfc3339()),
            batch_id: i.batch_id.map(|id| id.to_string()),
            batch_merkle_root: i.batch_merkle_root,
            inclusion_proof: i.inclusion_proof,
            tx_hash: i.tx_hash,
            block_number: i.block_number,
            settled_at: i.settled_at.map(|d| d.to_rfc3339()),
            metadata: i.metadata,
            created_at: i.created_at.to_rfc3339(),
            updated_at: i.updated_at.to_rfc3339(),
        })
    }
}

/// x402 / A2A agent card record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402AgentCard {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) wallet_address: String,
    #[pyo3(get)]
    pub(crate) public_key: String,
    #[pyo3(get)]
    pub(crate) supported_networks: Vec<String>,
    #[pyo3(get)]
    pub(crate) supported_assets: Vec<String>,
    #[pyo3(get)]
    pub(crate) a2a_skills: Vec<String>,
    #[pyo3(get)]
    pub(crate) trust_level: String,
    #[pyo3(get)]
    pub(crate) verified_at: Option<String>,
    #[pyo3(get)]
    pub(crate) verification_method: Option<String>,
    #[pyo3(get)]
    pub(crate) endpoint_url: Option<String>,
    #[pyo3(get)]
    pub(crate) endpoint_protocol: Option<String>,
    #[pyo3(get)]
    pub(crate) merchant_id: Option<String>,
    #[pyo3(get)]
    pub(crate) merchant_name: Option<String>,
    #[pyo3(get)]
    pub(crate) business_category: Option<String>,
    #[pyo3(get)]
    pub(crate) max_transaction_amount: Option<u64>,
    #[pyo3(get)]
    pub(crate) daily_volume_limit: Option<u64>,
    #[pyo3(get)]
    pub(crate) requires_kyc: bool,
    #[pyo3(get)]
    pub(crate) active: bool,
    #[pyo3(get)]
    pub(crate) suspended_at: Option<String>,
    #[pyo3(get)]
    pub(crate) suspension_reason: Option<String>,
    #[pyo3(get)]
    pub(crate) metadata: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::AgentCard> for X402AgentCard {
    fn from(c: stateset_core::AgentCard) -> Self {
        Self {
            id: c.id.to_string(),
            name: c.name,
            description: c.description,
            wallet_address: c.wallet_address,
            public_key: c.public_key,
            supported_networks: c.supported_networks.into_iter().map(|n| n.to_string()).collect(),
            supported_assets: c
                .supported_assets
                .into_iter()
                .map(|a| a.to_string().to_lowercase())
                .collect(),
            a2a_skills: c.a2a_skills.into_iter().map(|s| s.to_string()).collect(),
            trust_level: c.trust_level.to_string(),
            verified_at: c.verified_at.map(|d| d.to_rfc3339()),
            verification_method: c.verification_method,
            endpoint_url: c.endpoint_url,
            endpoint_protocol: c.endpoint_protocol,
            merchant_id: c.merchant_id,
            merchant_name: c.merchant_name,
            business_category: c.business_category,
            max_transaction_amount: c.max_transaction_amount,
            daily_volume_limit: c.daily_volume_limit,
            requires_kyc: c.requires_kyc,
            active: c.active,
            suspended_at: c.suspended_at.map(|d| d.to_rfc3339()),
            suspension_reason: c.suspension_reason,
            metadata: c.metadata,
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

/// x402 prepaid credit account.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402CreditAccount {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) payer_address: String,
    #[pyo3(get)]
    pub(crate) asset: String,
    #[pyo3(get)]
    pub(crate) network: String,
    #[pyo3(get)]
    pub(crate) balance: u64,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::X402CreditAccount> for X402CreditAccount {
    fn from(a: stateset_core::X402CreditAccount) -> Self {
        Self {
            id: a.id.to_string(),
            payer_address: a.payer_address,
            asset: a.asset.to_string().to_lowercase(),
            network: a.network.to_string(),
            balance: a.balance,
            created_at: a.created_at.to_rfc3339(),
            updated_at: a.updated_at.to_rfc3339(),
        }
    }
}

/// x402 credit account ledger transaction.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402CreditTransaction {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) account_id: String,
    #[pyo3(get)]
    pub(crate) payer_address: String,
    #[pyo3(get)]
    pub(crate) asset: String,
    #[pyo3(get)]
    pub(crate) network: String,
    #[pyo3(get)]
    pub(crate) direction: String,
    #[pyo3(get)]
    pub(crate) amount: u64,
    #[pyo3(get)]
    pub(crate) balance_after: u64,
    #[pyo3(get)]
    pub(crate) reason: Option<String>,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) metadata: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::X402CreditTransaction> for X402CreditTransaction {
    fn from(t: stateset_core::X402CreditTransaction) -> Self {
        Self {
            id: t.id.to_string(),
            account_id: t.account_id.to_string(),
            payer_address: t.payer_address,
            asset: t.asset.to_string().to_lowercase(),
            network: t.network.to_string(),
            direction: t.direction.to_string(),
            amount: t.amount,
            balance_after: t.balance_after,
            reason: t.reason,
            reference_id: t.reference_id,
            metadata: t.metadata,
            created_at: t.created_at.to_rfc3339(),
        }
    }
}

fn parse_x402_asset_py(s: &str) -> PyResult<stateset_core::X402Asset> {
    s.parse::<stateset_core::X402Asset>()
        .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
}

fn parse_x402_network_py(s: &str) -> PyResult<stateset_core::X402Network> {
    s.parse::<stateset_core::X402Network>()
        .map_err(|e| PyValueError::new_err(format!("Invalid x402 network: {e}")))
}

fn parse_x402_status_py(s: &str) -> PyResult<stateset_core::X402IntentStatus> {
    s.parse::<stateset_core::X402IntentStatus>()
        .map_err(|e| PyValueError::new_err(format!("Invalid x402 status: {e}")))
}

fn parse_trust_level_py(s: &str) -> PyResult<stateset_core::TrustLevel> {
    s.parse::<stateset_core::TrustLevel>()
        .map_err(|e| PyValueError::new_err(format!("Invalid trust level: {e}")))
}

fn parse_a2a_skill_py(s: &str) -> PyResult<stateset_core::A2ASkill> {
    s.parse::<stateset_core::A2ASkill>()
        .map_err(|e| PyValueError::new_err(format!("Invalid A2A skill: {e}")))
}

fn parse_credit_direction_py(s: &str) -> PyResult<stateset_core::X402CreditDirection> {
    s.parse::<stateset_core::X402CreditDirection>()
        .map_err(|e| PyValueError::new_err(format!("Invalid credit direction: {e}")))
}

fn parse_quote_status_py(s: &str) -> PyResult<stateset_core::QuoteStatus> {
    s.parse::<stateset_core::QuoteStatus>()
        .map_err(|e| PyValueError::new_err(format!("Invalid quote status: {e}")))
}

fn parse_purchase_status_py(s: &str) -> PyResult<stateset_core::PurchaseStatus> {
    match s.trim().to_ascii_lowercase().as_str() {
        "initiated" => Ok(stateset_core::PurchaseStatus::Initiated),
        "payment_pending" => Ok(stateset_core::PurchaseStatus::PaymentPending),
        "paid" => Ok(stateset_core::PurchaseStatus::Paid),
        "fulfilling" => Ok(stateset_core::PurchaseStatus::Fulfilling),
        "shipped" => Ok(stateset_core::PurchaseStatus::Shipped),
        "delivered" => Ok(stateset_core::PurchaseStatus::Delivered),
        "completed" => Ok(stateset_core::PurchaseStatus::Completed),
        "cancelled" | "canceled" => Ok(stateset_core::PurchaseStatus::Cancelled),
        "disputed" => Ok(stateset_core::PurchaseStatus::Disputed),
        _ => Err(unknown_variant(
            "purchase status",
            s,
            &[
                "initiated",
                "payment_pending",
                "paid",
                "fulfilling",
                "shipped",
                "delivered",
                "completed",
                "cancelled",
                "disputed",
            ],
        )),
    }
}

fn parse_item_availability_py(s: &str) -> PyResult<stateset_core::ItemAvailability> {
    match s.trim().to_ascii_lowercase().as_str() {
        "in_stock" => Ok(stateset_core::ItemAvailability::InStock),
        "limited_stock" => Ok(stateset_core::ItemAvailability::LimitedStock),
        "backorder" => Ok(stateset_core::ItemAvailability::Backorder),
        "out_of_stock" => Ok(stateset_core::ItemAvailability::OutOfStock),
        "discontinued" => Ok(stateset_core::ItemAvailability::Discontinued),
        "pre_order" => Ok(stateset_core::ItemAvailability::PreOrder),
        _ => Err(unknown_variant(
            "item availability",
            s,
            &[
                "in_stock",
                "limited_stock",
                "backorder",
                "out_of_stock",
                "discontinued",
                "pre_order",
            ],
        )),
    }
}

fn item_availability_str_py(v: stateset_core::ItemAvailability) -> &'static str {
    match v {
        stateset_core::ItemAvailability::InStock => "in_stock",
        stateset_core::ItemAvailability::LimitedStock => "limited_stock",
        stateset_core::ItemAvailability::Backorder => "backorder",
        stateset_core::ItemAvailability::OutOfStock => "out_of_stock",
        stateset_core::ItemAvailability::Discontinued => "discontinued",
        stateset_core::ItemAvailability::PreOrder => "pre_order",
        _ => "unknown",
    }
}

fn parse_credit_payment_terms_py(s: &str) -> PyResult<stateset_core::A2ACreditPaymentTerms> {
    s.parse::<stateset_core::A2ACreditPaymentTerms>()
        .map_err(|e| PyValueError::new_err(format!("Invalid credit payment terms: {e}")))
}

fn parse_credit_terms_status_py(s: &str) -> PyResult<stateset_core::A2ACreditTermsStatus> {
    s.parse::<stateset_core::A2ACreditTermsStatus>()
        .map_err(|e| PyValueError::new_err(format!("Invalid credit terms status: {e}")))
}

fn parse_agent_message_status_py(s: &str) -> PyResult<stateset_core::A2AAgentMessageStatus> {
    s.parse::<stateset_core::A2AAgentMessageStatus>()
        .map_err(|e| PyValueError::new_err(format!("Invalid agent message status: {e}")))
}

/// Input line item for A2A quotes and purchases.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct X402QuotedItemInput {
    #[pyo3(get)]
    pub(crate) line_number: u32,
    #[pyo3(get)]
    pub(crate) sku: Option<String>,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) quantity: i32,
    #[pyo3(get)]
    pub(crate) unit_price: String,
    #[pyo3(get)]
    pub(crate) total: String,
    #[pyo3(get)]
    pub(crate) availability: Option<String>,
    #[pyo3(get)]
    pub(crate) lead_time_days: Option<i32>,
}

#[pymethods]
impl X402QuotedItemInput {
    #[new]
    #[pyo3(signature = (line_number, name, quantity, unit_price, total, sku=None, availability=None, lead_time_days=None))]
    fn new(
        line_number: u32,
        name: String,
        quantity: i32,
        unit_price: String,
        total: String,
        sku: Option<String>,
        availability: Option<String>,
        lead_time_days: Option<i32>,
    ) -> Self {
        Self { line_number, sku, name, quantity, unit_price, total, availability, lead_time_days }
    }
}

fn parse_quoted_items_py(
    items: &[X402QuotedItemInput],
) -> PyResult<Vec<stateset_core::QuotedItem>> {
    items
        .iter()
        .map(|item| {
            Ok(stateset_core::QuotedItem {
                line_number: item.line_number,
                sku: item.sku.clone(),
                name: item.name.clone(),
                quantity: item.quantity,
                unit_price: parse_decimal_py(&item.unit_price, "unit_price")?,
                total: parse_decimal_py(&item.total, "total")?,
                availability: item
                    .availability
                    .as_deref()
                    .map(parse_item_availability_py)
                    .transpose()?
                    .unwrap_or_default(),
                lead_time_days: item.lead_time_days,
            })
        })
        .collect()
}

/// Quoted item on an A2A quote or purchase.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402QuotedItem {
    #[pyo3(get)]
    pub(crate) line_number: u32,
    #[pyo3(get)]
    pub(crate) sku: Option<String>,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) quantity: i32,
    #[pyo3(get)]
    pub(crate) unit_price: String,
    #[pyo3(get)]
    pub(crate) total: String,
    #[pyo3(get)]
    pub(crate) availability: String,
    #[pyo3(get)]
    pub(crate) lead_time_days: Option<i32>,
}

impl From<stateset_core::QuotedItem> for X402QuotedItem {
    fn from(item: stateset_core::QuotedItem) -> Self {
        Self {
            line_number: item.line_number,
            sku: item.sku,
            name: item.name,
            quantity: item.quantity,
            unit_price: item.unit_price.to_string(),
            total: item.total.to_string(),
            availability: item_availability_str_py(item.availability).to_string(),
            lead_time_days: item.lead_time_days,
        }
    }
}

/// A2A skill quote record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402Quote {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) quote_number: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) buyer_agent_id: String,
    #[pyo3(get)]
    pub(crate) seller_agent_id: String,
    #[pyo3(get)]
    pub(crate) items: Vec<X402QuotedItem>,
    #[pyo3(get)]
    pub(crate) subtotal: String,
    #[pyo3(get)]
    pub(crate) tax_amount: String,
    #[pyo3(get)]
    pub(crate) shipping_amount: String,
    #[pyo3(get)]
    pub(crate) discount_amount: String,
    #[pyo3(get)]
    pub(crate) total: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) payment_network: Option<String>,
    #[pyo3(get)]
    pub(crate) payment_asset: Option<String>,
    #[pyo3(get)]
    pub(crate) shipping_address: Option<CartAddress>,
    #[pyo3(get)]
    pub(crate) valid_until: String,
    #[pyo3(get)]
    pub(crate) purchase_id: Option<String>,
    #[pyo3(get)]
    pub(crate) payment_intent_id: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) metadata: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::SkillQuote> for X402Quote {
    fn from(q: stateset_core::SkillQuote) -> Self {
        Self {
            id: q.id.to_string(),
            quote_number: q.quote_number,
            status: q.status.to_string(),
            buyer_agent_id: q.buyer_agent_id.to_string(),
            seller_agent_id: q.seller_agent_id.to_string(),
            items: q.items.into_iter().map(Into::into).collect(),
            subtotal: q.subtotal.to_string(),
            tax_amount: q.tax_amount.to_string(),
            shipping_amount: q.shipping_amount.to_string(),
            discount_amount: q.discount_amount.to_string(),
            total: q.total.to_string(),
            currency: q.currency.to_string(),
            payment_network: q.payment_network.map(|n| n.to_string()),
            payment_asset: q.payment_asset.map(|a| a.to_string().to_lowercase()),
            shipping_address: q.shipping_address.map(Into::into),
            valid_until: q.valid_until.to_rfc3339(),
            purchase_id: q.purchase_id.map(|id| id.to_string()),
            payment_intent_id: q.payment_intent_id.map(|id| id.to_string()),
            notes: q.notes,
            metadata: q.metadata,
            created_at: q.created_at.to_rfc3339(),
            updated_at: q.updated_at.to_rfc3339(),
        }
    }
}

/// A2A purchase record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402Purchase {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) purchase_number: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) buyer_agent_id: String,
    #[pyo3(get)]
    pub(crate) seller_agent_id: String,
    #[pyo3(get)]
    pub(crate) quote_id: Option<String>,
    #[pyo3(get)]
    pub(crate) cart_id: Option<String>,
    #[pyo3(get)]
    pub(crate) order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) payment_intent_id: Option<String>,
    #[pyo3(get)]
    pub(crate) items: Vec<X402QuotedItem>,
    #[pyo3(get)]
    pub(crate) total: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) fulfillment_type: Option<String>,
    #[pyo3(get)]
    pub(crate) tracking_info: Option<String>,
    #[pyo3(get)]
    pub(crate) delivered_at: Option<String>,
    #[pyo3(get)]
    pub(crate) delivery_confirmed_at: Option<String>,
    #[pyo3(get)]
    pub(crate) delivery_confirmation_signature: Option<String>,
    #[pyo3(get)]
    pub(crate) buyer_rating: Option<u32>,
    #[pyo3(get)]
    pub(crate) buyer_feedback: Option<String>,
    #[pyo3(get)]
    pub(crate) seller_rating: Option<u32>,
    #[pyo3(get)]
    pub(crate) seller_feedback: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) metadata: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::A2APurchase> for X402Purchase {
    fn from(p: stateset_core::A2APurchase) -> Self {
        Self {
            id: p.id.to_string(),
            purchase_number: p.purchase_number,
            status: p.status.to_string(),
            buyer_agent_id: p.buyer_agent_id.to_string(),
            seller_agent_id: p.seller_agent_id.to_string(),
            quote_id: p.quote_id.map(|id| id.to_string()),
            cart_id: p.cart_id.map(|id| id.to_string()),
            order_id: p.order_id.map(|id| id.to_string()),
            payment_intent_id: p.payment_intent_id.map(|id| id.to_string()),
            items: p.items.into_iter().map(Into::into).collect(),
            total: p.total.to_string(),
            currency: p.currency.to_string(),
            fulfillment_type: p.fulfillment_type,
            tracking_info: p.tracking_info,
            delivered_at: p.delivered_at.map(|dt| dt.to_rfc3339()),
            delivery_confirmed_at: p.delivery_confirmed_at.map(|dt| dt.to_rfc3339()),
            delivery_confirmation_signature: p.delivery_confirmation_signature,
            buyer_rating: p.buyer_rating.map(u32::from),
            buyer_feedback: p.buyer_feedback,
            seller_rating: p.seller_rating.map(u32::from),
            seller_feedback: p.seller_feedback,
            notes: p.notes,
            metadata: p.metadata,
            created_at: p.created_at.to_rfc3339(),
            updated_at: p.updated_at.to_rfc3339(),
        }
    }
}

/// Bilateral A2A Net-30/60/90 credit terms line.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402CreditTerms {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) tenant_id: String,
    #[pyo3(get)]
    pub(crate) creditor_agent_id: String,
    #[pyo3(get)]
    pub(crate) debtor_agent_id: String,
    #[pyo3(get)]
    pub(crate) credit_limit: String,
    #[pyo3(get)]
    pub(crate) outstanding_balance: String,
    #[pyo3(get)]
    pub(crate) available_credit: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) payment_terms: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) min_trust_tier: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::A2ACreditTerms> for X402CreditTerms {
    fn from(t: stateset_core::A2ACreditTerms) -> Self {
        let available_credit = t.available_credit().to_string();
        Self {
            id: t.id.to_string(),
            tenant_id: t.tenant_id,
            creditor_agent_id: t.creditor_agent_id,
            debtor_agent_id: t.debtor_agent_id,
            credit_limit: t.credit_limit.to_string(),
            outstanding_balance: t.outstanding_balance.to_string(),
            available_credit,
            currency: t.currency,
            payment_terms: t.payment_terms.to_string(),
            status: t.status.to_string(),
            min_trust_tier: t.min_trust_tier,
            created_at: t.created_at.to_rfc3339(),
            updated_at: t.updated_at.to_rfc3339(),
        }
    }
}

/// Ledger entry on an A2A credit terms line.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402CreditEntry {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) terms_id: String,
    #[pyo3(get)]
    pub(crate) tenant_id: String,
    #[pyo3(get)]
    pub(crate) entry_type: String,
    #[pyo3(get)]
    pub(crate) amount: String,
    #[pyo3(get)]
    pub(crate) balance_after: String,
    #[pyo3(get)]
    pub(crate) reference_id: Option<String>,
    #[pyo3(get)]
    pub(crate) notes: Option<String>,
    #[pyo3(get)]
    pub(crate) due_date: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::A2ACreditEntry> for X402CreditEntry {
    fn from(e: stateset_core::A2ACreditEntry) -> Self {
        Self {
            id: e.id.to_string(),
            terms_id: e.terms_id.to_string(),
            tenant_id: e.tenant_id,
            entry_type: e.entry_type.to_string(),
            amount: e.amount.to_string(),
            balance_after: e.balance_after.to_string(),
            reference_id: e.reference_id,
            notes: e.notes,
            due_date: e.due_date.map(|dt| dt.to_rfc3339()),
            created_at: e.created_at.to_rfc3339(),
        }
    }
}

/// Result of charging or paying against an A2A credit terms line.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402CreditTermsMovement {
    #[pyo3(get)]
    pub(crate) terms: X402CreditTerms,
    #[pyo3(get)]
    pub(crate) entry: X402CreditEntry,
}

/// Durable A2A agent message record.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct X402AgentMessage {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) tenant_id: String,
    #[pyo3(get)]
    pub(crate) conversation_id: String,
    #[pyo3(get)]
    pub(crate) from_agent_id: String,
    #[pyo3(get)]
    pub(crate) to_agent_id: String,
    #[pyo3(get)]
    pub(crate) message_type: String,
    /// JSON-encoded payload.
    #[pyo3(get)]
    pub(crate) payload: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) sequence_number: u64,
    #[pyo3(get)]
    pub(crate) attempts: u32,
    #[pyo3(get)]
    pub(crate) max_attempts: u32,
    #[pyo3(get)]
    pub(crate) next_retry_at: Option<String>,
    #[pyo3(get)]
    pub(crate) acknowledged_at: Option<String>,
    #[pyo3(get)]
    pub(crate) error: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::A2AAgentMessage> for X402AgentMessage {
    fn from(m: stateset_core::A2AAgentMessage) -> Self {
        Self {
            id: m.id.to_string(),
            tenant_id: m.tenant_id,
            conversation_id: m.conversation_id.to_string(),
            from_agent_id: m.from_agent_id.to_string(),
            to_agent_id: m.to_agent_id.to_string(),
            message_type: m.message_type,
            payload: json_value_to_string(&m.payload),
            status: m.status.to_string(),
            sequence_number: m.sequence_number,
            attempts: m.attempts,
            max_attempts: m.max_attempts,
            next_retry_at: m.next_retry_at.map(|dt| dt.to_rfc3339()),
            acknowledged_at: m.acknowledged_at.map(|dt| dt.to_rfc3339()),
            error: m.error,
            created_at: m.created_at.to_rfc3339(),
        }
    }
}

/// x402 payment intents, agent cards, and credit ledger API.
#[pyclass]
pub struct X402Api {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl X402Api {
    /// Create a new x402 payment intent.
    #[pyo3(signature = (
        payer_address,
        payee_address,
        amount,
        asset=None,
        network=None,
        signature_scheme=None,
        nonce=None,
        validity_seconds=None,
        resource_uri=None,
        resource_method=None,
        description=None,
        cart_id=None,
        order_id=None,
        invoice_id=None,
        merchant_id=None,
        idempotency_key=None,
        metadata=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn create_intent(
        &self,
        payer_address: String,
        payee_address: String,
        amount: u64,
        asset: Option<String>,
        network: Option<String>,
        signature_scheme: Option<String>,
        nonce: Option<u64>,
        validity_seconds: Option<u64>,
        resource_uri: Option<String>,
        resource_method: Option<String>,
        description: Option<String>,
        cart_id: Option<String>,
        order_id: Option<String>,
        invoice_id: Option<String>,
        merchant_id: Option<String>,
        idempotency_key: Option<String>,
        metadata: Option<String>,
    ) -> PyResult<X402Intent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_asset = asset
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Asset>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Asset::Usdc);
        let parsed_network = network
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Network>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 network: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Network::SetChain);
        let parsed_scheme = signature_scheme
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402SignatureScheme>().map_err(|e| {
                    PyValueError::new_err(format!("Invalid x402 signature scheme: {e}"))
                })
            })
            .transpose()?;
        let intent = commerce
            .x402()
            .create_intent(stateset_core::CreateX402PaymentIntent {
                payer_address,
                payee_address,
                amount,
                asset: parsed_asset,
                network: parsed_network,
                signature_scheme: parsed_scheme,
                nonce,
                validity_seconds,
                resource_uri,
                resource_method,
                description,
                cart_id: parse_optional_uuid(cart_id.as_deref(), "cart_id")?,
                order_id: parse_optional_uuid(order_id.as_deref(), "order_id")?,
                invoice_id: parse_optional_uuid(invoice_id.as_deref(), "invoice_id")?,
                merchant_id,
                idempotency_key,
                metadata,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(intent)
    }

    /// Sign an x402 payment intent with a signature and public key.
    #[pyo3(signature = (intent_id, signature, public_key, signature_scheme=None))]
    fn sign_intent(
        &self,
        intent_id: String,
        signature: String,
        public_key: String,
        signature_scheme: Option<String>,
    ) -> PyResult<X402Intent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            intent_id.parse().map_err(|_| PyValueError::new_err("Invalid intent UUID"))?;
        let parsed_scheme = signature_scheme
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402SignatureScheme>().map_err(|e| {
                    PyValueError::new_err(format!("Invalid x402 signature scheme: {e}"))
                })
            })
            .transpose()?;
        let signed = commerce
            .x402()
            .sign_intent(
                uuid,
                stateset_core::SignX402PaymentIntent {
                    intent_id: uuid,
                    signature_scheme: parsed_scheme,
                    signature,
                    public_key,
                    signature_bundle: None,
                    public_key_bundle: None,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(signed)
    }

    /// Get an x402 payment intent by ID.
    fn get_intent(&self, id: String) -> PyResult<Option<X402Intent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let intent =
            commerce.x402().get_intent(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(intent)
    }

    /// List x402 payment intents with optional filtering.
    #[pyo3(signature = (payer_address=None, payee_address=None, status=None, network=None, asset=None, order_id=None, batch_id=None, limit=None, offset=None))]
    #[allow(clippy::too_many_arguments)]
    fn list_intents(
        &self,
        payer_address: Option<String>,
        payee_address: Option<String>,
        status: Option<String>,
        network: Option<String>,
        asset: Option<String>,
        order_id: Option<String>,
        batch_id: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<X402Intent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let intents = commerce
            .x402()
            .list_intents(stateset_core::X402PaymentIntentFilter {
                payer_address,
                payee_address,
                status: status
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402IntentStatus>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid x402 status: {e}")))
                    })
                    .transpose()?,
                network: network
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402Network>().map_err(|e| {
                            PyValueError::new_err(format!("Invalid x402 network: {e}"))
                        })
                    })
                    .transpose()?,
                asset: asset
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402Asset>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
                    })
                    .transpose()?,
                order_id: parse_optional_uuid(order_id.as_deref(), "order_id")?,
                batch_id: parse_optional_uuid(batch_id.as_deref(), "batch_id")?,
                limit,
                offset,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(intents)
    }

    /// Mark an x402 payment intent as settled on-chain.
    fn mark_settled(
        &self,
        intent_id: String,
        tx_hash: String,
        block_number: u64,
    ) -> PyResult<X402Intent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            intent_id.parse().map_err(|_| PyValueError::new_err("Invalid intent UUID"))?;
        let intent = commerce
            .x402()
            .mark_settled(uuid, &tx_hash, block_number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(intent)
    }

    /// Get the next sequential nonce for a payer wallet address.
    fn get_next_nonce(&self, payer_address: String) -> PyResult<u64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        commerce
            .x402()
            .get_next_nonce(&payer_address)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Register an x402 / A2A agent card.
    #[pyo3(signature = (
        name,
        wallet_address,
        public_key,
        description=None,
        supported_networks=None,
        supported_assets=None,
        a2a_skills=None,
        trust_level=None,
        endpoint_url=None,
        endpoint_protocol=None,
        merchant_id=None,
        merchant_name=None,
        business_category=None,
        max_transaction_amount=None,
        daily_volume_limit=None,
        requires_kyc=None,
        metadata=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn register_agent(
        &self,
        name: String,
        wallet_address: String,
        public_key: String,
        description: Option<String>,
        supported_networks: Option<Vec<String>>,
        supported_assets: Option<Vec<String>>,
        a2a_skills: Option<Vec<String>>,
        trust_level: Option<String>,
        endpoint_url: Option<String>,
        endpoint_protocol: Option<String>,
        merchant_id: Option<String>,
        merchant_name: Option<String>,
        business_category: Option<String>,
        max_transaction_amount: Option<u64>,
        daily_volume_limit: Option<u64>,
        requires_kyc: Option<bool>,
        metadata: Option<String>,
    ) -> PyResult<X402AgentCard> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_networks = supported_networks
            .map(|list| {
                list.into_iter()
                    .map(|s| {
                        s.parse::<stateset_core::X402Network>().map_err(|e| {
                            PyValueError::new_err(format!("Invalid x402 network: {e}"))
                        })
                    })
                    .collect::<PyResult<Vec<_>>>()
            })
            .transpose()?;
        let parsed_assets = supported_assets
            .map(|list| {
                list.into_iter()
                    .map(|s| {
                        s.parse::<stateset_core::X402Asset>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
                    })
                    .collect::<PyResult<Vec<_>>>()
            })
            .transpose()?;
        let parsed_skills = a2a_skills
            .map(|list| {
                list.into_iter()
                    .map(|s| {
                        s.parse::<stateset_core::A2ASkill>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid A2A skill: {e}")))
                    })
                    .collect::<PyResult<Vec<_>>>()
            })
            .transpose()?;
        let parsed_trust = trust_level
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::TrustLevel>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid trust level: {e}")))
            })
            .transpose()?;
        let card = commerce
            .x402()
            .register_agent(stateset_core::CreateAgentCard {
                name,
                description,
                wallet_address,
                public_key,
                supported_networks: parsed_networks,
                supported_assets: parsed_assets,
                a2a_skills: parsed_skills,
                trust_level: parsed_trust,
                endpoint_url,
                endpoint_protocol,
                merchant_id,
                merchant_name,
                business_category,
                max_transaction_amount,
                daily_volume_limit,
                requires_kyc,
                metadata,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(card.into())
    }

    /// Discover registered agents matching optional network, asset, skill, and trust criteria.
    #[pyo3(signature = (network=None, asset=None, skill=None, trust_level=None))]
    fn discover_agents(
        &self,
        network: Option<String>,
        asset: Option<String>,
        skill: Option<String>,
        trust_level: Option<String>,
    ) -> PyResult<Vec<X402AgentCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let agents = commerce
            .x402()
            .discover_agents(
                network
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402Network>().map_err(|e| {
                            PyValueError::new_err(format!("Invalid x402 network: {e}"))
                        })
                    })
                    .transpose()?,
                asset
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402Asset>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
                    })
                    .transpose()?,
                skill
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::A2ASkill>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid A2A skill: {e}")))
                    })
                    .transpose()?,
                trust_level
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::TrustLevel>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid trust level: {e}")))
                    })
                    .transpose()?,
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(agents.into_iter().map(Into::into).collect())
    }

    /// Get an agent card by ID.
    fn get_agent(&self, id: String) -> PyResult<Option<X402AgentCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let card =
            commerce.x402().get_agent(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(card.map(Into::into))
    }

    /// Get an agent card by wallet address.
    fn get_agent_by_wallet(&self, wallet_address: String) -> PyResult<Option<X402AgentCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let card = commerce
            .x402()
            .get_agent_by_wallet(&wallet_address)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(card.map(Into::into))
    }

    /// Mark an agent card as verified.
    fn verify_agent(&self, id: String) -> PyResult<X402AgentCard> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let card = commerce
            .x402()
            .verify_agent(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(card.into())
    }

    /// List registered agent cards with optional filtering.
    #[pyo3(signature = (wallet_address=None, trust_level=None, min_trust_level=None, network=None, asset=None, skill=None, active=None, merchant_id=None, limit=None, offset=None))]
    #[allow(clippy::too_many_arguments)]
    fn list_agents(
        &self,
        wallet_address: Option<String>,
        trust_level: Option<String>,
        min_trust_level: Option<String>,
        network: Option<String>,
        asset: Option<String>,
        skill: Option<String>,
        active: Option<bool>,
        merchant_id: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<X402AgentCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let agents = commerce
            .x402()
            .list_agents(stateset_core::AgentCardFilter {
                wallet_address,
                trust_level: trust_level
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::TrustLevel>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid trust level: {e}")))
                    })
                    .transpose()?,
                min_trust_level: min_trust_level
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::TrustLevel>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid trust level: {e}")))
                    })
                    .transpose()?,
                network: network
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402Network>().map_err(|e| {
                            PyValueError::new_err(format!("Invalid x402 network: {e}"))
                        })
                    })
                    .transpose()?,
                asset: asset
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402Asset>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
                    })
                    .transpose()?,
                skill: skill
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::A2ASkill>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid A2A skill: {e}")))
                    })
                    .transpose()?,
                active,
                merchant_id,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(agents.into_iter().map(Into::into).collect())
    }

    /// Get the credit balance (base units) for a payer wallet, asset, and network.
    #[pyo3(signature = (payer_address, asset=None, network=None))]
    fn get_credit_balance(
        &self,
        payer_address: String,
        asset: Option<String>,
        network: Option<String>,
    ) -> PyResult<u64> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_asset = asset
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Asset>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Asset::Usdc);
        let parsed_network = network
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Network>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 network: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Network::SetChain);
        commerce
            .x402()
            .get_credit_balance(&payer_address, parsed_asset, parsed_network)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Get the credit account for a payer wallet, asset, and network.
    #[pyo3(signature = (payer_address, asset=None, network=None))]
    fn get_credit_account(
        &self,
        payer_address: String,
        asset: Option<String>,
        network: Option<String>,
    ) -> PyResult<Option<X402CreditAccount>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_asset = asset
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Asset>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Asset::Usdc);
        let parsed_network = network
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Network>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 network: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Network::SetChain);
        let account = commerce
            .x402()
            .get_credit_account(&payer_address, parsed_asset, parsed_network)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(account.map(Into::into))
    }

    /// Credit a payer's x402 credit ledger account.
    #[pyo3(signature = (payer_address, amount, asset=None, network=None, reason=None, reference_id=None, metadata=None))]
    #[allow(clippy::too_many_arguments)]
    fn credit_account(
        &self,
        payer_address: String,
        amount: u64,
        asset: Option<String>,
        network: Option<String>,
        reason: Option<String>,
        reference_id: Option<String>,
        metadata: Option<String>,
    ) -> PyResult<X402CreditTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_asset = asset
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Asset>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Asset::Usdc);
        let parsed_network = network
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Network>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 network: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Network::SetChain);
        let txn = commerce
            .x402()
            .credit_account(
                &payer_address,
                parsed_asset,
                parsed_network,
                amount,
                reason,
                reference_id,
                metadata,
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(txn.into())
    }

    /// Debit a payer's x402 credit ledger account.
    #[pyo3(signature = (payer_address, amount, asset=None, network=None, reason=None, reference_id=None, metadata=None))]
    #[allow(clippy::too_many_arguments)]
    fn debit_account(
        &self,
        payer_address: String,
        amount: u64,
        asset: Option<String>,
        network: Option<String>,
        reason: Option<String>,
        reference_id: Option<String>,
        metadata: Option<String>,
    ) -> PyResult<X402CreditTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_asset = asset
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Asset>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Asset::Usdc);
        let parsed_network = network
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::X402Network>()
                    .map_err(|e| PyValueError::new_err(format!("Invalid x402 network: {e}")))
            })
            .transpose()?
            .unwrap_or(stateset_core::X402Network::SetChain);
        let txn = commerce
            .x402()
            .debit_account(
                &payer_address,
                parsed_asset,
                parsed_network,
                amount,
                reason,
                reference_id,
                metadata,
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(txn.into())
    }

    /// List x402 credit account ledger transactions.
    #[pyo3(signature = (payer_address=None, asset=None, network=None, direction=None, limit=None, offset=None))]
    fn list_credit_transactions(
        &self,
        payer_address: Option<String>,
        asset: Option<String>,
        network: Option<String>,
        direction: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<X402CreditTransaction>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let txns = commerce
            .x402()
            .list_credit_transactions(stateset_core::X402CreditTransactionFilter {
                payer_address,
                asset: asset
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402Asset>()
                            .map_err(|e| PyValueError::new_err(format!("Invalid x402 asset: {e}")))
                    })
                    .transpose()?,
                network: network
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402Network>().map_err(|e| {
                            PyValueError::new_err(format!("Invalid x402 network: {e}"))
                        })
                    })
                    .transpose()?,
                direction: direction
                    .as_deref()
                    .map(|s| {
                        s.parse::<stateset_core::X402CreditDirection>().map_err(|e| {
                            PyValueError::new_err(format!("Invalid credit direction: {e}"))
                        })
                    })
                    .transpose()?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(txns.into_iter().map(Into::into).collect())
    }

    // ---- Payment Intent Lifecycle & Queries (+13) ----

    /// Mark a signed payment intent as sequenced into a batch.
    fn mark_sequenced(
        &self,
        id: String,
        sequence_number: u64,
        batch_id: String,
    ) -> PyResult<X402Intent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let batch_uuid = parse_uuid_str(&batch_id, "batch_id")?;
        let intent = commerce
            .x402()
            .mark_sequenced(uuid, sequence_number, batch_uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(intent)
    }

    /// Mark a payment intent as included in a Merkle batch.
    fn mark_batched(
        &self,
        id: String,
        merkle_root: String,
        inclusion_proof: Vec<String>,
        leaf_index: u32,
        total_leaves: u32,
    ) -> PyResult<X402Intent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let inclusion = stateset_core::X402BatchInclusion {
            merkle_root,
            inclusion_proof,
            leaf_index,
            total_leaves,
        };
        let intent = commerce
            .x402()
            .mark_batched(uuid, &inclusion)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(intent)
    }

    /// Mark a payment intent as failed with a reason.
    fn mark_failed(&self, id: String, reason: String) -> PyResult<X402Intent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let intent = commerce
            .x402()
            .mark_failed(uuid, &reason)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(intent)
    }

    /// Mark a payment intent as expired.
    fn mark_expired(&self, id: String) -> PyResult<X402Intent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let intent = commerce
            .x402()
            .mark_expired(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(intent)
    }

    /// Cancel a payment intent.
    fn cancel_intent(&self, id: String) -> PyResult<X402Intent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let intent = commerce
            .x402()
            .cancel_intent(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(intent)
    }

    /// List payment intents linked to a cart.
    fn intents_for_cart(&self, cart_id: String) -> PyResult<Vec<X402Intent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&cart_id, "cart_id")?;
        let intents = commerce
            .x402()
            .intents_for_cart(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(intents)
    }

    /// List payment intents linked to an order.
    fn intents_for_order(&self, order_id: String) -> PyResult<Vec<X402Intent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&order_id, "order_id")?;
        let intents = commerce
            .x402()
            .intents_for_order(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(intents)
    }

    /// Count payment intents matching optional filters.
    #[pyo3(signature = (payer_address=None, payee_address=None, status=None, network=None, asset=None, order_id=None, batch_id=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn count_intents(
        &self,
        payer_address: Option<String>,
        payee_address: Option<String>,
        status: Option<String>,
        network: Option<String>,
        asset: Option<String>,
        order_id: Option<String>,
        batch_id: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .x402()
            .count_intents(stateset_core::X402PaymentIntentFilter {
                payer_address,
                payee_address,
                status: status.as_deref().map(parse_x402_status_py).transpose()?,
                network: network.as_deref().map(parse_x402_network_py).transpose()?,
                asset: asset.as_deref().map(parse_x402_asset_py).transpose()?,
                order_id: parse_optional_uuid(order_id.as_deref(), "order_id")?,
                batch_id: parse_optional_uuid(batch_id.as_deref(), "batch_id")?,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Expire stale payment intents past their `valid_until` deadline.
    fn expire_stale_intents(&self) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .x402()
            .expire_stale_intents()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// List payment intents with a specific status.
    fn intents_by_status(&self, status: String) -> PyResult<Vec<X402Intent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let status = parse_x402_status_py(&status)?;
        let intents = commerce
            .x402()
            .intents_by_status(status)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(intents)
    }

    /// List pending (created) payment intents.
    fn pending_intents(&self) -> PyResult<Vec<X402Intent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let intents = commerce
            .x402()
            .pending_intents()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(intents)
    }

    /// List signed payment intents awaiting sequencing/settlement.
    fn signed_intents(&self) -> PyResult<Vec<X402Intent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let intents =
            commerce.x402().signed_intents().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(intents)
    }

    /// List settled payment intents.
    fn settled_intents(&self) -> PyResult<Vec<X402Intent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let intents = commerce
            .x402()
            .settled_intents()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_outputs(intents)
    }

    // ---- A2A Quotes & Purchases (+14) ----

    /// Create an A2A skill quote between buyer and seller agents.
    #[pyo3(signature = (
        buyer_agent_id,
        seller_agent_id,
        items,
        subtotal,
        total,
        valid_until,
        tax_amount=None,
        shipping_amount=None,
        discount_amount=None,
        currency=None,
        payment_network=None,
        payment_asset=None,
        shipping_address=None,
        notes=None,
        metadata=None,
    ))]
    fn create_quote(
        &self,
        buyer_agent_id: String,
        seller_agent_id: String,
        items: Vec<X402QuotedItemInput>,
        subtotal: String,
        total: String,
        valid_until: String,
        tax_amount: Option<String>,
        shipping_amount: Option<String>,
        discount_amount: Option<String>,
        currency: Option<String>,
        payment_network: Option<String>,
        payment_asset: Option<String>,
        shipping_address: Option<CartAddress>,
        notes: Option<String>,
        metadata: Option<String>,
    ) -> PyResult<X402Quote> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let quote = commerce
            .x402()
            .create_quote(stateset_core::CreateA2AQuote {
                buyer_agent_id: parse_uuid_str(&buyer_agent_id, "buyer_agent_id")?,
                seller_agent_id: parse_uuid_str(&seller_agent_id, "seller_agent_id")?,
                items: parse_quoted_items_py(&items)?,
                subtotal: parse_decimal_py(&subtotal, "subtotal")?,
                tax_amount: parse_decimal_arg(tax_amount.as_deref(), "tax_amount")?,
                shipping_amount: parse_decimal_arg(shipping_amount.as_deref(), "shipping_amount")?,
                discount_amount: parse_decimal_arg(discount_amount.as_deref(), "discount_amount")?,
                total: parse_decimal_py(&total, "total")?,
                currency: parse_optional_currency(currency.as_deref(), "currency")?,
                payment_network: payment_network
                    .as_deref()
                    .map(parse_x402_network_py)
                    .transpose()?,
                payment_asset: payment_asset.as_deref().map(parse_x402_asset_py).transpose()?,
                shipping_address: shipping_address.as_ref().map(Into::into),
                valid_until: parse_datetime_str(&valid_until, "valid_until")?,
                notes,
                metadata,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(quote.into())
    }

    /// Get an A2A quote by ID.
    fn get_quote(&self, id: String) -> PyResult<Option<X402Quote>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "quote_id")?;
        let quote =
            commerce.x402().get_quote(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(quote.map(Into::into))
    }

    /// Get an A2A quote by quote number.
    fn get_quote_by_number(&self, quote_number: String) -> PyResult<Option<X402Quote>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let quote = commerce
            .x402()
            .get_quote_by_number(&quote_number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(quote.map(Into::into))
    }

    /// Update the status of an A2A quote.
    fn update_quote_status(&self, id: String, status: String) -> PyResult<X402Quote> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "quote_id")?;
        let status = parse_quote_status_py(&status)?;
        let quote = commerce
            .x402()
            .update_quote_status(uuid, status)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(quote.into())
    }

    /// List A2A quotes matching optional filters.
    #[pyo3(signature = (buyer_agent_id=None, seller_agent_id=None, status=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_quotes(
        &self,
        buyer_agent_id: Option<String>,
        seller_agent_id: Option<String>,
        status: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<X402Quote>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let quotes = commerce
            .x402()
            .list_quotes(stateset_core::SkillQuoteFilter {
                buyer_agent_id: parse_optional_uuid(buyer_agent_id.as_deref(), "buyer_agent_id")?,
                seller_agent_id: parse_optional_uuid(
                    seller_agent_id.as_deref(),
                    "seller_agent_id",
                )?,
                status: status.as_deref().map(parse_quote_status_py).transpose()?,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(quotes.into_iter().map(Into::into).collect())
    }

    /// Count A2A quotes matching optional filters.
    #[pyo3(signature = (buyer_agent_id=None, seller_agent_id=None, status=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn count_quotes(
        &self,
        buyer_agent_id: Option<String>,
        seller_agent_id: Option<String>,
        status: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .x402()
            .count_quotes(stateset_core::SkillQuoteFilter {
                buyer_agent_id: parse_optional_uuid(buyer_agent_id.as_deref(), "buyer_agent_id")?,
                seller_agent_id: parse_optional_uuid(
                    seller_agent_id.as_deref(),
                    "seller_agent_id",
                )?,
                status: status.as_deref().map(parse_quote_status_py).transpose()?,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Create an A2A purchase between buyer and seller agents.
    #[pyo3(signature = (
        buyer_agent_id,
        seller_agent_id,
        items,
        total,
        quote_id=None,
        payment_intent_id=None,
        currency=None,
        fulfillment_type=None,
        notes=None,
        metadata=None,
    ))]
    fn create_purchase(
        &self,
        buyer_agent_id: String,
        seller_agent_id: String,
        items: Vec<X402QuotedItemInput>,
        total: String,
        quote_id: Option<String>,
        payment_intent_id: Option<String>,
        currency: Option<String>,
        fulfillment_type: Option<String>,
        notes: Option<String>,
        metadata: Option<String>,
    ) -> PyResult<X402Purchase> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let purchase = commerce
            .x402()
            .create_purchase(stateset_core::CreateA2APurchase {
                buyer_agent_id: parse_uuid_str(&buyer_agent_id, "buyer_agent_id")?,
                seller_agent_id: parse_uuid_str(&seller_agent_id, "seller_agent_id")?,
                quote_id: parse_optional_uuid(quote_id.as_deref(), "quote_id")?,
                payment_intent_id: parse_optional_uuid(
                    payment_intent_id.as_deref(),
                    "payment_intent_id",
                )?,
                items: parse_quoted_items_py(&items)?,
                total: parse_decimal_py(&total, "total")?,
                currency: parse_optional_currency(currency.as_deref(), "currency")?,
                fulfillment_type,
                notes,
                metadata,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(purchase.into())
    }

    /// Get an A2A purchase by ID.
    fn get_purchase(&self, id: String) -> PyResult<Option<X402Purchase>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "purchase_id")?;
        let purchase = commerce
            .x402()
            .get_purchase(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(purchase.map(Into::into))
    }

    /// Get an A2A purchase by purchase number.
    fn get_purchase_by_number(&self, purchase_number: String) -> PyResult<Option<X402Purchase>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let purchase = commerce
            .x402()
            .get_purchase_by_number(&purchase_number)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(purchase.map(Into::into))
    }

    /// Update the status of an A2A purchase.
    fn update_purchase_status(&self, id: String, status: String) -> PyResult<X402Purchase> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "purchase_id")?;
        let status = parse_purchase_status_py(&status)?;
        let purchase = commerce
            .x402()
            .update_purchase_status(uuid, status)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(purchase.into())
    }

    /// Link an A2A purchase to a commerce order.
    fn link_purchase_to_order(
        &self,
        purchase_id: String,
        order_id: String,
    ) -> PyResult<X402Purchase> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let p_uuid = parse_uuid_str(&purchase_id, "purchase_id")?;
        let o_uuid = parse_uuid_str(&order_id, "order_id")?;
        let purchase = commerce
            .x402()
            .link_purchase_to_order(p_uuid, o_uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(purchase.into())
    }

    /// Confirm delivery of an A2A purchase with buyer signature and optional rating/feedback.
    #[pyo3(signature = (purchase_id, signature, rating=None, feedback=None))]
    fn confirm_delivery(
        &self,
        purchase_id: String,
        signature: String,
        rating: Option<u32>,
        feedback: Option<String>,
    ) -> PyResult<X402Purchase> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let p_uuid = parse_uuid_str(&purchase_id, "purchase_id")?;
        let rating_u8 = rating
            .map(|r| {
                u8::try_from(r).map_err(|_| PyValueError::new_err("Invalid rating: expected 0-255"))
            })
            .transpose()?;
        let purchase = commerce
            .x402()
            .confirm_delivery(p_uuid, &signature, rating_u8, feedback.as_deref())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(purchase.into())
    }

    /// List A2A purchases matching optional filters.
    #[pyo3(signature = (buyer_agent_id=None, seller_agent_id=None, status=None, order_id=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn list_purchases(
        &self,
        buyer_agent_id: Option<String>,
        seller_agent_id: Option<String>,
        status: Option<String>,
        order_id: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<X402Purchase>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let purchases = commerce
            .x402()
            .list_purchases(stateset_core::A2APurchaseFilter {
                buyer_agent_id: parse_optional_uuid(buyer_agent_id.as_deref(), "buyer_agent_id")?,
                seller_agent_id: parse_optional_uuid(
                    seller_agent_id.as_deref(),
                    "seller_agent_id",
                )?,
                status: status.as_deref().map(parse_purchase_status_py).transpose()?,
                order_id: parse_optional_uuid(order_id.as_deref(), "order_id")?,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(purchases.into_iter().map(Into::into).collect())
    }

    /// Count A2A purchases matching optional filters.
    #[pyo3(signature = (buyer_agent_id=None, seller_agent_id=None, status=None, order_id=None, from_date=None, to_date=None, limit=None, offset=None))]
    fn count_purchases(
        &self,
        buyer_agent_id: Option<String>,
        seller_agent_id: Option<String>,
        status: Option<String>,
        order_id: Option<String>,
        from_date: Option<String>,
        to_date: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .x402()
            .count_purchases(stateset_core::A2APurchaseFilter {
                buyer_agent_id: parse_optional_uuid(buyer_agent_id.as_deref(), "buyer_agent_id")?,
                seller_agent_id: parse_optional_uuid(
                    seller_agent_id.as_deref(),
                    "seller_agent_id",
                )?,
                status: status.as_deref().map(parse_purchase_status_py).transpose()?,
                order_id: parse_optional_uuid(order_id.as_deref(), "order_id")?,
                from_date: parse_optional_datetime(from_date.as_deref(), "from_date")?,
                to_date: parse_optional_datetime(to_date.as_deref(), "to_date")?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    // ---- Credit Ledger (+2) ----

    /// Get or create a metered credit account for a payer/asset/network tuple.
    #[pyo3(signature = (payer_address, asset=None, network=None))]
    fn get_or_create_credit_account(
        &self,
        payer_address: String,
        asset: Option<String>,
        network: Option<String>,
    ) -> PyResult<X402CreditAccount> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_asset = asset
            .as_deref()
            .map(parse_x402_asset_py)
            .transpose()?
            .unwrap_or(stateset_core::X402Asset::Usdc);
        let parsed_network = network
            .as_deref()
            .map(parse_x402_network_py)
            .transpose()?
            .unwrap_or(stateset_core::X402Network::SetChain);
        let account = commerce
            .x402()
            .get_or_create_credit_account(&payer_address, parsed_asset, parsed_network)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(account.into())
    }

    /// Adjust a metered credit balance in either credit or debit direction.
    #[pyo3(signature = (payer_address, direction, amount, asset=None, network=None, reason=None, reference_id=None, metadata=None))]
    fn adjust_credit_balance(
        &self,
        payer_address: String,
        direction: String,
        amount: u64,
        asset: Option<String>,
        network: Option<String>,
        reason: Option<String>,
        reference_id: Option<String>,
        metadata: Option<String>,
    ) -> PyResult<X402CreditTransaction> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_asset = asset
            .as_deref()
            .map(parse_x402_asset_py)
            .transpose()?
            .unwrap_or(stateset_core::X402Asset::Usdc);
        let parsed_network = network
            .as_deref()
            .map(parse_x402_network_py)
            .transpose()?
            .unwrap_or(stateset_core::X402Network::SetChain);
        let txn = commerce
            .x402()
            .adjust_credit_balance(stateset_core::X402CreditAdjustment {
                payer_address,
                asset: parsed_asset,
                network: parsed_network,
                direction: parse_credit_direction_py(&direction)?,
                amount,
                reason,
                reference_id,
                metadata,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(txn.into())
    }

    // ---- A2A Credit Terms (+6) ----

    /// Create bilateral Net-30/60/90 credit terms between two agents.
    #[pyo3(signature = (tenant_id, creditor_agent_id, debtor_agent_id, credit_limit, currency=None, payment_terms=None, min_trust_tier=None))]
    fn create_credit_terms(
        &self,
        tenant_id: String,
        creditor_agent_id: String,
        debtor_agent_id: String,
        credit_limit: String,
        currency: Option<String>,
        payment_terms: Option<String>,
        min_trust_tier: Option<String>,
    ) -> PyResult<X402CreditTerms> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let terms = commerce
            .x402()
            .create_credit_terms(stateset_core::CreateA2ACreditTerms {
                tenant_id,
                creditor_agent_id,
                debtor_agent_id,
                credit_limit: parse_decimal_py(&credit_limit, "credit_limit")?,
                currency,
                payment_terms: payment_terms
                    .as_deref()
                    .map(parse_credit_payment_terms_py)
                    .transpose()?,
                min_trust_tier,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(terms.into())
    }

    /// Get A2A credit terms by tenant and ID.
    fn get_credit_terms(&self, tenant_id: String, id: String) -> PyResult<Option<X402CreditTerms>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "terms_id")?;
        let terms = commerce
            .x402()
            .get_credit_terms(&tenant_id, uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(terms.map(Into::into))
    }

    /// List A2A credit terms for a tenant with optional filters.
    #[pyo3(signature = (tenant_id, creditor_agent_id=None, debtor_agent_id=None, status=None, limit=None, offset=None))]
    fn list_credit_terms(
        &self,
        tenant_id: String,
        creditor_agent_id: Option<String>,
        debtor_agent_id: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<X402CreditTerms>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let terms = commerce
            .x402()
            .list_credit_terms(stateset_core::A2ACreditTermsFilter {
                tenant_id,
                creditor_agent_id,
                debtor_agent_id,
                status: status.as_deref().map(parse_credit_terms_status_py).transpose()?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(terms.into_iter().map(Into::into).collect())
    }

    /// Charge against an A2A credit terms line.
    #[pyo3(signature = (tenant_id, terms_id, amount, reference_id=None, notes=None))]
    fn charge_credit_terms(
        &self,
        tenant_id: String,
        terms_id: String,
        amount: String,
        reference_id: Option<String>,
        notes: Option<String>,
    ) -> PyResult<X402CreditTermsMovement> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let (terms, entry) = commerce
            .x402()
            .charge_credit_terms(stateset_core::A2ACreditMovement {
                tenant_id,
                terms_id: parse_uuid_str(&terms_id, "terms_id")?,
                amount: parse_decimal_py(&amount, "amount")?,
                reference_id,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(X402CreditTermsMovement { terms: terms.into(), entry: entry.into() })
    }

    /// Record a payment against an A2A credit terms line.
    #[pyo3(signature = (tenant_id, terms_id, amount, reference_id=None, notes=None))]
    fn record_credit_terms_payment(
        &self,
        tenant_id: String,
        terms_id: String,
        amount: String,
        reference_id: Option<String>,
        notes: Option<String>,
    ) -> PyResult<X402CreditTermsMovement> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let (terms, entry) = commerce
            .x402()
            .record_credit_terms_payment(stateset_core::A2ACreditMovement {
                tenant_id,
                terms_id: parse_uuid_str(&terms_id, "terms_id")?,
                amount: parse_decimal_py(&amount, "amount")?,
                reference_id,
                notes,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(X402CreditTermsMovement { terms: terms.into(), entry: entry.into() })
    }

    /// List ledger entries for an A2A credit terms line.
    fn list_credit_terms_entries(
        &self,
        tenant_id: String,
        terms_id: String,
    ) -> PyResult<Vec<X402CreditEntry>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&terms_id, "terms_id")?;
        let entries = commerce
            .x402()
            .list_credit_terms_entries(&tenant_id, uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(entries.into_iter().map(Into::into).collect())
    }

    // ---- A2A Agent Messaging (+5) ----

    /// Send a durable A2A agent message (payload is a JSON string).
    #[pyo3(signature = (tenant_id, from_agent_id, to_agent_id, message_type, payload, conversation_id=None, max_attempts=None))]
    fn send_agent_message(
        &self,
        tenant_id: String,
        from_agent_id: String,
        to_agent_id: String,
        message_type: String,
        payload: String,
        conversation_id: Option<String>,
        max_attempts: Option<u32>,
    ) -> PyResult<X402AgentMessage> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let parsed_payload = parse_json_value(&payload, "payload")?;
        let msg = commerce
            .x402()
            .send_agent_message(stateset_core::SendA2AAgentMessage {
                tenant_id,
                conversation_id: parse_optional_uuid(
                    conversation_id.as_deref(),
                    "conversation_id",
                )?,
                from_agent_id: parse_uuid_str(&from_agent_id, "from_agent_id")?,
                to_agent_id: parse_uuid_str(&to_agent_id, "to_agent_id")?,
                message_type,
                payload: parsed_payload,
                max_attempts,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(msg.into())
    }

    /// Get an A2A agent message by tenant and ID.
    fn get_agent_message(
        &self,
        tenant_id: String,
        id: String,
    ) -> PyResult<Option<X402AgentMessage>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "message_id")?;
        let msg = commerce
            .x402()
            .get_agent_message(&tenant_id, uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(msg.map(Into::into))
    }

    /// List A2A agent messages for a tenant with optional filters.
    #[pyo3(signature = (tenant_id, conversation_id=None, to_agent_id=None, from_agent_id=None, status=None, limit=None, offset=None))]
    fn list_agent_messages(
        &self,
        tenant_id: String,
        conversation_id: Option<String>,
        to_agent_id: Option<String>,
        from_agent_id: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<X402AgentMessage>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let msgs = commerce
            .x402()
            .list_agent_messages(stateset_core::A2AAgentMessageFilter {
                tenant_id,
                conversation_id: parse_optional_uuid(
                    conversation_id.as_deref(),
                    "conversation_id",
                )?,
                to_agent_id: parse_optional_uuid(to_agent_id.as_deref(), "to_agent_id")?,
                from_agent_id: parse_optional_uuid(from_agent_id.as_deref(), "from_agent_id")?,
                status: status.as_deref().map(parse_agent_message_status_py).transpose()?,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(msgs.into_iter().map(Into::into).collect())
    }

    /// Acknowledge receipt of an A2A agent message.
    fn acknowledge_agent_message(
        &self,
        tenant_id: String,
        id: String,
    ) -> PyResult<X402AgentMessage> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "message_id")?;
        let msg = commerce
            .x402()
            .acknowledge_agent_message(&tenant_id, uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(msg.into())
    }

    /// Mark an A2A agent message as failed with an error reason.
    fn fail_agent_message(
        &self,
        tenant_id: String,
        id: String,
        error: String,
    ) -> PyResult<X402AgentMessage> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "message_id")?;
        let msg = commerce
            .x402()
            .fail_agent_message(&tenant_id, uuid, &error)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(msg.into())
    }

    // ---- Agent Cards (+8) ----

    /// Update an agent card by ID.
    #[pyo3(signature = (
        id,
        name=None,
        description=None,
        supported_networks=None,
        supported_assets=None,
        a2a_skills=None,
        trust_level=None,
        endpoint_url=None,
        endpoint_protocol=None,
        merchant_id=None,
        merchant_name=None,
        business_category=None,
        max_transaction_amount=None,
        daily_volume_limit=None,
        requires_kyc=None,
        active=None,
        metadata=None,
    ))]
    fn update_agent(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        supported_networks: Option<Vec<String>>,
        supported_assets: Option<Vec<String>>,
        a2a_skills: Option<Vec<String>>,
        trust_level: Option<String>,
        endpoint_url: Option<String>,
        endpoint_protocol: Option<String>,
        merchant_id: Option<String>,
        merchant_name: Option<String>,
        business_category: Option<String>,
        max_transaction_amount: Option<u64>,
        daily_volume_limit: Option<u64>,
        requires_kyc: Option<bool>,
        active: Option<bool>,
        metadata: Option<String>,
    ) -> PyResult<X402AgentCard> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "agent_id")?;
        let parsed_networks = supported_networks
            .map(|list| list.iter().map(|s| parse_x402_network_py(s)).collect::<PyResult<Vec<_>>>())
            .transpose()?;
        let parsed_assets = supported_assets
            .map(|list| list.iter().map(|s| parse_x402_asset_py(s)).collect::<PyResult<Vec<_>>>())
            .transpose()?;
        let parsed_skills = a2a_skills
            .map(|list| list.iter().map(|s| parse_a2a_skill_py(s)).collect::<PyResult<Vec<_>>>())
            .transpose()?;
        let card = commerce
            .x402()
            .update_agent(
                uuid,
                stateset_core::UpdateAgentCard {
                    name,
                    description,
                    supported_networks: parsed_networks,
                    supported_assets: parsed_assets,
                    a2a_skills: parsed_skills,
                    trust_level: trust_level.as_deref().map(parse_trust_level_py).transpose()?,
                    endpoint_url,
                    endpoint_protocol,
                    merchant_id,
                    merchant_name,
                    business_category,
                    max_transaction_amount,
                    daily_volume_limit,
                    requires_kyc,
                    active,
                    metadata,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(card.into())
    }

    /// Delete an agent card by ID.
    fn delete_agent(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "agent_id")?;
        commerce.x402().delete_agent(uuid).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Count agent cards matching optional filters.
    #[pyo3(signature = (wallet_address=None, trust_level=None, min_trust_level=None, network=None, asset=None, skill=None, active=None, merchant_id=None, limit=None, offset=None))]
    fn count_agents(
        &self,
        wallet_address: Option<String>,
        trust_level: Option<String>,
        min_trust_level: Option<String>,
        network: Option<String>,
        asset: Option<String>,
        skill: Option<String>,
        active: Option<bool>,
        merchant_id: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<u32> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let count = commerce
            .x402()
            .count_agents(stateset_core::AgentCardFilter {
                wallet_address,
                trust_level: trust_level.as_deref().map(parse_trust_level_py).transpose()?,
                min_trust_level: min_trust_level
                    .as_deref()
                    .map(parse_trust_level_py)
                    .transpose()?,
                network: network.as_deref().map(parse_x402_network_py).transpose()?,
                asset: asset.as_deref().map(parse_x402_asset_py).transpose()?,
                skill: skill.as_deref().map(parse_a2a_skill_py).transpose()?,
                active,
                merchant_id,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Suspend an agent card with a reason.
    fn suspend_agent(&self, id: String, reason: String) -> PyResult<X402AgentCard> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "agent_id")?;
        let card = commerce
            .x402()
            .suspend_agent(uuid, &reason)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(card.into())
    }

    /// Reactivate a suspended agent card.
    fn reactivate_agent(&self, id: String) -> PyResult<X402AgentCard> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "agent_id")?;
        let card = commerce
            .x402()
            .reactivate_agent(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(card.into())
    }

    /// List all active agent cards.
    fn active_agents(&self) -> PyResult<Vec<X402AgentCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let agents =
            commerce.x402().active_agents().map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(agents.into_iter().map(Into::into).collect())
    }

    /// List agent cards at a given trust level.
    fn agents_by_trust_level(&self, level: String) -> PyResult<Vec<X402AgentCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let level = parse_trust_level_py(&level)?;
        let agents = commerce
            .x402()
            .agents_by_trust_level(level)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(agents.into_iter().map(Into::into).collect())
    }

    /// List all verified agent cards.
    fn verified_agents(&self) -> PyResult<Vec<X402AgentCard>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let agents = commerce
            .x402()
            .verified_agents()
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        Ok(agents.into_iter().map(Into::into).collect())
    }

    // ---- Convenience (+4) ----

    /// Create an x402 payment intent linked to a cart from an exact decimal string amount.
    #[pyo3(signature = (cart_id, payer_address, payee_address, amount, network=None, asset=None))]
    fn create_cart_payment(
        &self,
        cart_id: String,
        payer_address: String,
        payee_address: String,
        amount: String,
        network: Option<String>,
        asset: Option<String>,
    ) -> PyResult<X402Intent> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cart_uuid = parse_uuid_str(&cart_id, "cart_id")?;
        let dec_amount = parse_decimal_py(&amount, "amount")?;
        let parsed_network = network
            .as_deref()
            .map(parse_x402_network_py)
            .transpose()?
            .unwrap_or(stateset_core::X402Network::SetChain);
        let parsed_asset = asset
            .as_deref()
            .map(parse_x402_asset_py)
            .transpose()?
            .unwrap_or(stateset_core::X402Asset::Usdc);
        let intent = commerce
            .x402()
            .create_cart_payment(
                cart_uuid,
                &payer_address,
                &payee_address,
                dec_amount,
                parsed_network,
                parsed_asset,
            )
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_output(intent)
    }

    /// Get the active payment intent for a cart, if any.
    fn active_intent_for_cart(&self, cart_id: String) -> PyResult<Option<X402Intent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&cart_id, "cart_id")?;
        let intent = commerce
            .x402()
            .active_intent_for_cart(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        convert_optional_output(intent)
    }

    /// Check whether a payment intent is ready for settlement.
    fn is_ready_for_settlement(&self, id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        commerce
            .x402()
            .is_ready_for_settlement(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Check whether a payment intent carries a valid payer signature.
    fn has_valid_signature(&self, id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        commerce
            .x402()
            .has_valid_signature(uuid)
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }
}
