//! Events/Webhooks, ERC-8004 Trustless Agents, x402 Payment Protocol, and Vector Search
//! C FFI bindings for Go — closing the final 53 Go parity gaps vs Node to 0 (`100.0%` parity).
//!
//! All C ABI prefixes (`stateset_events_*`, `stateset_erc8004_*`, `stateset_x402_*`,
//! `stateset_vec_*`) are disjoint from `v1.x` exports to preserve strict C ABI compatibility.

use super::finance_tax::{
    bool_result, optional_json_result, parse_json, parse_json_or_default, parse_uuid, unit_result,
};
use super::*;
use crate::kernel::json_result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use stateset_core::{
    A2AAgentMessageFilter, A2ACreditEntry, A2ACreditMovement, A2ACreditTerms, A2ACreditTermsFilter,
    A2APurchaseFilter, A2ASkill, AgentCardFilter, AgentFeedbackFilter, AgentIdentityFilter,
    AgentMetadataEntry, AgentWalletProofType, CreateA2ACreditTerms, CreateA2APurchase,
    CreateA2AQuote, CreateAgentCard, CreateAgentFeedback, CreateAgentFeedbackResponse,
    CreateAgentIdentity, CreateAgentValidationRequest, CreateAgentValidationResponse,
    CreateX402PaymentIntent, CustomerFilter, EntityType, InventoryFilter, OrderFilter,
    ProductFilter, PurchaseStatus, QuoteStatus, SendA2AAgentMessage, SignX402PaymentIntent,
    SkillQuoteFilter, TrustLevel, UpdateAgentCard, UpdateAgentIdentity, X402Asset,
    X402BatchInclusion, X402CreditAdjustment, X402CreditTransactionFilter, X402IntentStatus,
    X402Network, X402PaymentIntentFilter, X402PublicKeyBundle, X402SignatureBundle,
    X402SignatureScheme,
};
use stateset_embedded::{EventSubscription, Webhook};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

fn parse_req_str(raw: *const c_char, label: &str) -> Result<String, String> {
    cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))
}

fn parse_opt_nonempty(raw: *const c_char) -> Option<String> {
    cstr_to_string(raw).filter(|s| !s.is_empty())
}

fn parse_enum_str<T: serde::de::DeserializeOwned>(
    raw: *const c_char,
    label: &str,
) -> Result<T, String> {
    let text = parse_req_str(raw, label)?;
    let normalized = text.trim().to_ascii_lowercase();
    serde_json::from_value(serde_json::Value::String(normalized))
        .map_err(|e| format!("Invalid {label} '{text}': {e}"))
}

fn parse_entity_type(raw: *const c_char) -> Result<EntityType, String> {
    let text = parse_req_str(raw, "entity_type")?;
    match text.trim().to_ascii_lowercase().as_str() {
        "product" | "products" => Ok(EntityType::Product),
        "customer" | "customers" => Ok(EntityType::Customer),
        "order" | "orders" => Ok(EntityType::Order),
        "inventory" | "inventory_item" | "inventory_items" => Ok(EntityType::InventoryItem),
        _ => Err(format!("Unknown vector entity_type '{text}'")),
    }
}

// =============================================================================
// Event Subscription Registry (Go-GC-safe integer tokens)
// =============================================================================

static EVENT_SUBSCRIPTIONS: OnceLock<Mutex<HashMap<u64, Mutex<EventSubscription>>>> =
    OnceLock::new();
static NEXT_EVENT_SUB_ID: AtomicU64 = AtomicU64::new(1);

fn event_subscriptions() -> &'static Mutex<HashMap<u64, Mutex<EventSubscription>>> {
    EVENT_SUBSCRIPTIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

// =============================================================================
// Serde-Safe DTO Wrappers
// =============================================================================

#[derive(Deserialize)]
struct CreateWebhookDto {
    #[serde(default)]
    name: Option<String>,
    url: String,
    #[serde(default)]
    secret: Option<String>,
    #[serde(default)]
    event_types: Vec<String>,
    #[serde(default)]
    headers: HashMap<String, String>,
}

impl From<CreateWebhookDto> for Webhook {
    fn from(d: CreateWebhookDto) -> Self {
        let mut wh = Self::new(d.name.unwrap_or_else(|| "Webhook".to_string()), d.url);
        if let Some(secret) = d.secret {
            wh = wh.with_secret(secret);
        }
        if !d.event_types.is_empty() {
            wh = wh.with_events(d.event_types);
        }
        for (k, v) in d.headers {
            wh = wh.with_header(k, v);
        }
        wh
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SetAgentWalletDto {
    agent_registry: String,
    agent_id: String,
    agent_wallet: String,
    proof_type: Option<AgentWalletProofType>,
    proof: Option<String>,
    proof_chain_id: Option<u64>,
    proof_deadline: Option<DateTime<Utc>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FeedbackSummaryDto {
    agent_registry: String,
    agent_id: String,
    client_addresses: Vec<String>,
    tag1: Option<String>,
    tag2: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FeedbackResponseCountDto {
    agent_registry: String,
    agent_id: String,
    client_address: String,
    feedback_index: u64,
    responders: Option<Vec<String>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ValidationSummaryDto {
    agent_registry: String,
    agent_id: String,
    validator_addresses: Option<Vec<String>>,
    tag: Option<String>,
}

#[derive(Deserialize)]
struct SignX402IntentDto {
    #[serde(default)]
    intent_id: Option<Uuid>,
    #[serde(default)]
    signature_scheme: Option<X402SignatureScheme>,
    #[serde(default)]
    signature: String,
    #[serde(default)]
    public_key: String,
    #[serde(default)]
    signature_bundle: Option<X402SignatureBundle>,
    #[serde(default)]
    public_key_bundle: Option<X402PublicKeyBundle>,
}

#[derive(Deserialize)]
struct CreditAdjustDto {
    payer_address: String,
    #[serde(default)]
    asset: X402Asset,
    #[serde(default)]
    network: X402Network,
    amount: u64,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    reference_id: Option<String>,
    #[serde(default)]
    metadata: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DiscoverAgentsDto {
    network: Option<X402Network>,
    asset: Option<X402Asset>,
    skill: Option<A2ASkill>,
    min_trust_level: Option<TrustLevel>,
}

#[derive(Deserialize)]
struct CreateCartPaymentDto {
    cart_id: Uuid,
    payer_address: String,
    payee_address: String,
    amount: Decimal,
    #[serde(default)]
    network: X402Network,
    #[serde(default)]
    asset: X402Asset,
}

#[derive(Deserialize)]
struct ConfirmA2ADeliveryDto {
    signature: String,
    #[serde(default)]
    rating: Option<u8>,
    #[serde(default)]
    feedback: Option<String>,
}

#[derive(Serialize)]
struct A2ACreditMovementResultDto {
    terms: A2ACreditTerms,
    entry: A2ACreditEntry,
}

// =============================================================================
// Commerce Root Events & Webhooks (completes all 4 remaining commerce gaps)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_subscribe(handle: *mut CommerceHandle) -> *mut c_char {
    json_result((|| {
        let sub = use_handle(handle, |c| Ok(c.subscribe_events()))?;
        let id = NEXT_EVENT_SUB_ID.fetch_add(1, Ordering::Relaxed);
        let mut map =
            event_subscriptions().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        map.insert(id, Mutex::new(sub));
        Ok(id)
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_try_recv(subscription_id: u64) -> *mut c_char {
    optional_json_result((|| {
        let map = event_subscriptions().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(sub_mutex) = map.get(&subscription_id) else {
            return Err(format!("Unknown event subscription id {subscription_id}"));
        };
        let mut sub = sub_mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(sub.try_recv())
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_unsubscribe(subscription_id: u64) -> c_int {
    let mut map = event_subscriptions().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    bool_result(Ok(map.remove(&subscription_id).is_some()))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_list_webhooks(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| Ok(c.list_webhooks())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_register_webhook(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateWebhookDto = parse_json(input_json, "register webhook")?;
        use_handle(handle, |c| Ok(c.register_webhook(dto.into()).to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_register_webhook_strict(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateWebhookDto = parse_json(input_json, "register webhook")?;
        use_handle(handle, |c| {
            c.register_webhook_strict(dto.into())
                .map(|id| id.to_string())
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_try_register_webhook(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let dto: CreateWebhookDto = parse_json(input_json, "try register webhook")?;
        use_handle(handle, |c| Ok(c.try_register_webhook(dto.into()).map(|id| id.to_string())))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_emit_event(
    handle: *mut CommerceHandle,
    event_json: *const c_char,
) -> c_int {
    unit_result((|| {
        let event: stateset_core::CommerceEvent = parse_json(event_json, "commerce event")?;
        use_handle(handle, |c| {
            c.emit_event(event);
            Ok(())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_unregister_webhook(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    bool_result((|| {
        let id = parse_uuid(id, "webhook_id")?;
        use_handle(handle, |c| Ok(c.unregister_webhook(id)))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_events_webhook_deliveries(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "webhook_id")?;
        use_handle(handle, |c| Ok(c.webhook_deliveries(id)))
    })())
}

// =============================================================================
// ERC-8004 Trustless Agents (26/26 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_register_identity(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateAgentIdentity = parse_json(input_json, "register agent identity")?;
        use_handle(handle, |c| c.erc8004().register_identity(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_get_identity(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        use_handle(handle, |c| c.erc8004().get_identity(&reg, &aid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_get_identity_by_wallet(
    handle: *mut CommerceHandle,
    agent_wallet: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let wallet = parse_req_str(agent_wallet, "agent_wallet")?;
        use_handle(handle, |c| {
            c.erc8004().get_identity_by_wallet(&wallet).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_update_identity(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        let input: UpdateAgentIdentity = parse_json(input_json, "update agent identity")?;
        use_handle(handle, |c| {
            c.erc8004().update_identity(&reg, &aid, input).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_set_agent_wallet(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: SetAgentWalletDto = parse_json(input_json, "set agent wallet")?;
        use_handle(handle, |c| {
            c.erc8004()
                .set_agent_wallet(
                    &dto.agent_registry,
                    &dto.agent_id,
                    &dto.agent_wallet,
                    dto.proof_type,
                    dto.proof.as_deref(),
                    dto.proof_chain_id,
                    dto.proof_deadline,
                )
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_clear_agent_wallet(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        use_handle(handle, |c| {
            c.erc8004().clear_agent_wallet(&reg, &aid).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_list_identities(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: AgentIdentityFilter =
            parse_json_or_default(filter_json, "agent identity filter")?;
        use_handle(handle, |c| c.erc8004().list_identities(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_count_identities(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: AgentIdentityFilter =
            parse_json_or_default(filter_json, "agent identity filter")?;
        use_handle(handle, |c| c.erc8004().count_identities(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_set_identity_metadata(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
    entry_json: *const c_char,
) -> c_int {
    unit_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        let entry: AgentMetadataEntry = parse_json(entry_json, "agent metadata entry")?;
        use_handle(handle, |c| {
            c.erc8004().set_identity_metadata(&reg, &aid, entry).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_get_identity_metadata(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
    metadata_key: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        let key = parse_req_str(metadata_key, "metadata_key")?;
        use_handle(handle, |c| {
            c.erc8004().get_identity_metadata(&reg, &aid, &key).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_delete_identity_metadata(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
    metadata_key: *const c_char,
) -> c_int {
    unit_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        let key = parse_req_str(metadata_key, "metadata_key")?;
        use_handle(handle, |c| {
            c.erc8004().delete_identity_metadata(&reg, &aid, &key).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_give_feedback(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateAgentFeedback = parse_json(input_json, "create agent feedback")?;
        use_handle(handle, |c| c.erc8004().give_feedback(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_revoke_feedback(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
    client_address: *const c_char,
    feedback_index: u64,
) -> *mut c_char {
    json_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        let client = parse_req_str(client_address, "client_address")?;
        use_handle(handle, |c| {
            c.erc8004()
                .revoke_feedback(&reg, &aid, &client, feedback_index)
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_read_feedback(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
    client_address: *const c_char,
    feedback_index: u64,
) -> *mut c_char {
    optional_json_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        let client = parse_req_str(client_address, "client_address")?;
        use_handle(handle, |c| {
            c.erc8004()
                .read_feedback(&reg, &aid, &client, feedback_index)
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_read_all_feedback(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: AgentFeedbackFilter =
            parse_json_or_default(filter_json, "agent feedback filter")?;
        use_handle(handle, |c| c.erc8004().read_all_feedback(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_feedback_summary(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: FeedbackSummaryDto = parse_json(input_json, "feedback summary")?;
        use_handle(handle, |c| {
            c.erc8004()
                .feedback_summary(
                    &dto.agent_registry,
                    &dto.agent_id,
                    dto.client_addresses,
                    dto.tag1,
                    dto.tag2,
                )
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_append_feedback_response(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateAgentFeedbackResponse =
            parse_json(input_json, "create agent feedback response")?;
        use_handle(handle, |c| {
            c.erc8004().append_feedback_response(input).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_feedback_response_count(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: FeedbackResponseCountDto = parse_json(input_json, "feedback response count")?;
        use_handle(handle, |c| {
            c.erc8004()
                .feedback_response_count(
                    &dto.agent_registry,
                    &dto.agent_id,
                    &dto.client_address,
                    dto.feedback_index,
                    dto.responders,
                )
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_feedback_clients(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        use_handle(handle, |c| c.erc8004().feedback_clients(&reg, &aid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_last_feedback_index(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
    client_address: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        let client = parse_req_str(client_address, "client_address")?;
        use_handle(handle, |c| {
            c.erc8004().last_feedback_index(&reg, &aid, &client).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_request_validation(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateAgentValidationRequest =
            parse_json(input_json, "request agent validation")?;
        use_handle(handle, |c| c.erc8004().request_validation(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_respond_validation(
    handle: *mut CommerceHandle,
    request_hash: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let hash = parse_req_str(request_hash, "request_hash")?;
        let input: CreateAgentValidationResponse =
            parse_json(input_json, "respond agent validation")?;
        use_handle(handle, |c| {
            c.erc8004().respond_validation(&hash, input).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_validation_status(
    handle: *mut CommerceHandle,
    request_hash: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let hash = parse_req_str(request_hash, "request_hash")?;
        use_handle(handle, |c| c.erc8004().validation_status(&hash).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_validation_summary(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: ValidationSummaryDto = parse_json(input_json, "validation summary")?;
        use_handle(handle, |c| {
            c.erc8004()
                .validation_summary(
                    &dto.agent_registry,
                    &dto.agent_id,
                    dto.validator_addresses,
                    dto.tag,
                )
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_agent_validations(
    handle: *mut CommerceHandle,
    agent_registry: *const c_char,
    agent_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let reg = parse_req_str(agent_registry, "agent_registry")?;
        let aid = parse_req_str(agent_id, "agent_id")?;
        use_handle(handle, |c| c.erc8004().agent_validations(&reg, &aid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_erc8004_validator_requests(
    handle: *mut CommerceHandle,
    validator_address: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let addr = parse_req_str(validator_address, "validator_address")?;
        use_handle(handle, |c| c.erc8004().validator_requests(&addr).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// x402 Payment Protocol, Credit Ledger & Agent Cards (closes all 17 Node gaps + more)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_create_intent(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateX402PaymentIntent = parse_json(input_json, "create x402 intent")?;
        use_handle(handle, |c| c.x402().create_intent(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_intent(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        use_handle(handle, |c| c.x402().get_intent(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_sign_intent(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        let dto: SignX402IntentDto = parse_json(input_json, "sign x402 intent")?;
        let input = SignX402PaymentIntent {
            intent_id: dto.intent_id.unwrap_or(id),
            signature_scheme: dto.signature_scheme,
            signature: dto.signature,
            public_key: dto.public_key,
            signature_bundle: dto.signature_bundle,
            public_key_bundle: dto.public_key_bundle,
        };
        use_handle(handle, |c| c.x402().sign_intent(id, input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_mark_sequenced(
    handle: *mut CommerceHandle,
    id: *const c_char,
    sequence_number: u64,
    batch_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        let bid = parse_uuid(batch_id, "batch_id")?;
        use_handle(handle, |c| {
            c.x402().mark_sequenced(id, sequence_number, bid).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_mark_settled(
    handle: *mut CommerceHandle,
    id: *const c_char,
    tx_hash: *const c_char,
    block_number: u64,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        let hash = parse_req_str(tx_hash, "tx_hash")?;
        use_handle(handle, |c| {
            c.x402().mark_settled(id, &hash, block_number).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_mark_failed(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        let reason = parse_req_str(reason, "reason")?;
        use_handle(handle, |c| c.x402().mark_failed(id, &reason).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_mark_expired(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        use_handle(handle, |c| c.x402().mark_expired(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_cancel_intent(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        use_handle(handle, |c| c.x402().cancel_intent(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_intents_for_cart(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let cid = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |c| c.x402().intents_for_cart(cid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_intents_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let oid = parse_uuid(order_id, "order_id")?;
        use_handle(handle, |c| c.x402().intents_for_order(oid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_next_nonce(
    handle: *mut CommerceHandle,
    payer_address: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let payer = parse_req_str(payer_address, "payer_address")?;
        use_handle(handle, |c| c.x402().get_next_nonce(&payer).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_list_intents(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: X402PaymentIntentFilter =
            parse_json_or_default(filter_json, "x402 intent filter")?;
        use_handle(handle, |c| c.x402().list_intents(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_count_intents(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: X402PaymentIntentFilter =
            parse_json_or_default(filter_json, "x402 intent filter")?;
        use_handle(handle, |c| c.x402().count_intents(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_expire_stale_intents(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| c.x402().expire_stale_intents().map_err(|e| e.to_string())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_credit_account(
    handle: *mut CommerceHandle,
    payer_address: *const c_char,
    asset: *const c_char,
    network: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let payer = parse_req_str(payer_address, "payer_address")?;
        let asset_s = parse_req_str(asset, "asset")?;
        let net_s = parse_req_str(network, "network")?;
        let parsed_asset = X402Asset::from_str(asset_s.trim())
            .map_err(|e| format!("Invalid x402 asset '{asset_s}': {e}"))?;
        let parsed_net = X402Network::from_str(net_s.trim())
            .map_err(|e| format!("Invalid x402 network '{net_s}': {e}"))?;
        use_handle(handle, |c| {
            c.x402().get_credit_account(&payer, parsed_asset, parsed_net).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_or_create_credit_account(
    handle: *mut CommerceHandle,
    payer_address: *const c_char,
    asset: *const c_char,
    network: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let payer = parse_req_str(payer_address, "payer_address")?;
        let asset_s = parse_req_str(asset, "asset")?;
        let net_s = parse_req_str(network, "network")?;
        let parsed_asset = X402Asset::from_str(asset_s.trim())
            .map_err(|e| format!("Invalid x402 asset '{asset_s}': {e}"))?;
        let parsed_net = X402Network::from_str(net_s.trim())
            .map_err(|e| format!("Invalid x402 network '{net_s}': {e}"))?;
        use_handle(handle, |c| {
            c.x402()
                .get_or_create_credit_account(&payer, parsed_asset, parsed_net)
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_credit_balance(
    handle: *mut CommerceHandle,
    payer_address: *const c_char,
    asset: *const c_char,
    network: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let payer = parse_req_str(payer_address, "payer_address")?;
        let asset_s = parse_req_str(asset, "asset")?;
        let net_s = parse_req_str(network, "network")?;
        let parsed_asset = X402Asset::from_str(asset_s.trim())
            .map_err(|e| format!("Invalid x402 asset '{asset_s}': {e}"))?;
        let parsed_net = X402Network::from_str(net_s.trim())
            .map_err(|e| format!("Invalid x402 network '{net_s}': {e}"))?;
        use_handle(handle, |c| {
            c.x402().get_credit_balance(&payer, parsed_asset, parsed_net).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_credit_account(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreditAdjustDto = parse_json(input_json, "x402 credit account")?;
        use_handle(handle, |c| {
            c.x402()
                .credit_account(
                    &dto.payer_address,
                    dto.asset,
                    dto.network,
                    dto.amount,
                    dto.reason,
                    dto.reference_id,
                    dto.metadata,
                )
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_debit_account(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreditAdjustDto = parse_json(input_json, "x402 debit account")?;
        use_handle(handle, |c| {
            c.x402()
                .debit_account(
                    &dto.payer_address,
                    dto.asset,
                    dto.network,
                    dto.amount,
                    dto.reason,
                    dto.reference_id,
                    dto.metadata,
                )
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_list_credit_transactions(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: X402CreditTransactionFilter =
            parse_json_or_default(filter_json, "x402 credit transaction filter")?;
        use_handle(handle, |c| c.x402().list_credit_transactions(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_register_agent(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateAgentCard = parse_json(input_json, "register agent card")?;
        use_handle(handle, |c| c.x402().register_agent(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_agent(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id = parse_uuid(id, "agent_id")?;
        use_handle(handle, |c| c.x402().get_agent(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_agent_by_wallet(
    handle: *mut CommerceHandle,
    wallet_address: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let wallet = parse_req_str(wallet_address, "wallet_address")?;
        use_handle(handle, |c| c.x402().get_agent_by_wallet(&wallet).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_update_agent(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "agent_id")?;
        let input: UpdateAgentCard = parse_json(input_json, "update agent card")?;
        use_handle(handle, |c| c.x402().update_agent(id, input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_delete_agent(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    unit_result((|| {
        let id = parse_uuid(id, "agent_id")?;
        use_handle(handle, |c| c.x402().delete_agent(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_list_agents(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: AgentCardFilter = parse_json_or_default(filter_json, "agent card filter")?;
        use_handle(handle, |c| c.x402().list_agents(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_count_agents(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: AgentCardFilter = parse_json_or_default(filter_json, "agent card filter")?;
        use_handle(handle, |c| c.x402().count_agents(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_verify_agent(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "agent_id")?;
        use_handle(handle, |c| c.x402().verify_agent(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_suspend_agent(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "agent_id")?;
        let reason = parse_req_str(reason, "reason")?;
        use_handle(handle, |c| c.x402().suspend_agent(id, &reason).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_reactivate_agent(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "agent_id")?;
        use_handle(handle, |c| c.x402().reactivate_agent(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_discover_agents(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: DiscoverAgentsDto = parse_json_or_default(input_json, "discover agents")?;
        use_handle(handle, |c| {
            c.x402()
                .discover_agents(dto.network, dto.asset, dto.skill, dto.min_trust_level)
                .map_err(|e| e.to_string())
        })
    })())
}

// =============================================================================
// x402 Intents Batching/Queries/Convenience, Credit Adjustment, Agent Queries,
// A2A Quotes, A2A Purchases, A2A Credit Terms & A2A Messaging (38 methods)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_mark_batched(
    handle: *mut CommerceHandle,
    id: *const c_char,
    inclusion_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        let inclusion: X402BatchInclusion = parse_json(inclusion_json, "x402 batch inclusion")?;
        use_handle(handle, |c| c.x402().mark_batched(id, &inclusion).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_intents_by_status(
    handle: *mut CommerceHandle,
    status: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let status: X402IntentStatus = parse_enum_str(status, "x402 intent status")?;
        use_handle(handle, |c| c.x402().intents_by_status(status).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_pending_intents(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| c.x402().pending_intents().map_err(|e| e.to_string())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_signed_intents(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| c.x402().signed_intents().map_err(|e| e.to_string())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_settled_intents(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| c.x402().settled_intents().map_err(|e| e.to_string())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_create_cart_payment(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateCartPaymentDto = parse_json(input_json, "x402 create cart payment")?;
        use_handle(handle, |c| {
            c.x402()
                .create_cart_payment(
                    dto.cart_id,
                    &dto.payer_address,
                    &dto.payee_address,
                    dto.amount,
                    dto.network,
                    dto.asset,
                )
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_active_intent_for_cart(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let cid = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |c| c.x402().active_intent_for_cart(cid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_is_ready_for_settlement(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    bool_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        use_handle(handle, |c| c.x402().is_ready_for_settlement(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_has_valid_signature(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    bool_result((|| {
        let id = parse_uuid(id, "intent_id")?;
        use_handle(handle, |c| c.x402().has_valid_signature(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_adjust_credit_balance(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: X402CreditAdjustment = parse_json(input_json, "x402 adjust credit balance")?;
        use_handle(handle, |c| c.x402().adjust_credit_balance(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_active_agents(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| c.x402().active_agents().map_err(|e| e.to_string())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_agents_by_trust_level(
    handle: *mut CommerceHandle,
    level: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let level: TrustLevel = parse_enum_str(level, "trust level")?;
        use_handle(handle, |c| c.x402().agents_by_trust_level(level).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_verified_agents(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| c.x402().verified_agents().map_err(|e| e.to_string())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_create_quote(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateA2AQuote = parse_json(input_json, "create a2a quote")?;
        use_handle(handle, |c| c.x402().create_quote(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_quote(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id = parse_uuid(id, "quote_id")?;
        use_handle(handle, |c| c.x402().get_quote(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_quote_by_number(
    handle: *mut CommerceHandle,
    quote_number: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let num = parse_req_str(quote_number, "quote_number")?;
        use_handle(handle, |c| c.x402().get_quote_by_number(&num).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_update_quote_status(
    handle: *mut CommerceHandle,
    id: *const c_char,
    status: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "quote_id")?;
        let status: QuoteStatus = parse_enum_str(status, "quote status")?;
        use_handle(handle, |c| c.x402().update_quote_status(id, status).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_list_quotes(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: SkillQuoteFilter = parse_json_or_default(filter_json, "a2a quote filter")?;
        use_handle(handle, |c| c.x402().list_quotes(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_count_quotes(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: SkillQuoteFilter = parse_json_or_default(filter_json, "a2a quote filter")?;
        use_handle(handle, |c| c.x402().count_quotes(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_create_purchase(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateA2APurchase = parse_json(input_json, "create a2a purchase")?;
        use_handle(handle, |c| c.x402().create_purchase(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_purchase(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id = parse_uuid(id, "purchase_id")?;
        use_handle(handle, |c| c.x402().get_purchase(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_purchase_by_number(
    handle: *mut CommerceHandle,
    purchase_number: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let num = parse_req_str(purchase_number, "purchase_number")?;
        use_handle(handle, |c| c.x402().get_purchase_by_number(&num).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_update_purchase_status(
    handle: *mut CommerceHandle,
    id: *const c_char,
    status: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "purchase_id")?;
        let status: PurchaseStatus = parse_enum_str(status, "purchase status")?;
        use_handle(handle, |c| {
            c.x402().update_purchase_status(id, status).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_link_purchase_to_order(
    handle: *mut CommerceHandle,
    purchase_id: *const c_char,
    order_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let pid = parse_uuid(purchase_id, "purchase_id")?;
        let oid = parse_uuid(order_id, "order_id")?;
        use_handle(handle, |c| c.x402().link_purchase_to_order(pid, oid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_confirm_delivery(
    handle: *mut CommerceHandle,
    purchase_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let pid = parse_uuid(purchase_id, "purchase_id")?;
        let dto: ConfirmA2ADeliveryDto = parse_json(input_json, "confirm a2a delivery")?;
        use_handle(handle, |c| {
            c.x402()
                .confirm_delivery(pid, &dto.signature, dto.rating, dto.feedback.as_deref())
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_list_purchases(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: A2APurchaseFilter = parse_json_or_default(filter_json, "a2a purchase filter")?;
        use_handle(handle, |c| c.x402().list_purchases(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_count_purchases(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: A2APurchaseFilter = parse_json_or_default(filter_json, "a2a purchase filter")?;
        use_handle(handle, |c| c.x402().count_purchases(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_create_credit_terms(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateA2ACreditTerms = parse_json(input_json, "create a2a credit terms")?;
        use_handle(handle, |c| c.x402().create_credit_terms(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_credit_terms(
    handle: *mut CommerceHandle,
    tenant_id: *const c_char,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let tenant = parse_req_str(tenant_id, "tenant_id")?;
        let id = parse_uuid(id, "terms_id")?;
        use_handle(handle, |c| c.x402().get_credit_terms(&tenant, id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_list_credit_terms(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: A2ACreditTermsFilter = parse_json(filter_json, "a2a credit terms filter")?;
        use_handle(handle, |c| c.x402().list_credit_terms(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_charge_credit_terms(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: A2ACreditMovement = parse_json(input_json, "charge a2a credit terms")?;
        use_handle(handle, |c| {
            let (terms, entry) = c.x402().charge_credit_terms(input).map_err(|e| e.to_string())?;
            Ok(A2ACreditMovementResultDto { terms, entry })
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_record_credit_terms_payment(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: A2ACreditMovement = parse_json(input_json, "record a2a credit terms payment")?;
        use_handle(handle, |c| {
            let (terms, entry) =
                c.x402().record_credit_terms_payment(input).map_err(|e| e.to_string())?;
            Ok(A2ACreditMovementResultDto { terms, entry })
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_list_credit_terms_entries(
    handle: *mut CommerceHandle,
    tenant_id: *const c_char,
    terms_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let tenant = parse_req_str(tenant_id, "tenant_id")?;
        let tid = parse_uuid(terms_id, "terms_id")?;
        use_handle(handle, |c| {
            c.x402().list_credit_terms_entries(&tenant, tid).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_send_agent_message(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: SendA2AAgentMessage = parse_json(input_json, "send a2a agent message")?;
        use_handle(handle, |c| c.x402().send_agent_message(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_get_agent_message(
    handle: *mut CommerceHandle,
    tenant_id: *const c_char,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let tenant = parse_req_str(tenant_id, "tenant_id")?;
        let id = parse_uuid(id, "message_id")?;
        use_handle(handle, |c| c.x402().get_agent_message(&tenant, id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_list_agent_messages(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: A2AAgentMessageFilter = parse_json(filter_json, "a2a agent message filter")?;
        use_handle(handle, |c| c.x402().list_agent_messages(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_acknowledge_agent_message(
    handle: *mut CommerceHandle,
    tenant_id: *const c_char,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let tenant = parse_req_str(tenant_id, "tenant_id")?;
        let id = parse_uuid(id, "message_id")?;
        use_handle(handle, |c| {
            c.x402().acknowledge_agent_message(&tenant, id).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_x402_fail_agent_message(
    handle: *mut CommerceHandle,
    tenant_id: *const c_char,
    id: *const c_char,
    error_msg: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let tenant = parse_req_str(tenant_id, "tenant_id")?;
        let id = parse_uuid(id, "message_id")?;
        let err = parse_req_str(error_msg, "error")?;
        use_handle(handle, |c| {
            c.x402().fail_agent_message(&tenant, id, &err).map_err(|e| e.to_string())
        })
    })())
}

// =============================================================================
// Vector Search (21/22 = 100% of non-constructor methods)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_search_products(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    query: *const c_char,
    limit: u32,
) -> *mut c_char {
    json_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let q = parse_req_str(query, "query")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.search_products(&q, limit as usize).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_search_products_by_embedding(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    embedding_json: *const c_char,
    limit: u32,
) -> *mut c_char {
    json_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let embedding: Vec<f32> = parse_json(embedding_json, "embedding")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector
                .search_products_by_embedding(&embedding, limit as usize)
                .map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_search_customers(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    query: *const c_char,
    limit: u32,
) -> *mut c_char {
    json_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let q = parse_req_str(query, "query")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.search_customers(&q, limit as usize).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_search_orders(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    query: *const c_char,
    limit: u32,
) -> *mut c_char {
    json_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let q = parse_req_str(query, "query")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.search_orders(&q, limit as usize).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_search_inventory(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    query: *const c_char,
    limit: u32,
) -> *mut c_char {
    json_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let q = parse_req_str(query, "query")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.search_inventory(&q, limit as usize).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_index_product(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    product_id: *const c_char,
) -> c_int {
    unit_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let pid = parse_uuid(product_id, "product_id")?;
        use_handle(handle, |c| {
            let product = c
                .products()
                .get(pid.into())
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Product not found".to_string())?;
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.index_product(&product).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_index_products(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    limit: u32,
) -> *mut c_char {
    json_result({
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        use_handle(handle, |c| {
            let products = c
                .products()
                .list(ProductFilter {
                    limit: if limit > 0 { Some(limit) } else { None },
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.index_products(&products).map_err(|e| e.to_string())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_unindex_product(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    product_id: *const c_char,
) -> c_int {
    unit_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let pid = parse_req_str(product_id, "product_id")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.unindex_product(&pid).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_index_customer(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    customer_id: *const c_char,
) -> c_int {
    unit_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let cid = parse_uuid(customer_id, "customer_id")?;
        use_handle(handle, |c| {
            let customer = c
                .customers()
                .get(cid.into())
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Customer not found".to_string())?;
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.index_customer(&customer).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_index_customers(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    limit: u32,
) -> *mut c_char {
    json_result({
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        use_handle(handle, |c| {
            let customers = c
                .customers()
                .list(CustomerFilter {
                    limit: if limit > 0 { Some(limit) } else { None },
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.index_customers(&customers).map_err(|e| e.to_string())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_unindex_customer(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    customer_id: *const c_char,
) -> c_int {
    unit_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let cid = parse_req_str(customer_id, "customer_id")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.unindex_customer(&cid).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_index_order(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    order_id: *const c_char,
) -> c_int {
    unit_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let oid = parse_uuid(order_id, "order_id")?;
        use_handle(handle, |c| {
            let order = c
                .orders()
                .get(oid.into())
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Order not found".to_string())?;
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.index_order(&order).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_index_orders(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    limit: u32,
) -> *mut c_char {
    json_result({
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        use_handle(handle, |c| {
            let orders = c
                .orders()
                .list(OrderFilter {
                    limit: if limit > 0 { Some(limit) } else { None },
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.index_orders(&orders).map_err(|e| e.to_string())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_unindex_order(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    order_id: *const c_char,
) -> c_int {
    unit_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let oid = parse_req_str(order_id, "order_id")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.unindex_order(&oid).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_index_inventory_item(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    sku: *const c_char,
) -> c_int {
    unit_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let sku = parse_req_str(sku, "sku")?;
        use_handle(handle, |c| {
            let item = c
                .inventory()
                .get_item_by_sku(&sku)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Inventory item not found".to_string())?;
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.index_inventory_item(&item).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_index_inventory_items(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    limit: u32,
) -> *mut c_char {
    json_result({
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        use_handle(handle, |c| {
            let items = c
                .inventory()
                .list(InventoryFilter {
                    limit: if limit > 0 { Some(limit) } else { None },
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.index_inventory_items(&items).map_err(|e| e.to_string())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_unindex_inventory_item(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    item_id: *const c_char,
) -> c_int {
    unit_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let iid = parse_req_str(item_id, "item_id")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.unindex_inventory_item(&iid).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_stats(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
) -> *mut c_char {
    json_result({
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.stats().map_err(|e| e.to_string())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_is_indexed(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    entity_type: *const c_char,
    entity_id: *const c_char,
) -> c_int {
    bool_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let et = parse_entity_type(entity_type)?;
        let eid = parse_req_str(entity_id, "entity_id")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.is_indexed(et, &eid).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_clear(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    entity_type: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let et = parse_entity_type(entity_type)?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.clear(et).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_clear_all(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
) -> *mut c_char {
    json_result({
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.clear_all().map_err(|e| e.to_string())
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vec_embed(
    handle: *mut CommerceHandle,
    api_key: *const c_char,
    text: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let key = parse_opt_nonempty(api_key).unwrap_or_default();
        let t = parse_req_str(text, "text")?;
        use_handle(handle, |c| {
            let vector = c.vector(key).map_err(|e| e.to_string())?;
            vector.embed(&t).map_err(|e| e.to_string())
        })
    })())
}
