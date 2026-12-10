//! x402 Payment Protocol API.
//!
//! Split out of the former single-file binding; shares helpers and sibling
//! types through `use super::*`.

#![allow(clippy::wildcard_imports)]
// `#[napi]` free functions and their object types are reached only through
// napi's registration, which rustc cannot see from inside a private module.
#![allow(dead_code)]

use super::*;

// ============================================================================
// x402 Payment Protocol API
// ============================================================================

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreateIntentInput {
    pub payer_address: String,
    pub payee_address: String,
    pub amount: Option<i64>,
    /// Exact smallest-unit integer. Supply precisely one of amount or amountExact.
    pub amount_exact: Option<String>,
    #[napi(ts_type = "X402AssetInput")]
    pub asset: Option<String>,
    #[napi(ts_type = "X402NetworkInput")]
    pub network: Option<String>,
    #[napi(ts_type = "X402SignatureScheme")]
    pub signature_scheme: Option<String>,
    pub nonce: Option<i64>,
    pub validity_seconds: Option<i64>,
    pub resource_uri: Option<String>,
    pub resource_method: Option<String>,
    pub description: Option<String>,
    pub cart_id: Option<String>,
    pub order_id: Option<String>,
    pub invoice_id: Option<String>,
    pub merchant_id: Option<String>,
    pub idempotency_key: Option<String>,
    pub metadata: Option<String>,
}

#[napi(object)]
#[derive(Clone)]
pub struct X402SigningHashInput {
    pub payer_address: String,
    pub payee_address: String,
    pub amount: i64,
    #[napi(ts_type = "X402AssetInput")]
    pub asset: String,
    #[napi(ts_type = "X402NetworkInput")]
    pub network: String,
    pub chain_id: i64,
    pub valid_until: i64,
    pub nonce: i64,
    pub resource_uri: Option<String>,
    pub resource_method: Option<String>,
}

#[napi(object)]
#[derive(Clone)]
pub struct X402SignatureBundleInput {
    pub ml_dsa_65_signature: Buffer,
}

#[napi(object)]
#[derive(Clone)]
pub struct X402PublicKeyBundleInput {
    pub ml_dsa_65_public_key: Buffer,
}

#[napi(object)]
#[derive(Clone)]
pub struct X402SignatureBundleOutput {
    pub ml_dsa_65_signature: Buffer,
}

#[napi(object)]
#[derive(Clone)]
pub struct X402PublicKeyBundleOutput {
    pub ml_dsa_65_public_key: Buffer,
}

#[napi(object)]
#[derive(Clone)]
pub struct X402SignIntentInput {
    pub intent_id: Option<String>,
    #[napi(ts_type = "X402SignatureScheme")]
    pub signature_scheme: Option<String>,
    pub signature: String,
    pub public_key: String,
    pub signature_bundle: Option<X402SignatureBundleInput>,
    pub public_key_bundle: Option<X402PublicKeyBundleInput>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct X402IntentFilterInput {
    pub payer_address: Option<String>,
    pub payee_address: Option<String>,
    #[napi(ts_type = "X402IntentStatusInput")]
    pub status: Option<String>,
    #[napi(ts_type = "X402NetworkInput")]
    pub network: Option<String>,
    #[napi(ts_type = "X402AssetInput")]
    pub asset: Option<String>,
    pub order_id: Option<String>,
    pub batch_id: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Clone)]
pub struct X402IntentOutput {
    pub id: String,
    pub version: String,
    #[napi(ts_type = "X402IntentStatus")]
    pub status: String,
    pub payer_address: String,
    pub payee_address: String,
    pub amount: i64,
    pub amount_exact: String,
    /// @deprecated Use the `amountDecimalExact` twin; float money will be removed in 2.0.
    pub amount_decimal: f64,
    /// Exact base-10 amount decimal, straight from the engine's `Decimal`. Prefer this field for money.
    pub amount_decimal_exact: String,
    #[napi(ts_type = "X402Asset")]
    pub asset: String,
    #[napi(ts_type = "X402Network")]
    pub network: String,
    pub chain_id: i64,
    pub token_address: Option<String>,
    pub created_at_unix: i64,
    pub valid_until: i64,
    pub nonce: i64,
    pub idempotency_key: Option<String>,
    pub resource_uri: Option<String>,
    pub resource_method: Option<String>,
    pub description: Option<String>,
    pub cart_id: Option<String>,
    pub order_id: Option<String>,
    pub invoice_id: Option<String>,
    pub merchant_id: Option<String>,
    pub signing_hash: Option<String>,
    #[napi(ts_type = "X402SignatureScheme")]
    pub payer_signature_scheme: Option<String>,
    pub payer_signature: Option<String>,
    pub payer_public_key: Option<String>,
    pub payer_signature_bundle: Option<X402SignatureBundleOutput>,
    pub payer_public_key_bundle: Option<X402PublicKeyBundleOutput>,
    pub sequence_number: Option<i64>,
    pub sequenced_at: Option<String>,
    pub batch_id: Option<String>,
    pub batch_merkle_root: Option<String>,
    pub inclusion_proof: Option<Vec<String>>,
    pub tx_hash: Option<String>,
    pub block_number: Option<i64>,
    pub gas_used: Option<i64>,
    pub settled_at: Option<String>,
    pub metadata: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl TryFrom<stateset_core::X402PaymentIntent> for X402IntentOutput {
    type Error = Error;

    fn try_from(intent: stateset_core::X402PaymentIntent) -> Result<Self> {
        let (amount_decimal, amount_decimal_exact) =
            money_pair(intent.amount_decimal, "x402 intent amount")?;
        Ok(Self {
            id: intent.id.to_string(),
            version: intent.version,
            status: intent.status.to_string(),
            payer_address: intent.payer_address,
            payee_address: intent.payee_address,
            amount: intent.amount as i64,
            amount_exact: intent.amount.to_string(),
            amount_decimal,
            amount_decimal_exact,
            asset: intent.asset.to_string().to_lowercase(),
            network: intent.network.to_string(),
            chain_id: intent.chain_id as i64,
            token_address: intent.token_address,
            created_at_unix: intent.created_at_unix as i64,
            valid_until: intent.valid_until as i64,
            nonce: intent.nonce as i64,
            idempotency_key: intent.idempotency_key,
            resource_uri: intent.resource_uri,
            resource_method: intent.resource_method,
            description: intent.description,
            cart_id: intent.cart_id.map(|id| id.to_string()),
            order_id: intent.order_id.map(|id| id.to_string()),
            invoice_id: intent.invoice_id.map(|id| id.to_string()),
            merchant_id: intent.merchant_id,
            signing_hash: intent.signing_hash,
            payer_signature_scheme: intent.payer_signature_scheme.map(|scheme| scheme.to_string()),
            payer_signature: intent.payer_signature,
            payer_public_key: intent.payer_public_key,
            payer_signature_bundle: intent.payer_signature_bundle.map(|bundle| {
                X402SignatureBundleOutput {
                    ml_dsa_65_signature: Buffer::from(bundle.ml_dsa_65_signature.as_slice()),
                }
            }),
            payer_public_key_bundle: intent.payer_public_key_bundle.map(|bundle| {
                X402PublicKeyBundleOutput {
                    ml_dsa_65_public_key: Buffer::from(bundle.ml_dsa_65_public_key.as_slice()),
                }
            }),
            sequence_number: intent.sequence_number.map(|n| n as i64),
            sequenced_at: intent.sequenced_at.map(|d| d.to_rfc3339()),
            batch_id: intent.batch_id.map(|id| id.to_string()),
            batch_merkle_root: intent.batch_merkle_root,
            inclusion_proof: intent.inclusion_proof,
            tx_hash: intent.tx_hash,
            block_number: intent.block_number.map(|n| n as i64),
            gas_used: intent.gas_used.map(|n| n as i64),
            settled_at: intent.settled_at.map(|d| d.to_rfc3339()),
            metadata: intent.metadata,
            created_at: intent.created_at.to_rfc3339(),
            updated_at: intent.updated_at.to_rfc3339(),
        })
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402AgentCardInput {
    pub name: String,
    pub description: Option<String>,
    pub wallet_address: String,
    pub public_key: String,
    #[napi(ts_type = "X402NetworkInput[]")]
    pub supported_networks: Option<Vec<String>>,
    #[napi(ts_type = "X402AssetInput[]")]
    pub supported_assets: Option<Vec<String>>,
    #[napi(ts_type = "X402A2ASkillInput[]")]
    pub a2a_skills: Option<Vec<String>>,
    #[napi(ts_type = "X402TrustLevelInput")]
    pub trust_level: Option<String>,
    pub endpoint_url: Option<String>,
    pub endpoint_protocol: Option<String>,
    pub merchant_id: Option<String>,
    pub merchant_name: Option<String>,
    pub business_category: Option<String>,
    pub max_transaction_amount: Option<i64>,
    pub daily_volume_limit: Option<i64>,
    pub requires_kyc: Option<bool>,
    pub metadata: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct X402AgentCardFilterInput {
    pub wallet_address: Option<String>,
    #[napi(ts_type = "X402TrustLevelInput")]
    pub trust_level: Option<String>,
    #[napi(ts_type = "X402TrustLevelInput")]
    pub min_trust_level: Option<String>,
    #[napi(ts_type = "X402NetworkInput")]
    pub network: Option<String>,
    #[napi(ts_type = "X402AssetInput")]
    pub asset: Option<String>,
    #[napi(ts_type = "X402A2ASkillInput")]
    pub skill: Option<String>,
    pub active: Option<bool>,
    pub merchant_id: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402AgentCardOutput {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub wallet_address: String,
    pub public_key: String,
    #[napi(ts_type = "X402Network[]")]
    pub supported_networks: Vec<String>,
    #[napi(ts_type = "X402Asset[]")]
    pub supported_assets: Vec<String>,
    #[napi(ts_type = "X402A2ASkill[]")]
    pub a2a_skills: Vec<String>,
    #[napi(ts_type = "X402TrustLevel")]
    pub trust_level: String,
    pub verified_at: Option<String>,
    pub verification_method: Option<String>,
    pub endpoint_url: Option<String>,
    pub endpoint_protocol: Option<String>,
    pub merchant_id: Option<String>,
    pub merchant_name: Option<String>,
    pub business_category: Option<String>,
    pub max_transaction_amount: Option<i64>,
    pub daily_volume_limit: Option<i64>,
    pub requires_kyc: bool,
    pub active: bool,
    pub suspended_at: Option<String>,
    pub suspension_reason: Option<String>,
    pub metadata: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::AgentCard> for X402AgentCardOutput {
    fn from(card: stateset_core::AgentCard) -> Self {
        Self {
            id: card.id.to_string(),
            name: card.name,
            description: card.description,
            wallet_address: card.wallet_address,
            public_key: card.public_key,
            supported_networks: card
                .supported_networks
                .into_iter()
                .map(|n| n.to_string())
                .collect(),
            supported_assets: card
                .supported_assets
                .into_iter()
                .map(|a| a.to_string().to_lowercase())
                .collect(),
            a2a_skills: card.a2a_skills.into_iter().map(|s| s.to_string()).collect(),
            trust_level: card.trust_level.to_string(),
            verified_at: card.verified_at.map(|d| d.to_rfc3339()),
            verification_method: card.verification_method,
            endpoint_url: card.endpoint_url,
            endpoint_protocol: card.endpoint_protocol,
            merchant_id: card.merchant_id,
            merchant_name: card.merchant_name,
            business_category: card.business_category,
            max_transaction_amount: card.max_transaction_amount.map(|v| v as i64),
            daily_volume_limit: card.daily_volume_limit.map(|v| v as i64),
            requires_kyc: card.requires_kyc,
            active: card.active,
            suspended_at: card.suspended_at.map(|d| d.to_rfc3339()),
            suspension_reason: card.suspension_reason,
            metadata: card.metadata,
            created_at: card.created_at.to_rfc3339(),
            updated_at: card.updated_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreditBalanceInput {
    pub payer_address: String,
    #[napi(ts_type = "X402AssetInput")]
    pub asset: Option<String>,
    #[napi(ts_type = "X402NetworkInput")]
    pub network: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreditAdjustmentInput {
    pub payer_address: String,
    #[napi(ts_type = "X402AssetInput")]
    pub asset: Option<String>,
    #[napi(ts_type = "X402NetworkInput")]
    pub network: Option<String>,
    pub amount: Option<i64>,
    /// Exact smallest-unit integer. Supply precisely one of amount or amountExact.
    pub amount_exact: Option<String>,
    pub reason: Option<String>,
    pub reference_id: Option<String>,
    pub metadata: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct X402CreditTransactionFilterInput {
    pub payer_address: Option<String>,
    #[napi(ts_type = "X402AssetInput")]
    pub asset: Option<String>,
    #[napi(ts_type = "X402NetworkInput")]
    pub network: Option<String>,
    #[napi(ts_type = "X402CreditDirectionInput")]
    pub direction: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreditAccountOutput {
    pub id: String,
    pub payer_address: String,
    #[napi(ts_type = "X402Asset")]
    pub asset: String,
    #[napi(ts_type = "X402Network")]
    pub network: String,
    pub balance: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::X402CreditAccount> for X402CreditAccountOutput {
    fn from(account: stateset_core::X402CreditAccount) -> Self {
        Self {
            id: account.id.to_string(),
            payer_address: account.payer_address,
            asset: account.asset.to_string().to_lowercase(),
            network: account.network.to_string(),
            balance: account.balance as i64,
            created_at: account.created_at.to_rfc3339(),
            updated_at: account.updated_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreditTransactionOutput {
    pub id: String,
    pub account_id: String,
    pub payer_address: String,
    #[napi(ts_type = "X402Asset")]
    pub asset: String,
    #[napi(ts_type = "X402Network")]
    pub network: String,
    #[napi(ts_type = "X402CreditDirection")]
    pub direction: String,
    pub amount: i64,
    pub amount_exact: String,
    pub balance_after: i64,
    pub balance_after_exact: String,
    pub reason: Option<String>,
    pub reference_id: Option<String>,
    pub metadata: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::X402CreditTransaction> for X402CreditTransactionOutput {
    fn from(txn: stateset_core::X402CreditTransaction) -> Self {
        Self {
            id: txn.id.to_string(),
            account_id: txn.account_id.to_string(),
            payer_address: txn.payer_address,
            asset: txn.asset.to_string().to_lowercase(),
            network: txn.network.to_string(),
            direction: txn.direction.to_string(),
            amount: txn.amount as i64,
            amount_exact: txn.amount.to_string(),
            balance_after: txn.balance_after as i64,
            balance_after_exact: txn.balance_after.to_string(),
            reason: txn.reason,
            reference_id: txn.reference_id,
            metadata: txn.metadata,
            created_at: txn.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402BatchInclusionInput {
    pub merkle_root: String,
    pub inclusion_proof: Vec<String>,
    pub leaf_index: u32,
    pub total_leaves: u32,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402QuotedItemInput {
    pub line_number: u32,
    pub sku: Option<String>,
    pub name: String,
    pub quantity: i32,
    pub unit_price: String,
    pub total: String,
    pub availability: Option<String>,
    pub lead_time_days: Option<i32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402QuotedItemOutput {
    pub line_number: u32,
    pub sku: Option<String>,
    pub name: String,
    pub quantity: i32,
    pub unit_price: String,
    pub total: String,
    pub availability: String,
    pub lead_time_days: Option<i32>,
}

impl From<stateset_core::QuotedItem> for X402QuotedItemOutput {
    fn from(item: stateset_core::QuotedItem) -> Self {
        Self {
            line_number: item.line_number,
            sku: item.sku,
            name: item.name,
            quantity: item.quantity,
            unit_price: item.unit_price.to_string(),
            total: item.total.to_string(),
            availability: item_availability_str(item.availability).to_string(),
            lead_time_days: item.lead_time_days,
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreateQuoteInput {
    pub buyer_agent_id: String,
    pub seller_agent_id: String,
    pub items: Vec<X402QuotedItemInput>,
    pub subtotal: String,
    pub tax_amount: Option<String>,
    pub shipping_amount: Option<String>,
    pub discount_amount: Option<String>,
    pub total: String,
    pub currency: Option<String>,
    #[napi(ts_type = "X402NetworkInput")]
    pub payment_network: Option<String>,
    #[napi(ts_type = "X402AssetInput")]
    pub payment_asset: Option<String>,
    pub shipping_address: Option<CartAddressInput>,
    /// RFC 3339 timestamp.
    pub valid_until: String,
    pub notes: Option<String>,
    pub metadata: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct X402QuoteFilterInput {
    pub buyer_agent_id: Option<String>,
    pub seller_agent_id: Option<String>,
    pub status: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402QuoteOutput {
    pub id: String,
    pub quote_number: String,
    pub status: String,
    pub buyer_agent_id: String,
    pub seller_agent_id: String,
    pub items: Vec<X402QuotedItemOutput>,
    pub subtotal: String,
    pub tax_amount: String,
    pub shipping_amount: String,
    pub discount_amount: String,
    pub total: String,
    pub currency: String,
    #[napi(ts_type = "X402Network")]
    pub payment_network: Option<String>,
    #[napi(ts_type = "X402Asset")]
    pub payment_asset: Option<String>,
    pub shipping_address: Option<CartAddressOutput>,
    pub valid_until: String,
    pub purchase_id: Option<String>,
    pub payment_intent_id: Option<String>,
    pub notes: Option<String>,
    pub metadata: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::SkillQuote> for X402QuoteOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreatePurchaseInput {
    pub buyer_agent_id: String,
    pub seller_agent_id: String,
    pub quote_id: Option<String>,
    pub payment_intent_id: Option<String>,
    pub items: Vec<X402QuotedItemInput>,
    pub total: String,
    pub currency: Option<String>,
    pub fulfillment_type: Option<String>,
    pub notes: Option<String>,
    pub metadata: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct X402PurchaseFilterInput {
    pub buyer_agent_id: Option<String>,
    pub seller_agent_id: Option<String>,
    pub status: Option<String>,
    pub order_id: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402PurchaseOutput {
    pub id: String,
    pub purchase_number: String,
    pub status: String,
    pub buyer_agent_id: String,
    pub seller_agent_id: String,
    pub quote_id: Option<String>,
    pub cart_id: Option<String>,
    pub order_id: Option<String>,
    pub payment_intent_id: Option<String>,
    pub items: Vec<X402QuotedItemOutput>,
    pub total: String,
    pub currency: String,
    pub fulfillment_type: Option<String>,
    pub tracking_info: Option<String>,
    pub delivered_at: Option<String>,
    pub delivery_confirmed_at: Option<String>,
    pub delivery_confirmation_signature: Option<String>,
    pub buyer_rating: Option<u32>,
    pub buyer_feedback: Option<String>,
    pub seller_rating: Option<u32>,
    pub seller_feedback: Option<String>,
    pub notes: Option<String>,
    pub metadata: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::A2APurchase> for X402PurchaseOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402AdjustCreditBalanceInput {
    pub payer_address: String,
    #[napi(ts_type = "X402AssetInput")]
    pub asset: Option<String>,
    #[napi(ts_type = "X402NetworkInput")]
    pub network: Option<String>,
    #[napi(ts_type = "X402CreditDirectionInput")]
    pub direction: String,
    pub amount: i64,
    pub reason: Option<String>,
    pub reference_id: Option<String>,
    pub metadata: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreateCreditTermsInput {
    pub tenant_id: String,
    pub creditor_agent_id: String,
    pub debtor_agent_id: String,
    pub credit_limit: String,
    pub currency: Option<String>,
    pub payment_terms: Option<String>,
    pub min_trust_tier: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct X402CreditTermsFilterInput {
    pub tenant_id: String,
    pub creditor_agent_id: Option<String>,
    pub debtor_agent_id: Option<String>,
    pub status: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreditMovementInput {
    pub tenant_id: String,
    pub terms_id: String,
    pub amount: String,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreditTermsOutput {
    pub id: String,
    pub tenant_id: String,
    pub creditor_agent_id: String,
    pub debtor_agent_id: String,
    pub credit_limit: String,
    pub outstanding_balance: String,
    pub available_credit: String,
    pub currency: String,
    pub payment_terms: String,
    pub status: String,
    pub min_trust_tier: String,
    pub created_at: String,
    pub updated_at: String,
}

impl From<stateset_core::A2ACreditTerms> for X402CreditTermsOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreditEntryOutput {
    pub id: String,
    pub terms_id: String,
    pub tenant_id: String,
    pub entry_type: String,
    pub amount: String,
    pub balance_after: String,
    pub reference_id: Option<String>,
    pub notes: Option<String>,
    pub due_date: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::A2ACreditEntry> for X402CreditEntryOutput {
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

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreditTermsMovementOutput {
    pub terms: X402CreditTermsOutput,
    pub entry: X402CreditEntryOutput,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402SendAgentMessageInput {
    pub tenant_id: String,
    pub conversation_id: Option<String>,
    pub from_agent_id: String,
    pub to_agent_id: String,
    pub message_type: String,
    /// JSON-encoded payload.
    pub payload: String,
    pub max_attempts: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct X402AgentMessageFilterInput {
    pub tenant_id: String,
    pub conversation_id: Option<String>,
    pub to_agent_id: Option<String>,
    pub from_agent_id: Option<String>,
    pub status: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402AgentMessageOutput {
    pub id: String,
    pub tenant_id: String,
    pub conversation_id: String,
    pub from_agent_id: String,
    pub to_agent_id: String,
    pub message_type: String,
    /// JSON-encoded payload.
    pub payload: String,
    pub status: String,
    pub sequence_number: i64,
    pub attempts: u32,
    pub max_attempts: u32,
    pub next_retry_at: Option<String>,
    pub acknowledged_at: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
}

impl From<stateset_core::A2AAgentMessage> for X402AgentMessageOutput {
    fn from(m: stateset_core::A2AAgentMessage) -> Self {
        Self {
            id: m.id.to_string(),
            tenant_id: m.tenant_id,
            conversation_id: m.conversation_id.to_string(),
            from_agent_id: m.from_agent_id.to_string(),
            to_agent_id: m.to_agent_id.to_string(),
            message_type: m.message_type,
            payload: serde_json::to_string(&m.payload).unwrap_or_else(|_| "null".to_string()),
            status: m.status.to_string(),
            sequence_number: m.sequence_number as i64,
            attempts: m.attempts,
            max_attempts: m.max_attempts,
            next_retry_at: m.next_retry_at.map(|dt| dt.to_rfc3339()),
            acknowledged_at: m.acknowledged_at.map(|dt| dt.to_rfc3339()),
            error: m.error,
            created_at: m.created_at.to_rfc3339(),
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct X402UpdateAgentCardInput {
    pub name: Option<String>,
    pub description: Option<String>,
    #[napi(ts_type = "X402NetworkInput[]")]
    pub supported_networks: Option<Vec<String>>,
    #[napi(ts_type = "X402AssetInput[]")]
    pub supported_assets: Option<Vec<String>>,
    #[napi(ts_type = "X402A2ASkillInput[]")]
    pub a2a_skills: Option<Vec<String>>,
    #[napi(ts_type = "X402TrustLevelInput")]
    pub trust_level: Option<String>,
    pub endpoint_url: Option<String>,
    pub endpoint_protocol: Option<String>,
    pub merchant_id: Option<String>,
    pub merchant_name: Option<String>,
    pub business_category: Option<String>,
    pub max_transaction_amount: Option<i64>,
    pub daily_volume_limit: Option<i64>,
    pub requires_kyc: Option<bool>,
    pub active: Option<bool>,
    pub metadata: Option<String>,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct X402CreateCartPaymentInput {
    pub cart_id: String,
    pub payer_address: String,
    pub payee_address: String,
    pub amount: String,
    #[napi(ts_type = "X402NetworkInput")]
    pub network: Option<String>,
    #[napi(ts_type = "X402AssetInput")]
    pub asset: Option<String>,
}

fn parse_quote_status(s: &str) -> Result<stateset_core::QuoteStatus> {
    s.parse::<stateset_core::QuoteStatus>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid quote status", e))
}

fn parse_purchase_status(s: &str) -> Result<stateset_core::PurchaseStatus> {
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

fn parse_item_availability(s: &str) -> Result<stateset_core::ItemAvailability> {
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

fn item_availability_str(v: stateset_core::ItemAvailability) -> &'static str {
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

fn parse_credit_payment_terms(s: &str) -> Result<stateset_core::A2ACreditPaymentTerms> {
    s.parse::<stateset_core::A2ACreditPaymentTerms>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid credit payment terms", e))
}

fn parse_credit_terms_status(s: &str) -> Result<stateset_core::A2ACreditTermsStatus> {
    s.parse::<stateset_core::A2ACreditTermsStatus>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid credit terms status", e))
}

fn parse_agent_message_status(s: &str) -> Result<stateset_core::A2AAgentMessageStatus> {
    s.parse::<stateset_core::A2AAgentMessageStatus>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid agent message status", e))
}

fn parse_rfc3339_required(s: &str, field: &str) -> Result<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .map_err(|e| coded(ErrCode::Validation, format!("Invalid {field} timestamp '{s}': {e}")))
}

fn parse_quoted_items(items: Vec<X402QuotedItemInput>) -> Result<Vec<stateset_core::QuotedItem>> {
    items
        .into_iter()
        .map(|item| {
            Ok(stateset_core::QuotedItem {
                line_number: item.line_number,
                sku: item.sku,
                name: item.name,
                quantity: item.quantity,
                unit_price: parse_decimal_str(&item.unit_price, "unit_price")?,
                total: parse_decimal_str(&item.total, "total")?,
                availability: item
                    .availability
                    .as_deref()
                    .map(parse_item_availability)
                    .transpose()?
                    .unwrap_or_default(),
                lead_time_days: item.lead_time_days,
            })
        })
        .collect()
}

fn build_intent_filter(
    filter: Option<X402IntentFilterInput>,
) -> Result<stateset_core::X402PaymentIntentFilter> {
    let filter = filter.unwrap_or_default();
    Ok(stateset_core::X402PaymentIntentFilter {
        payer_address: filter.payer_address,
        payee_address: filter.payee_address,
        status: filter.status.as_deref().map(parse_x402_status).transpose()?,
        network: filter.network.as_deref().map(parse_x402_network).transpose()?,
        asset: filter.asset.as_deref().map(parse_x402_asset).transpose()?,
        order_id: parse_uuid_opt(filter.order_id)?,
        batch_id: parse_uuid_opt(filter.batch_id)?,
        from_date: parse_optional_datetime(filter.from_date, "from_date")?,
        to_date: parse_optional_datetime(filter.to_date, "to_date")?,
        limit: filter.limit,
        offset: filter.offset,
    })
}

fn build_quote_filter(
    filter: Option<X402QuoteFilterInput>,
) -> Result<stateset_core::SkillQuoteFilter> {
    let filter = filter.unwrap_or_default();
    Ok(stateset_core::SkillQuoteFilter {
        buyer_agent_id: parse_uuid_opt(filter.buyer_agent_id)?,
        seller_agent_id: parse_uuid_opt(filter.seller_agent_id)?,
        status: filter.status.as_deref().map(parse_quote_status).transpose()?,
        from_date: parse_optional_datetime(filter.from_date, "from_date")?,
        to_date: parse_optional_datetime(filter.to_date, "to_date")?,
        limit: filter.limit,
        offset: filter.offset,
    })
}

fn build_purchase_filter(
    filter: Option<X402PurchaseFilterInput>,
) -> Result<stateset_core::A2APurchaseFilter> {
    let filter = filter.unwrap_or_default();
    Ok(stateset_core::A2APurchaseFilter {
        buyer_agent_id: parse_uuid_opt(filter.buyer_agent_id)?,
        seller_agent_id: parse_uuid_opt(filter.seller_agent_id)?,
        status: filter.status.as_deref().map(parse_purchase_status).transpose()?,
        order_id: parse_uuid_opt(filter.order_id)?,
        from_date: parse_optional_datetime(filter.from_date, "from_date")?,
        to_date: parse_optional_datetime(filter.to_date, "to_date")?,
        limit: filter.limit,
        offset: filter.offset,
    })
}

fn build_agent_card_filter(
    filter: Option<X402AgentCardFilterInput>,
) -> Result<stateset_core::AgentCardFilter> {
    let filter = filter.unwrap_or_default();
    Ok(stateset_core::AgentCardFilter {
        wallet_address: filter.wallet_address,
        trust_level: filter.trust_level.as_deref().map(parse_trust_level).transpose()?,
        min_trust_level: filter.min_trust_level.as_deref().map(parse_trust_level).transpose()?,
        network: filter.network.as_deref().map(parse_x402_network).transpose()?,
        asset: filter.asset.as_deref().map(parse_x402_asset).transpose()?,
        skill: filter.skill.as_deref().map(parse_a2a_skill).transpose()?,
        active: filter.active,
        merchant_id: filter.merchant_id,
        limit: filter.limit,
        offset: filter.offset,
    })
}

pub(crate) fn parse_x402_asset(s: &str) -> Result<stateset_core::X402Asset> {
    s.parse::<stateset_core::X402Asset>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid x402 asset", e))
}

pub(crate) fn parse_x402_network(s: &str) -> Result<stateset_core::X402Network> {
    s.parse::<stateset_core::X402Network>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid x402 network", e))
}

pub(crate) fn parse_x402_status(s: &str) -> Result<stateset_core::X402IntentStatus> {
    s.parse::<stateset_core::X402IntentStatus>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid x402 status", e))
}

pub(crate) fn parse_x402_signature_scheme(s: &str) -> Result<stateset_core::X402SignatureScheme> {
    s.parse::<stateset_core::X402SignatureScheme>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid x402 signature scheme", e))
}

pub(crate) fn parse_trust_level(s: &str) -> Result<stateset_core::TrustLevel> {
    s.parse::<stateset_core::TrustLevel>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid trust level", e))
}

pub(crate) fn parse_a2a_skill(s: &str) -> Result<stateset_core::A2ASkill> {
    s.parse::<stateset_core::A2ASkill>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid A2A skill", e))
}

pub(crate) fn parse_credit_direction(s: &str) -> Result<stateset_core::X402CreditDirection> {
    s.parse::<stateset_core::X402CreditDirection>()
        .map_err(|e| wrap(ErrCode::Validation, "Invalid credit direction", e))
}

pub(crate) fn parse_uuid_opt(value: Option<String>) -> Result<Option<uuid::Uuid>> {
    match value {
        Some(id) => Ok(Some(id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?)),
        None => Ok(None),
    }
}

fn exact_unit_amount(amount: Option<i64>, exact: Option<&str>) -> Result<u64> {
    match (amount, exact) {
        (Some(value), None) => parse_amount(value),
        (None, Some(value)) if !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()) => {
            let units = value.parse::<i64>().map_err(|_| {
                coded(ErrCode::Validation, "Amount exceeds the supported integer range")
            })?;
            parse_amount(units)
        }
        _ => Err(coded(
            ErrCode::Validation,
            "Supply either amount or an exact smallest-unit amountExact",
        )),
    }
}

pub(crate) fn parse_amount(value: i64) -> Result<u64> {
    if value < 0 {
        return Err(coded(ErrCode::Validation, "Amount must be >= 0"));
    }
    Ok(value as u64)
}

pub(crate) fn parse_u64_field(field: &str, value: i64) -> Result<u64> {
    if value < 0 {
        return Err(coded(ErrCode::Validation, format!("{} must be >= 0", field)));
    }
    Ok(value as u64)
}

pub(crate) fn parse_u64_opt(field: &str, value: Option<i64>) -> Result<Option<u64>> {
    match value {
        Some(val) => Ok(Some(parse_u64_field(field, val)?)),
        None => Ok(None),
    }
}

/// Compute the sequencer-compatible x402 signing hash for a payment intent shape.
#[napi]
pub fn ves_x402_compute_signing_hash(input: X402SigningHashInput) -> Result<Buffer> {
    guard(|| {
        use sha2::{Digest, Sha256};

        let amount = parse_amount(input.amount)?;
        let chain_id = parse_u64_field("chain_id", input.chain_id)?;
        let valid_until = parse_u64_field("valid_until", input.valid_until)?;
        let nonce = parse_u64_field("nonce", input.nonce)?;
        let asset = parse_x402_asset(&input.asset)?;
        let network = parse_x402_network(&input.network)?;

        let mut hasher = Sha256::new();
        hasher.update(stateset_core::X402_DOMAIN_SEPARATOR.as_bytes());
        hasher.update(input.payer_address.as_bytes());
        hasher.update(input.payee_address.as_bytes());
        hasher.update(amount.to_be_bytes());
        hasher.update(format!("{:?}", asset).to_lowercase().as_bytes());
        hasher.update(network.to_string().as_bytes());
        hasher.update(chain_id.to_be_bytes());
        hasher.update(valid_until.to_be_bytes());
        hasher.update(nonce.to_be_bytes());

        match input.resource_uri {
            Some(uri) => {
                hasher.update([1u8]);
                hasher.update((uri.len() as u64).to_be_bytes());
                hasher.update(uri.as_bytes());
            }
            None => hasher.update([0u8]),
        }

        match input.resource_method {
            Some(method) => {
                hasher.update([1u8]);
                hasher.update((method.len() as u64).to_be_bytes());
                hasher.update(method.as_bytes());
            }
            None => hasher.update([0u8]),
        }

        let result: [u8; 32] = hasher.finalize().into();
        Ok(Buffer::from(result.as_slice()))
    })
}

#[napi]
pub struct X402 {
    pub(crate) commerce: Handle,
}

#[napi]
impl X402 {
    #[napi]
    pub async fn create_intent(&self, input: X402CreateIntentInput) -> Result<X402IntentOutput> {
        let commerce = self.commerce.get()?;
        let asset = match input.asset {
            Some(val) => parse_x402_asset(&val)?,
            None => stateset_core::X402Asset::Usdc,
        };
        let network = match input.network {
            Some(val) => parse_x402_network(&val)?,
            None => stateset_core::X402Network::SetChain,
        };
        let amount = exact_unit_amount(input.amount, input.amount_exact.as_deref())?;

        let intent = commerce
            .x402()
            .create_intent(stateset_core::CreateX402PaymentIntent {
                payer_address: input.payer_address,
                payee_address: input.payee_address,
                amount,
                asset,
                network,
                signature_scheme: input
                    .signature_scheme
                    .as_deref()
                    .map(parse_x402_signature_scheme)
                    .transpose()?,
                nonce: parse_u64_opt("nonce", input.nonce)?,
                validity_seconds: parse_u64_opt("validity_seconds", input.validity_seconds)?,
                resource_uri: input.resource_uri,
                resource_method: input.resource_method,
                description: input.description,
                cart_id: parse_uuid_opt(input.cart_id)?,
                order_id: parse_uuid_opt(input.order_id)?,
                invoice_id: parse_uuid_opt(input.invoice_id)?,
                merchant_id: input.merchant_id,
                idempotency_key: input.idempotency_key,
                metadata: input.metadata,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create x402 intent", e))?;

        convert_output(intent)
    }

    #[napi]
    pub async fn sign_intent(
        &self,
        intent_id: String,
        input: X402SignIntentInput,
    ) -> Result<X402IntentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = intent_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let signed = commerce
            .x402()
            .sign_intent(
                uuid,
                stateset_core::SignX402PaymentIntent {
                    intent_id: uuid,
                    signature_scheme: input
                        .signature_scheme
                        .as_deref()
                        .map(parse_x402_signature_scheme)
                        .transpose()?,
                    signature: input.signature,
                    public_key: input.public_key,
                    signature_bundle: input.signature_bundle.map(|bundle| {
                        stateset_core::X402SignatureBundle {
                            ml_dsa_65_signature: bundle.ml_dsa_65_signature.as_ref().to_vec(),
                            ..Default::default()
                        }
                    }),
                    public_key_bundle: input.public_key_bundle.map(|bundle| {
                        stateset_core::X402PublicKeyBundle {
                            ml_dsa_65_public_key: bundle.ml_dsa_65_public_key.as_ref().to_vec(),
                            ..Default::default()
                        }
                    }),
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to sign x402 intent", e))?;

        convert_output(signed)
    }

    #[napi]
    pub async fn get_intent(&self, id: String) -> Result<Option<X402IntentOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let intent = commerce
            .x402()
            .get_intent(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get x402 intent", e))?;
        convert_optional_output(intent)
    }

    #[napi]
    pub async fn list_intents(
        &self,
        filter: X402IntentFilterInput,
    ) -> Result<Vec<X402IntentOutput>> {
        let commerce = self.commerce.get()?;
        let intents = commerce
            .x402()
            .list_intents(stateset_core::X402PaymentIntentFilter {
                payer_address: filter.payer_address,
                payee_address: filter.payee_address,
                status: match filter.status {
                    Some(val) => Some(parse_x402_status(&val)?),
                    None => None,
                },
                network: match filter.network {
                    Some(val) => Some(parse_x402_network(&val)?),
                    None => None,
                },
                asset: match filter.asset {
                    Some(val) => Some(parse_x402_asset(&val)?),
                    None => None,
                },
                order_id: parse_uuid_opt(filter.order_id)?,
                batch_id: parse_uuid_opt(filter.batch_id)?,
                limit: filter.limit,
                offset: filter.offset,
                ..Default::default()
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list x402 intents", e))?;

        convert_outputs(intents)
    }

    #[napi]
    pub async fn mark_settled(
        &self,
        intent_id: String,
        tx_hash: String,
        block_number: i64,
    ) -> Result<X402IntentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = intent_id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let block_number = parse_u64_field("block_number", block_number)?;
        let intent = commerce
            .x402()
            .mark_settled(uuid, &tx_hash, block_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark settled", e))?;
        convert_output(intent)
    }

    #[napi]
    pub async fn get_next_nonce(&self, payer_address: String) -> Result<i64> {
        let commerce = self.commerce.get()?;
        let nonce = commerce
            .x402()
            .get_next_nonce(&payer_address)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get nonce", e))?;
        i64::try_from(nonce)
            .map_err(|_| coded(ErrCode::Validation, "Nonce too large to fit in i64"))
    }

    #[napi]
    pub async fn register_agent(&self, input: X402AgentCardInput) -> Result<X402AgentCardOutput> {
        let commerce = self.commerce.get()?;
        let supported_networks = match input.supported_networks {
            Some(list) => {
                let mut parsed = Vec::with_capacity(list.len());
                for item in list {
                    parsed.push(parse_x402_network(&item)?);
                }
                Some(parsed)
            }
            None => None,
        };
        let supported_assets = match input.supported_assets {
            Some(list) => {
                let mut parsed = Vec::with_capacity(list.len());
                for item in list {
                    parsed.push(parse_x402_asset(&item)?);
                }
                Some(parsed)
            }
            None => None,
        };
        let a2a_skills = match input.a2a_skills {
            Some(list) => {
                let mut parsed = Vec::with_capacity(list.len());
                for item in list {
                    parsed.push(parse_a2a_skill(&item)?);
                }
                Some(parsed)
            }
            None => None,
        };
        let trust_level = match input.trust_level {
            Some(val) => Some(parse_trust_level(&val)?),
            None => None,
        };
        let max_transaction_amount = match input.max_transaction_amount {
            Some(val) => Some(parse_amount(val)?),
            None => None,
        };
        let daily_volume_limit = match input.daily_volume_limit {
            Some(val) => Some(parse_amount(val)?),
            None => None,
        };

        let card = commerce
            .x402()
            .register_agent(stateset_core::CreateAgentCard {
                name: input.name,
                description: input.description,
                wallet_address: input.wallet_address,
                public_key: input.public_key,
                supported_networks,
                supported_assets,
                a2a_skills,
                trust_level,
                endpoint_url: input.endpoint_url,
                endpoint_protocol: input.endpoint_protocol,
                merchant_id: input.merchant_id,
                merchant_name: input.merchant_name,
                business_category: input.business_category,
                max_transaction_amount,
                daily_volume_limit,
                requires_kyc: input.requires_kyc,
                metadata: input.metadata,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to register agent", e))?;

        Ok(card.into())
    }

    #[napi(
        ts_args_type = "network?: X402NetworkInput, asset?: X402AssetInput, skill?: X402A2ASkillInput, trustLevel?: X402TrustLevelInput"
    )]
    pub async fn discover_agents(
        &self,
        network: Option<String>,
        asset: Option<String>,
        skill: Option<String>,
        trust_level: Option<String>,
    ) -> Result<Vec<X402AgentCardOutput>> {
        let commerce = self.commerce.get()?;
        let network = match network {
            Some(val) => Some(parse_x402_network(&val)?),
            None => None,
        };
        let asset = match asset {
            Some(val) => Some(parse_x402_asset(&val)?),
            None => None,
        };
        let skill = match skill {
            Some(val) => Some(parse_a2a_skill(&val)?),
            None => None,
        };
        let trust_level = match trust_level {
            Some(val) => Some(parse_trust_level(&val)?),
            None => None,
        };

        let agents = commerce
            .x402()
            .discover_agents(network, asset, skill, trust_level)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to discover agents", e))?;

        Ok(agents.into_iter().map(|a| a.into()).collect())
    }

    #[napi]
    pub async fn get_agent(&self, id: String) -> Result<Option<X402AgentCardOutput>> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let agent = commerce
            .x402()
            .get_agent(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get agent", e))?;
        Ok(agent.map(|a| a.into()))
    }

    #[napi]
    pub async fn get_agent_by_wallet(
        &self,
        wallet_address: String,
    ) -> Result<Option<X402AgentCardOutput>> {
        let commerce = self.commerce.get()?;
        let agent = commerce
            .x402()
            .get_agent_by_wallet(&wallet_address)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get agent", e))?;
        Ok(agent.map(|a| a.into()))
    }

    #[napi]
    pub async fn verify_agent(&self, id: String) -> Result<X402AgentCardOutput> {
        let commerce = self.commerce.get()?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| coded(ErrCode::Validation, "Invalid UUID"))?;
        let agent = commerce
            .x402()
            .verify_agent(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to verify agent", e))?;
        Ok(agent.into())
    }

    #[napi]
    pub async fn list_agents(
        &self,
        filter: X402AgentCardFilterInput,
    ) -> Result<Vec<X402AgentCardOutput>> {
        let commerce = self.commerce.get()?;
        let agents = commerce
            .x402()
            .list_agents(stateset_core::AgentCardFilter {
                wallet_address: filter.wallet_address,
                trust_level: match filter.trust_level {
                    Some(val) => Some(parse_trust_level(&val)?),
                    None => None,
                },
                min_trust_level: match filter.min_trust_level {
                    Some(val) => Some(parse_trust_level(&val)?),
                    None => None,
                },
                network: match filter.network {
                    Some(val) => Some(parse_x402_network(&val)?),
                    None => None,
                },
                asset: match filter.asset {
                    Some(val) => Some(parse_x402_asset(&val)?),
                    None => None,
                },
                skill: match filter.skill {
                    Some(val) => Some(parse_a2a_skill(&val)?),
                    None => None,
                },
                active: filter.active,
                merchant_id: filter.merchant_id,
                limit: filter.limit,
                offset: filter.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list agents", e))?;

        Ok(agents.into_iter().map(|a| a.into()).collect())
    }

    #[napi]
    pub async fn get_credit_balance(&self, input: X402CreditBalanceInput) -> Result<i64> {
        let commerce = self.commerce.get()?;
        let asset = match input.asset {
            Some(val) => parse_x402_asset(&val)?,
            None => stateset_core::X402Asset::Usdc,
        };
        let network = match input.network {
            Some(val) => parse_x402_network(&val)?,
            None => stateset_core::X402Network::SetChain,
        };
        let balance = commerce
            .x402()
            .get_credit_balance(&input.payer_address, asset, network)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get credit balance", e))?;
        Ok(balance as i64)
    }

    #[napi]
    pub async fn get_credit_account(
        &self,
        input: X402CreditBalanceInput,
    ) -> Result<Option<X402CreditAccountOutput>> {
        let commerce = self.commerce.get()?;
        let asset = match input.asset {
            Some(val) => parse_x402_asset(&val)?,
            None => stateset_core::X402Asset::Usdc,
        };
        let network = match input.network {
            Some(val) => parse_x402_network(&val)?,
            None => stateset_core::X402Network::SetChain,
        };
        let account = commerce
            .x402()
            .get_credit_account(&input.payer_address, asset, network)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get credit account", e))?;
        Ok(account.map(|a| a.into()))
    }

    #[napi]
    pub async fn credit_account(
        &self,
        input: X402CreditAdjustmentInput,
    ) -> Result<X402CreditTransactionOutput> {
        let commerce = self.commerce.get()?;
        let asset = match input.asset {
            Some(val) => parse_x402_asset(&val)?,
            None => stateset_core::X402Asset::Usdc,
        };
        let network = match input.network {
            Some(val) => parse_x402_network(&val)?,
            None => stateset_core::X402Network::SetChain,
        };
        let amount = exact_unit_amount(input.amount, input.amount_exact.as_deref())?;
        let txn = commerce
            .x402()
            .credit_account(
                &input.payer_address,
                asset,
                network,
                amount,
                input.reason,
                input.reference_id,
                input.metadata,
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to credit account", e))?;
        Ok(txn.into())
    }

    #[napi]
    pub async fn debit_account(
        &self,
        input: X402CreditAdjustmentInput,
    ) -> Result<X402CreditTransactionOutput> {
        let commerce = self.commerce.get()?;
        let asset = match input.asset {
            Some(val) => parse_x402_asset(&val)?,
            None => stateset_core::X402Asset::Usdc,
        };
        let network = match input.network {
            Some(val) => parse_x402_network(&val)?,
            None => stateset_core::X402Network::SetChain,
        };
        let amount = exact_unit_amount(input.amount, input.amount_exact.as_deref())?;
        let txn = commerce
            .x402()
            .debit_account(
                &input.payer_address,
                asset,
                network,
                amount,
                input.reason,
                input.reference_id,
                input.metadata,
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to debit account", e))?;
        Ok(txn.into())
    }

    #[napi]
    pub async fn list_credit_transactions(
        &self,
        filter: X402CreditTransactionFilterInput,
    ) -> Result<Vec<X402CreditTransactionOutput>> {
        let commerce = self.commerce.get()?;
        let transactions = commerce
            .x402()
            .list_credit_transactions(stateset_core::X402CreditTransactionFilter {
                payer_address: filter.payer_address,
                asset: match filter.asset {
                    Some(val) => Some(parse_x402_asset(&val)?),
                    None => None,
                },
                network: match filter.network {
                    Some(val) => Some(parse_x402_network(&val)?),
                    None => None,
                },
                direction: match filter.direction {
                    Some(val) => Some(parse_credit_direction(&val)?),
                    None => None,
                },
                limit: filter.limit,
                offset: filter.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list credit transactions", e))?;

        Ok(transactions.into_iter().map(|t| t.into()).collect())
    }

    // ---- Payment Intent Lifecycle & Queries (+13) ----

    /// Mark a signed payment intent as sequenced into a batch.
    #[napi]
    pub async fn mark_sequenced(
        &self,
        id: String,
        sequence_number: i64,
        batch_id: String,
    ) -> Result<X402IntentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let seq = parse_u64_field("sequence_number", sequence_number)?;
        let batch_uuid = parse_uuid_str(&batch_id, "batch_id")?;
        let intent = commerce
            .x402()
            .mark_sequenced(uuid, seq, batch_uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark intent sequenced", e))?;
        convert_output(intent)
    }

    /// Mark a payment intent as included in a Merkle batch.
    #[napi]
    pub async fn mark_batched(
        &self,
        id: String,
        inclusion: X402BatchInclusionInput,
    ) -> Result<X402IntentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let core_inclusion = stateset_core::X402BatchInclusion {
            merkle_root: inclusion.merkle_root,
            inclusion_proof: inclusion.inclusion_proof,
            leaf_index: inclusion.leaf_index,
            total_leaves: inclusion.total_leaves,
        };
        let intent = commerce
            .x402()
            .mark_batched(uuid, &core_inclusion)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark intent batched", e))?;
        convert_output(intent)
    }

    /// Mark a payment intent as failed with a reason.
    #[napi]
    pub async fn mark_failed(&self, id: String, reason: String) -> Result<X402IntentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let intent = commerce
            .x402()
            .mark_failed(uuid, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark intent failed", e))?;
        convert_output(intent)
    }

    /// Mark a payment intent as expired.
    #[napi]
    pub async fn mark_expired(&self, id: String) -> Result<X402IntentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let intent = commerce
            .x402()
            .mark_expired(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to mark intent expired", e))?;
        convert_output(intent)
    }

    /// Cancel a payment intent.
    #[napi]
    pub async fn cancel_intent(&self, id: String) -> Result<X402IntentOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        let intent = commerce
            .x402()
            .cancel_intent(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to cancel intent", e))?;
        convert_output(intent)
    }

    /// List payment intents linked to a cart.
    #[napi]
    pub async fn intents_for_cart(&self, cart_id: String) -> Result<Vec<X402IntentOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&cart_id, "cart_id")?;
        let intents = commerce
            .x402()
            .intents_for_cart(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list intents for cart", e))?;
        convert_outputs(intents)
    }

    /// List payment intents linked to an order.
    #[napi]
    pub async fn intents_for_order(&self, order_id: String) -> Result<Vec<X402IntentOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&order_id, "order_id")?;
        let intents = commerce
            .x402()
            .intents_for_order(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list intents for order", e))?;
        convert_outputs(intents)
    }

    /// Count payment intents matching an optional filter.
    #[napi]
    pub async fn count_intents(&self, filter: Option<X402IntentFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter = build_intent_filter(filter)?;
        let count = commerce
            .x402()
            .count_intents(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count intents", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Expire stale payment intents past their `valid_until` deadline.
    #[napi]
    pub async fn expire_stale_intents(&self) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let count = commerce
            .x402()
            .expire_stale_intents()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to expire stale intents", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// List payment intents with a specific status.
    #[napi(ts_args_type = "status: X402IntentStatusInput")]
    pub async fn intents_by_status(&self, status: String) -> Result<Vec<X402IntentOutput>> {
        let commerce = self.commerce.get()?;
        let status = parse_x402_status(&status)?;
        let intents = commerce
            .x402()
            .intents_by_status(status)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list intents by status", e))?;
        convert_outputs(intents)
    }

    /// List pending (created) payment intents.
    #[napi]
    pub async fn pending_intents(&self) -> Result<Vec<X402IntentOutput>> {
        let commerce = self.commerce.get()?;
        let intents = commerce
            .x402()
            .pending_intents()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list pending intents", e))?;
        convert_outputs(intents)
    }

    /// List signed payment intents awaiting sequencing/settlement.
    #[napi]
    pub async fn signed_intents(&self) -> Result<Vec<X402IntentOutput>> {
        let commerce = self.commerce.get()?;
        let intents = commerce
            .x402()
            .signed_intents()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list signed intents", e))?;
        convert_outputs(intents)
    }

    /// List settled payment intents.
    #[napi]
    pub async fn settled_intents(&self) -> Result<Vec<X402IntentOutput>> {
        let commerce = self.commerce.get()?;
        let intents = commerce
            .x402()
            .settled_intents()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list settled intents", e))?;
        convert_outputs(intents)
    }

    // ---- A2A Quotes & Purchases (+14) ----

    /// Create an A2A skill quote between buyer and seller agents.
    #[napi]
    pub async fn create_quote(&self, input: X402CreateQuoteInput) -> Result<X402QuoteOutput> {
        let commerce = self.commerce.get()?;
        let quote = commerce
            .x402()
            .create_quote(stateset_core::CreateA2AQuote {
                buyer_agent_id: parse_uuid_str(&input.buyer_agent_id, "buyer_agent_id")?,
                seller_agent_id: parse_uuid_str(&input.seller_agent_id, "seller_agent_id")?,
                items: parse_quoted_items(input.items)?,
                subtotal: parse_decimal_str(&input.subtotal, "subtotal")?,
                tax_amount: parse_optional_decimal_str(input.tax_amount, "tax_amount")?,
                shipping_amount: parse_optional_decimal_str(
                    input.shipping_amount,
                    "shipping_amount",
                )?,
                discount_amount: parse_optional_decimal_str(
                    input.discount_amount,
                    "discount_amount",
                )?,
                total: parse_decimal_str(&input.total, "total")?,
                currency: parse_optional_currency(input.currency)?,
                payment_network: input
                    .payment_network
                    .as_deref()
                    .map(parse_x402_network)
                    .transpose()?,
                payment_asset: input.payment_asset.as_deref().map(parse_x402_asset).transpose()?,
                shipping_address: input.shipping_address.map(input_to_cart_address),
                valid_until: parse_rfc3339_required(&input.valid_until, "valid_until")?,
                notes: input.notes,
                metadata: input.metadata,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create A2A quote", e))?;
        Ok(quote.into())
    }

    /// Get an A2A quote by ID.
    #[napi]
    pub async fn get_quote(&self, id: String) -> Result<Option<X402QuoteOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "quote_id")?;
        let quote = commerce
            .x402()
            .get_quote(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get A2A quote", e))?;
        Ok(quote.map(Into::into))
    }

    /// Get an A2A quote by quote number.
    #[napi]
    pub async fn get_quote_by_number(
        &self,
        quote_number: String,
    ) -> Result<Option<X402QuoteOutput>> {
        let commerce = self.commerce.get()?;
        let quote = commerce
            .x402()
            .get_quote_by_number(&quote_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get A2A quote by number", e))?;
        Ok(quote.map(Into::into))
    }

    /// Update the status of an A2A quote.
    #[napi]
    pub async fn update_quote_status(&self, id: String, status: String) -> Result<X402QuoteOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "quote_id")?;
        let status = parse_quote_status(&status)?;
        let quote = commerce
            .x402()
            .update_quote_status(uuid, status)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update A2A quote status", e))?;
        Ok(quote.into())
    }

    /// List A2A quotes matching an optional filter.
    #[napi]
    pub async fn list_quotes(
        &self,
        filter: Option<X402QuoteFilterInput>,
    ) -> Result<Vec<X402QuoteOutput>> {
        let commerce = self.commerce.get()?;
        let filter = build_quote_filter(filter)?;
        let quotes = commerce
            .x402()
            .list_quotes(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list A2A quotes", e))?;
        Ok(quotes.into_iter().map(Into::into).collect())
    }

    /// Count A2A quotes matching an optional filter.
    #[napi]
    pub async fn count_quotes(&self, filter: Option<X402QuoteFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter = build_quote_filter(filter)?;
        let count = commerce
            .x402()
            .count_quotes(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count A2A quotes", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Create an A2A purchase between buyer and seller agents.
    #[napi]
    pub async fn create_purchase(
        &self,
        input: X402CreatePurchaseInput,
    ) -> Result<X402PurchaseOutput> {
        let commerce = self.commerce.get()?;
        let purchase = commerce
            .x402()
            .create_purchase(stateset_core::CreateA2APurchase {
                buyer_agent_id: parse_uuid_str(&input.buyer_agent_id, "buyer_agent_id")?,
                seller_agent_id: parse_uuid_str(&input.seller_agent_id, "seller_agent_id")?,
                quote_id: parse_uuid_opt(input.quote_id)?,
                payment_intent_id: parse_uuid_opt(input.payment_intent_id)?,
                items: parse_quoted_items(input.items)?,
                total: parse_decimal_str(&input.total, "total")?,
                currency: parse_optional_currency(input.currency)?,
                fulfillment_type: input.fulfillment_type,
                notes: input.notes,
                metadata: input.metadata,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create A2A purchase", e))?;
        Ok(purchase.into())
    }

    /// Get an A2A purchase by ID.
    #[napi]
    pub async fn get_purchase(&self, id: String) -> Result<Option<X402PurchaseOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "purchase_id")?;
        let purchase = commerce
            .x402()
            .get_purchase(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get A2A purchase", e))?;
        Ok(purchase.map(Into::into))
    }

    /// Get an A2A purchase by purchase number.
    #[napi]
    pub async fn get_purchase_by_number(
        &self,
        purchase_number: String,
    ) -> Result<Option<X402PurchaseOutput>> {
        let commerce = self.commerce.get()?;
        let purchase = commerce
            .x402()
            .get_purchase_by_number(&purchase_number)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get A2A purchase by number", e))?;
        Ok(purchase.map(Into::into))
    }

    /// Update the status of an A2A purchase.
    #[napi]
    pub async fn update_purchase_status(
        &self,
        id: String,
        status: String,
    ) -> Result<X402PurchaseOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "purchase_id")?;
        let status = parse_purchase_status(&status)?;
        let purchase = commerce
            .x402()
            .update_purchase_status(uuid, status)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update A2A purchase status", e))?;
        Ok(purchase.into())
    }

    /// Link an A2A purchase to a commerce order.
    #[napi]
    pub async fn link_purchase_to_order(
        &self,
        purchase_id: String,
        order_id: String,
    ) -> Result<X402PurchaseOutput> {
        let commerce = self.commerce.get()?;
        let p_uuid = parse_uuid_str(&purchase_id, "purchase_id")?;
        let o_uuid = parse_uuid_str(&order_id, "order_id")?;
        let purchase = commerce
            .x402()
            .link_purchase_to_order(p_uuid, o_uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to link purchase to order", e))?;
        Ok(purchase.into())
    }

    /// Confirm delivery of an A2A purchase with buyer signature and optional rating/feedback.
    #[napi]
    pub async fn confirm_delivery(
        &self,
        purchase_id: String,
        signature: String,
        rating: Option<u32>,
        feedback: Option<String>,
    ) -> Result<X402PurchaseOutput> {
        let commerce = self.commerce.get()?;
        let p_uuid = parse_uuid_str(&purchase_id, "purchase_id")?;
        let rating_u8 = rating.map(|r| parse_u8_field(r, "rating")).transpose()?;
        let purchase = commerce
            .x402()
            .confirm_delivery(p_uuid, &signature, rating_u8, feedback.as_deref())
            .map_err(|e| wrap(ErrCode::Internal, "Failed to confirm purchase delivery", e))?;
        Ok(purchase.into())
    }

    /// List A2A purchases matching an optional filter.
    #[napi]
    pub async fn list_purchases(
        &self,
        filter: Option<X402PurchaseFilterInput>,
    ) -> Result<Vec<X402PurchaseOutput>> {
        let commerce = self.commerce.get()?;
        let filter = build_purchase_filter(filter)?;
        let purchases = commerce
            .x402()
            .list_purchases(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list A2A purchases", e))?;
        Ok(purchases.into_iter().map(Into::into).collect())
    }

    /// Count A2A purchases matching an optional filter.
    #[napi]
    pub async fn count_purchases(&self, filter: Option<X402PurchaseFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter = build_purchase_filter(filter)?;
        let count = commerce
            .x402()
            .count_purchases(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count A2A purchases", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    // ---- Credit Ledger (+2) ----

    /// Get or create a metered credit account for a payer/asset/network tuple.
    #[napi]
    pub async fn get_or_create_credit_account(
        &self,
        input: X402CreditBalanceInput,
    ) -> Result<X402CreditAccountOutput> {
        let commerce = self.commerce.get()?;
        let asset = match input.asset {
            Some(val) => parse_x402_asset(&val)?,
            None => stateset_core::X402Asset::Usdc,
        };
        let network = match input.network {
            Some(val) => parse_x402_network(&val)?,
            None => stateset_core::X402Network::SetChain,
        };
        let account = commerce
            .x402()
            .get_or_create_credit_account(&input.payer_address, asset, network)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get or create credit account", e))?;
        Ok(account.into())
    }

    /// Adjust a metered credit balance in either credit or debit direction.
    #[napi]
    pub async fn adjust_credit_balance(
        &self,
        input: X402AdjustCreditBalanceInput,
    ) -> Result<X402CreditTransactionOutput> {
        let commerce = self.commerce.get()?;
        let asset = match input.asset {
            Some(val) => parse_x402_asset(&val)?,
            None => stateset_core::X402Asset::Usdc,
        };
        let network = match input.network {
            Some(val) => parse_x402_network(&val)?,
            None => stateset_core::X402Network::SetChain,
        };
        let txn = commerce
            .x402()
            .adjust_credit_balance(stateset_core::X402CreditAdjustment {
                payer_address: input.payer_address,
                asset,
                network,
                direction: parse_credit_direction(&input.direction)?,
                amount: parse_amount(input.amount)?,
                reason: input.reason,
                reference_id: input.reference_id,
                metadata: input.metadata,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to adjust credit balance", e))?;
        Ok(txn.into())
    }

    // ---- A2A Credit Terms (+6) ----

    /// Create bilateral Net-30/60/90 credit terms between two agents.
    #[napi]
    pub async fn create_credit_terms(
        &self,
        input: X402CreateCreditTermsInput,
    ) -> Result<X402CreditTermsOutput> {
        let commerce = self.commerce.get()?;
        let terms = commerce
            .x402()
            .create_credit_terms(stateset_core::CreateA2ACreditTerms {
                tenant_id: input.tenant_id,
                creditor_agent_id: input.creditor_agent_id,
                debtor_agent_id: input.debtor_agent_id,
                credit_limit: parse_decimal_str(&input.credit_limit, "credit_limit")?,
                currency: input.currency,
                payment_terms: input
                    .payment_terms
                    .as_deref()
                    .map(parse_credit_payment_terms)
                    .transpose()?,
                min_trust_tier: input.min_trust_tier,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create credit terms", e))?;
        Ok(terms.into())
    }

    /// Get A2A credit terms by tenant and ID.
    #[napi]
    pub async fn get_credit_terms(
        &self,
        tenant_id: String,
        id: String,
    ) -> Result<Option<X402CreditTermsOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "terms_id")?;
        let terms = commerce
            .x402()
            .get_credit_terms(&tenant_id, uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get credit terms", e))?;
        Ok(terms.map(Into::into))
    }

    /// List A2A credit terms matching a filter.
    #[napi]
    pub async fn list_credit_terms(
        &self,
        filter: X402CreditTermsFilterInput,
    ) -> Result<Vec<X402CreditTermsOutput>> {
        let commerce = self.commerce.get()?;
        let terms = commerce
            .x402()
            .list_credit_terms(stateset_core::A2ACreditTermsFilter {
                tenant_id: filter.tenant_id,
                creditor_agent_id: filter.creditor_agent_id,
                debtor_agent_id: filter.debtor_agent_id,
                status: filter.status.as_deref().map(parse_credit_terms_status).transpose()?,
                limit: filter.limit,
                offset: filter.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list credit terms", e))?;
        Ok(terms.into_iter().map(Into::into).collect())
    }

    /// Charge against an A2A credit terms line.
    #[napi]
    pub async fn charge_credit_terms(
        &self,
        input: X402CreditMovementInput,
    ) -> Result<X402CreditTermsMovementOutput> {
        let commerce = self.commerce.get()?;
        let (terms, entry) = commerce
            .x402()
            .charge_credit_terms(stateset_core::A2ACreditMovement {
                tenant_id: input.tenant_id,
                terms_id: parse_uuid_str(&input.terms_id, "terms_id")?,
                amount: parse_decimal_str(&input.amount, "amount")?,
                reference_id: input.reference_id,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to charge credit terms", e))?;
        Ok(X402CreditTermsMovementOutput { terms: terms.into(), entry: entry.into() })
    }

    /// Record a payment against an A2A credit terms line.
    #[napi]
    pub async fn record_credit_terms_payment(
        &self,
        input: X402CreditMovementInput,
    ) -> Result<X402CreditTermsMovementOutput> {
        let commerce = self.commerce.get()?;
        let (terms, entry) = commerce
            .x402()
            .record_credit_terms_payment(stateset_core::A2ACreditMovement {
                tenant_id: input.tenant_id,
                terms_id: parse_uuid_str(&input.terms_id, "terms_id")?,
                amount: parse_decimal_str(&input.amount, "amount")?,
                reference_id: input.reference_id,
                notes: input.notes,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to record credit terms payment", e))?;
        Ok(X402CreditTermsMovementOutput { terms: terms.into(), entry: entry.into() })
    }

    /// List ledger entries for an A2A credit terms line.
    #[napi]
    pub async fn list_credit_terms_entries(
        &self,
        tenant_id: String,
        terms_id: String,
    ) -> Result<Vec<X402CreditEntryOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&terms_id, "terms_id")?;
        let entries = commerce
            .x402()
            .list_credit_terms_entries(&tenant_id, uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list credit terms entries", e))?;
        Ok(entries.into_iter().map(Into::into).collect())
    }

    // ---- A2A Agent Messaging (+5) ----

    /// Send a durable A2A agent message.
    #[napi]
    pub async fn send_agent_message(
        &self,
        input: X402SendAgentMessageInput,
    ) -> Result<X402AgentMessageOutput> {
        let commerce = self.commerce.get()?;
        let payload: serde_json::Value = serde_json::from_str(&input.payload)
            .map_err(|e| coded(ErrCode::Validation, format!("Invalid payload JSON: {e}")))?;
        let msg = commerce
            .x402()
            .send_agent_message(stateset_core::SendA2AAgentMessage {
                tenant_id: input.tenant_id,
                conversation_id: parse_uuid_opt(input.conversation_id)?,
                from_agent_id: parse_uuid_str(&input.from_agent_id, "from_agent_id")?,
                to_agent_id: parse_uuid_str(&input.to_agent_id, "to_agent_id")?,
                message_type: input.message_type,
                payload,
                max_attempts: input.max_attempts,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to send agent message", e))?;
        Ok(msg.into())
    }

    /// Get an A2A agent message by tenant and ID.
    #[napi]
    pub async fn get_agent_message(
        &self,
        tenant_id: String,
        id: String,
    ) -> Result<Option<X402AgentMessageOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "message_id")?;
        let msg = commerce
            .x402()
            .get_agent_message(&tenant_id, uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get agent message", e))?;
        Ok(msg.map(Into::into))
    }

    /// List A2A agent messages matching a filter.
    #[napi]
    pub async fn list_agent_messages(
        &self,
        filter: X402AgentMessageFilterInput,
    ) -> Result<Vec<X402AgentMessageOutput>> {
        let commerce = self.commerce.get()?;
        let msgs = commerce
            .x402()
            .list_agent_messages(stateset_core::A2AAgentMessageFilter {
                tenant_id: filter.tenant_id,
                conversation_id: parse_uuid_opt(filter.conversation_id)?,
                to_agent_id: parse_uuid_opt(filter.to_agent_id)?,
                from_agent_id: parse_uuid_opt(filter.from_agent_id)?,
                status: filter.status.as_deref().map(parse_agent_message_status).transpose()?,
                limit: filter.limit,
                offset: filter.offset,
            })
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list agent messages", e))?;
        Ok(msgs.into_iter().map(Into::into).collect())
    }

    /// Acknowledge receipt of an A2A agent message.
    #[napi]
    pub async fn acknowledge_agent_message(
        &self,
        tenant_id: String,
        id: String,
    ) -> Result<X402AgentMessageOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "message_id")?;
        let msg = commerce
            .x402()
            .acknowledge_agent_message(&tenant_id, uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to acknowledge agent message", e))?;
        Ok(msg.into())
    }

    /// Mark an A2A agent message as failed with an error reason.
    #[napi]
    pub async fn fail_agent_message(
        &self,
        tenant_id: String,
        id: String,
        error: String,
    ) -> Result<X402AgentMessageOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "message_id")?;
        let msg = commerce
            .x402()
            .fail_agent_message(&tenant_id, uuid, &error)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to fail agent message", e))?;
        Ok(msg.into())
    }

    // ---- Agent Cards (+8) ----

    /// Update an agent card by ID.
    #[napi]
    pub async fn update_agent(
        &self,
        id: String,
        input: X402UpdateAgentCardInput,
    ) -> Result<X402AgentCardOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "agent_id")?;
        let supported_networks = input
            .supported_networks
            .map(|list| list.iter().map(|s| parse_x402_network(s)).collect::<Result<Vec<_>>>())
            .transpose()?;
        let supported_assets = input
            .supported_assets
            .map(|list| list.iter().map(|s| parse_x402_asset(s)).collect::<Result<Vec<_>>>())
            .transpose()?;
        let a2a_skills = input
            .a2a_skills
            .map(|list| list.iter().map(|s| parse_a2a_skill(s)).collect::<Result<Vec<_>>>())
            .transpose()?;
        let card = commerce
            .x402()
            .update_agent(
                uuid,
                stateset_core::UpdateAgentCard {
                    name: input.name,
                    description: input.description,
                    supported_networks,
                    supported_assets,
                    a2a_skills,
                    trust_level: input.trust_level.as_deref().map(parse_trust_level).transpose()?,
                    endpoint_url: input.endpoint_url,
                    endpoint_protocol: input.endpoint_protocol,
                    merchant_id: input.merchant_id,
                    merchant_name: input.merchant_name,
                    business_category: input.business_category,
                    max_transaction_amount: parse_u64_opt(
                        "max_transaction_amount",
                        input.max_transaction_amount,
                    )?,
                    daily_volume_limit: parse_u64_opt(
                        "daily_volume_limit",
                        input.daily_volume_limit,
                    )?,
                    requires_kyc: input.requires_kyc,
                    active: input.active,
                    metadata: input.metadata,
                },
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to update agent", e))?;
        Ok(card.into())
    }

    /// Delete an agent card by ID.
    #[napi]
    pub async fn delete_agent(&self, id: String) -> Result<()> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "agent_id")?;
        commerce
            .x402()
            .delete_agent(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to delete agent", e))
    }

    /// Count agent cards matching an optional filter.
    #[napi]
    pub async fn count_agents(&self, filter: Option<X402AgentCardFilterInput>) -> Result<u32> {
        let commerce = self.commerce.get()?;
        let filter = build_agent_card_filter(filter)?;
        let count = commerce
            .x402()
            .count_agents(filter)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to count agents", e))?;
        Ok(u32::try_from(count).unwrap_or(u32::MAX))
    }

    /// Suspend an agent card with a reason.
    #[napi]
    pub async fn suspend_agent(&self, id: String, reason: String) -> Result<X402AgentCardOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "agent_id")?;
        let card = commerce
            .x402()
            .suspend_agent(uuid, &reason)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to suspend agent", e))?;
        Ok(card.into())
    }

    /// Reactivate a suspended agent card.
    #[napi]
    pub async fn reactivate_agent(&self, id: String) -> Result<X402AgentCardOutput> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "agent_id")?;
        let card = commerce
            .x402()
            .reactivate_agent(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to reactivate agent", e))?;
        Ok(card.into())
    }

    /// List all active agent cards.
    #[napi]
    pub async fn active_agents(&self) -> Result<Vec<X402AgentCardOutput>> {
        let commerce = self.commerce.get()?;
        let agents = commerce
            .x402()
            .active_agents()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list active agents", e))?;
        Ok(agents.into_iter().map(Into::into).collect())
    }

    /// List agent cards at a given trust level.
    #[napi(ts_args_type = "level: X402TrustLevelInput")]
    pub async fn agents_by_trust_level(&self, level: String) -> Result<Vec<X402AgentCardOutput>> {
        let commerce = self.commerce.get()?;
        let level = parse_trust_level(&level)?;
        let agents = commerce
            .x402()
            .agents_by_trust_level(level)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list agents by trust level", e))?;
        Ok(agents.into_iter().map(Into::into).collect())
    }

    /// List all verified agent cards.
    #[napi]
    pub async fn verified_agents(&self) -> Result<Vec<X402AgentCardOutput>> {
        let commerce = self.commerce.get()?;
        let agents = commerce
            .x402()
            .verified_agents()
            .map_err(|e| wrap(ErrCode::Internal, "Failed to list verified agents", e))?;
        Ok(agents.into_iter().map(Into::into).collect())
    }

    // ---- Convenience (+4) ----

    /// Create an x402 payment intent linked to a cart from an exact decimal amount.
    #[napi]
    pub async fn create_cart_payment(
        &self,
        input: X402CreateCartPaymentInput,
    ) -> Result<X402IntentOutput> {
        let commerce = self.commerce.get()?;
        let cart_uuid = parse_uuid_str(&input.cart_id, "cart_id")?;
        let amount = parse_decimal_str(&input.amount, "amount")?;
        let network = match input.network {
            Some(val) => parse_x402_network(&val)?,
            None => stateset_core::X402Network::SetChain,
        };
        let asset = match input.asset {
            Some(val) => parse_x402_asset(&val)?,
            None => stateset_core::X402Asset::Usdc,
        };
        let intent = commerce
            .x402()
            .create_cart_payment(
                cart_uuid,
                &input.payer_address,
                &input.payee_address,
                amount,
                network,
                asset,
            )
            .map_err(|e| wrap(ErrCode::Internal, "Failed to create cart payment intent", e))?;
        convert_output(intent)
    }

    /// Get the active payment intent for a cart, if any.
    #[napi]
    pub async fn active_intent_for_cart(
        &self,
        cart_id: String,
    ) -> Result<Option<X402IntentOutput>> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&cart_id, "cart_id")?;
        let intent = commerce
            .x402()
            .active_intent_for_cart(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to get active intent for cart", e))?;
        convert_optional_output(intent)
    }

    /// Check whether a payment intent is ready for settlement.
    #[napi]
    pub async fn is_ready_for_settlement(&self, id: String) -> Result<bool> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        commerce
            .x402()
            .is_ready_for_settlement(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to check settlement readiness", e))
    }

    /// Check whether a payment intent carries a valid payer signature.
    #[napi]
    pub async fn has_valid_signature(&self, id: String) -> Result<bool> {
        let commerce = self.commerce.get()?;
        let uuid = parse_uuid_str(&id, "intent_id")?;
        commerce
            .x402()
            .has_valid_signature(uuid)
            .map_err(|e| wrap(ErrCode::Internal, "Failed to verify intent signature", e))
    }
}
