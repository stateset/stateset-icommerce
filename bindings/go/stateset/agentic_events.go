package stateset

/*
#include <stdlib.h>

typedef void* StateSetHandle;

// Events & Webhooks
extern char* stateset_events_subscribe(StateSetHandle handle);
extern char* stateset_events_try_recv(unsigned long long subscription_id);
extern int stateset_events_unsubscribe(unsigned long long subscription_id);
extern char* stateset_events_list_webhooks(StateSetHandle handle);
extern char* stateset_events_register_webhook(StateSetHandle handle, const char* input_json);
extern char* stateset_events_register_webhook_strict(StateSetHandle handle, const char* input_json);
extern char* stateset_events_try_register_webhook(StateSetHandle handle, const char* input_json);
extern int stateset_events_emit_event(StateSetHandle handle, const char* event_json);
extern int stateset_events_unregister_webhook(StateSetHandle handle, const char* id);
extern char* stateset_events_webhook_deliveries(StateSetHandle handle, const char* id);

// ERC-8004 Trustless Agents (26/26 = 100%)
extern char* stateset_erc8004_register_identity(StateSetHandle handle, const char* input_json);
extern char* stateset_erc8004_get_identity(StateSetHandle handle, const char* agent_registry, const char* agent_id);
extern char* stateset_erc8004_get_identity_by_wallet(StateSetHandle handle, const char* agent_wallet);
extern char* stateset_erc8004_update_identity(StateSetHandle handle, const char* agent_registry, const char* agent_id, const char* input_json);
extern char* stateset_erc8004_set_agent_wallet(StateSetHandle handle, const char* input_json);
extern char* stateset_erc8004_clear_agent_wallet(StateSetHandle handle, const char* agent_registry, const char* agent_id);
extern char* stateset_erc8004_list_identities(StateSetHandle handle, const char* filter_json);
extern char* stateset_erc8004_count_identities(StateSetHandle handle, const char* filter_json);
extern int stateset_erc8004_set_identity_metadata(StateSetHandle handle, const char* agent_registry, const char* agent_id, const char* entry_json);
extern char* stateset_erc8004_get_identity_metadata(StateSetHandle handle, const char* agent_registry, const char* agent_id, const char* metadata_key);
extern int stateset_erc8004_delete_identity_metadata(StateSetHandle handle, const char* agent_registry, const char* agent_id, const char* metadata_key);
extern char* stateset_erc8004_give_feedback(StateSetHandle handle, const char* input_json);
extern char* stateset_erc8004_revoke_feedback(StateSetHandle handle, const char* agent_registry, const char* agent_id, const char* client_address, unsigned long long feedback_index);
extern char* stateset_erc8004_read_feedback(StateSetHandle handle, const char* agent_registry, const char* agent_id, const char* client_address, unsigned long long feedback_index);
extern char* stateset_erc8004_read_all_feedback(StateSetHandle handle, const char* filter_json);
extern char* stateset_erc8004_feedback_summary(StateSetHandle handle, const char* input_json);
extern char* stateset_erc8004_append_feedback_response(StateSetHandle handle, const char* input_json);
extern char* stateset_erc8004_feedback_response_count(StateSetHandle handle, const char* input_json);
extern char* stateset_erc8004_feedback_clients(StateSetHandle handle, const char* agent_registry, const char* agent_id);
extern char* stateset_erc8004_last_feedback_index(StateSetHandle handle, const char* agent_registry, const char* agent_id, const char* client_address);
extern char* stateset_erc8004_request_validation(StateSetHandle handle, const char* input_json);
extern char* stateset_erc8004_respond_validation(StateSetHandle handle, const char* request_hash, const char* input_json);
extern char* stateset_erc8004_validation_status(StateSetHandle handle, const char* request_hash);
extern char* stateset_erc8004_validation_summary(StateSetHandle handle, const char* input_json);
extern char* stateset_erc8004_agent_validations(StateSetHandle handle, const char* agent_registry, const char* agent_id);
extern char* stateset_erc8004_validator_requests(StateSetHandle handle, const char* validator_address);

// x402 Payment Protocol, Credit Ledger & Agent Cards
extern char* stateset_x402_create_intent(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_get_intent(StateSetHandle handle, const char* id);
extern char* stateset_x402_sign_intent(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_x402_mark_sequenced(StateSetHandle handle, const char* id, unsigned long long sequence_number, const char* batch_id);
extern char* stateset_x402_mark_settled(StateSetHandle handle, const char* id, const char* tx_hash, unsigned long long block_number);
extern char* stateset_x402_mark_failed(StateSetHandle handle, const char* id, const char* reason);
extern char* stateset_x402_mark_expired(StateSetHandle handle, const char* id);
extern char* stateset_x402_cancel_intent(StateSetHandle handle, const char* id);
extern char* stateset_x402_intents_for_cart(StateSetHandle handle, const char* cart_id);
extern char* stateset_x402_intents_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_x402_get_next_nonce(StateSetHandle handle, const char* payer_address);
extern char* stateset_x402_list_intents(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_count_intents(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_expire_stale_intents(StateSetHandle handle);
extern char* stateset_x402_get_credit_account(StateSetHandle handle, const char* payer_address, const char* asset, const char* network);
extern char* stateset_x402_get_or_create_credit_account(StateSetHandle handle, const char* payer_address, const char* asset, const char* network);
extern char* stateset_x402_get_credit_balance(StateSetHandle handle, const char* payer_address, const char* asset, const char* network);
extern char* stateset_x402_credit_account(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_debit_account(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_list_credit_transactions(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_register_agent(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_get_agent(StateSetHandle handle, const char* id);
extern char* stateset_x402_get_agent_by_wallet(StateSetHandle handle, const char* wallet_address);
extern char* stateset_x402_update_agent(StateSetHandle handle, const char* id, const char* input_json);
extern int stateset_x402_delete_agent(StateSetHandle handle, const char* id);
extern char* stateset_x402_list_agents(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_count_agents(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_verify_agent(StateSetHandle handle, const char* id);
extern char* stateset_x402_suspend_agent(StateSetHandle handle, const char* id, const char* reason);
extern char* stateset_x402_reactivate_agent(StateSetHandle handle, const char* id);
extern char* stateset_x402_discover_agents(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_mark_batched(StateSetHandle handle, const char* id, const char* inclusion_json);
extern char* stateset_x402_intents_by_status(StateSetHandle handle, const char* status);
extern char* stateset_x402_pending_intents(StateSetHandle handle);
extern char* stateset_x402_signed_intents(StateSetHandle handle);
extern char* stateset_x402_settled_intents(StateSetHandle handle);
extern char* stateset_x402_create_cart_payment(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_active_intent_for_cart(StateSetHandle handle, const char* cart_id);
extern int stateset_x402_is_ready_for_settlement(StateSetHandle handle, const char* id);
extern int stateset_x402_has_valid_signature(StateSetHandle handle, const char* id);
extern char* stateset_x402_adjust_credit_balance(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_active_agents(StateSetHandle handle);
extern char* stateset_x402_agents_by_trust_level(StateSetHandle handle, const char* level);
extern char* stateset_x402_verified_agents(StateSetHandle handle);
extern char* stateset_x402_create_quote(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_get_quote(StateSetHandle handle, const char* id);
extern char* stateset_x402_get_quote_by_number(StateSetHandle handle, const char* quote_number);
extern char* stateset_x402_update_quote_status(StateSetHandle handle, const char* id, const char* status);
extern char* stateset_x402_list_quotes(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_count_quotes(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_create_purchase(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_get_purchase(StateSetHandle handle, const char* id);
extern char* stateset_x402_get_purchase_by_number(StateSetHandle handle, const char* purchase_number);
extern char* stateset_x402_update_purchase_status(StateSetHandle handle, const char* id, const char* status);
extern char* stateset_x402_link_purchase_to_order(StateSetHandle handle, const char* purchase_id, const char* order_id);
extern char* stateset_x402_confirm_delivery(StateSetHandle handle, const char* purchase_id, const char* input_json);
extern char* stateset_x402_list_purchases(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_count_purchases(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_create_credit_terms(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_get_credit_terms(StateSetHandle handle, const char* tenant_id, const char* id);
extern char* stateset_x402_list_credit_terms(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_charge_credit_terms(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_record_credit_terms_payment(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_list_credit_terms_entries(StateSetHandle handle, const char* tenant_id, const char* terms_id);
extern char* stateset_x402_send_agent_message(StateSetHandle handle, const char* input_json);
extern char* stateset_x402_get_agent_message(StateSetHandle handle, const char* tenant_id, const char* id);
extern char* stateset_x402_list_agent_messages(StateSetHandle handle, const char* filter_json);
extern char* stateset_x402_acknowledge_agent_message(StateSetHandle handle, const char* tenant_id, const char* id);
extern char* stateset_x402_fail_agent_message(StateSetHandle handle, const char* tenant_id, const char* id, const char* error_msg);

// Vector Search (21/22 = 100% of non-constructor methods)
extern char* stateset_vec_search_products(StateSetHandle handle, const char* api_key, const char* query, unsigned int limit);
extern char* stateset_vec_search_products_by_embedding(StateSetHandle handle, const char* api_key, const char* embedding_json, unsigned int limit);
extern char* stateset_vec_search_customers(StateSetHandle handle, const char* api_key, const char* query, unsigned int limit);
extern char* stateset_vec_search_orders(StateSetHandle handle, const char* api_key, const char* query, unsigned int limit);
extern char* stateset_vec_search_inventory(StateSetHandle handle, const char* api_key, const char* query, unsigned int limit);
extern int stateset_vec_index_product(StateSetHandle handle, const char* api_key, const char* product_id);
extern char* stateset_vec_index_products(StateSetHandle handle, const char* api_key, unsigned int limit);
extern int stateset_vec_unindex_product(StateSetHandle handle, const char* api_key, const char* product_id);
extern int stateset_vec_index_customer(StateSetHandle handle, const char* api_key, const char* customer_id);
extern char* stateset_vec_index_customers(StateSetHandle handle, const char* api_key, unsigned int limit);
extern int stateset_vec_unindex_customer(StateSetHandle handle, const char* api_key, const char* customer_id);
extern int stateset_vec_index_order(StateSetHandle handle, const char* api_key, const char* order_id);
extern char* stateset_vec_index_orders(StateSetHandle handle, const char* api_key, unsigned int limit);
extern int stateset_vec_unindex_order(StateSetHandle handle, const char* api_key, const char* order_id);
extern int stateset_vec_index_inventory_item(StateSetHandle handle, const char* api_key, const char* sku);
extern char* stateset_vec_index_inventory_items(StateSetHandle handle, const char* api_key, unsigned int limit);
extern int stateset_vec_unindex_inventory_item(StateSetHandle handle, const char* api_key, const char* item_id);
extern char* stateset_vec_stats(StateSetHandle handle, const char* api_key);
extern int stateset_vec_is_indexed(StateSetHandle handle, const char* api_key, const char* entity_type, const char* entity_id);
extern char* stateset_vec_clear(StateSetHandle handle, const char* api_key, const char* entity_type);
extern char* stateset_vec_clear_all(StateSetHandle handle, const char* api_key);
extern char* stateset_vec_embed(StateSetHandle handle, const char* api_key, const char* text);
*/
import "C"

import (
	"encoding/json"
	"unsafe"
)

// =============================================================================
// Events & Webhooks API
// =============================================================================

type CreateWebhookInput struct {
	Name       *string           `json:"name,omitempty"`
	URL        string            `json:"url"`
	Secret     *string           `json:"secret,omitempty"`
	EventTypes []string          `json:"event_types,omitempty"`
	Headers    map[string]string `json:"headers,omitempty"`
}

type Webhook struct {
	ID         string            `json:"id"`
	Name       string            `json:"name"`
	URL        string            `json:"url"`
	Secret     *string           `json:"secret,omitempty"`
	EventTypes []string          `json:"event_types"`
	Active     bool              `json:"active"`
	Headers    map[string]string `json:"headers"`
	CreatedAt  string            `json:"created_at"`
}

// EventSubscription receives live in-process CommerceEvent JSON payloads.
type EventSubscription struct {
	id uint64
}

// TryRecv returns the next queued CommerceEvent as raw JSON, or nil if no event is buffered.
func (sub *EventSubscription) TryRecv() (json.RawMessage, error) {
	if sub == nil || sub.id == 0 {
		return nil, nil
	}
	res, err := parseOptionalStorefrontJSON[json.RawMessage](C.stateset_events_try_recv(C.ulonglong(sub.id)))
	if err != nil || res == nil {
		return nil, err
	}
	return *res, nil
}

// Close unsubscribes and frees the native event receiver.
func (sub *EventSubscription) Close() error {
	if sub == nil || sub.id == 0 {
		return nil
	}
	_, err := parseCoreV2Bool(C.stateset_events_unsubscribe(C.ulonglong(sub.id)))
	sub.id = 0
	return err
}

// EventsAPI provides in-process pub/sub event subscriptions and webhook management.
type EventsAPI struct {
	commerce *Commerce
}

func (api *EventsAPI) Subscribe() (*EventSubscription, error) {
	id, err := parseCoreV2Uint64(C.stateset_events_subscribe(api.commerce.handle))
	if err != nil {
		return nil, err
	}
	return &EventSubscription{id: id}, nil
}

func (api *EventsAPI) ListWebhooks() ([]Webhook, error) {
	return parseStorefrontJSONArray[Webhook](C.stateset_events_list_webhooks(api.commerce.handle))
}

func (api *EventsAPI) RegisterWebhook(input CreateWebhookInput) (string, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return "", err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	res, err := parseStorefrontJSON[string](C.stateset_events_register_webhook(api.commerce.handle, cJSON))
	if err != nil {
		return "", err
	}
	return *res, nil
}

func (api *EventsAPI) RegisterWebhookStrict(input CreateWebhookInput) (string, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return "", err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	res, err := parseStorefrontJSON[string](C.stateset_events_register_webhook_strict(api.commerce.handle, cJSON))
	if err != nil {
		return "", err
	}
	return *res, nil
}

func (api *EventsAPI) TryRegisterWebhook(input CreateWebhookInput) (*string, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseOptionalStorefrontJSON[string](C.stateset_events_try_register_webhook(api.commerce.handle, cJSON))
}

func (api *EventsAPI) EmitEvent(eventJSON string) error {
	cJSON := C.CString(eventJSON)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Unit(C.stateset_events_emit_event(api.commerce.handle, cJSON))
}

func (api *EventsAPI) UnregisterWebhook(id string) (bool, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Bool(C.stateset_events_unregister_webhook(api.commerce.handle, cID))
}

func (api *EventsAPI) WebhookDeliveries(id string) ([]json.RawMessage, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[json.RawMessage](C.stateset_events_webhook_deliveries(api.commerce.handle, cID))
}

// =============================================================================
// ERC-8004 Trustless Agents API (26/26 = 100%)
// =============================================================================

type AgentIdentity struct {
	ID                  string  `json:"id"`
	AgentRegistry       string  `json:"agent_registry"`
	AgentID             string  `json:"agent_id"`
	AgentURI            string  `json:"agent_uri"`
	AgentWallet         *string `json:"agent_wallet,omitempty"`
	OwnerAddress        *string `json:"owner_address,omitempty"`
	AgentCardID         *string `json:"agent_card_id,omitempty"`
	Registration        *string `json:"registration,omitempty"`
	RegistrationHash    *string `json:"registration_hash,omitempty"`
	WalletProofType     *string `json:"wallet_proof_type,omitempty"`
	WalletProof         *string `json:"wallet_proof,omitempty"`
	WalletProofChainID  *uint64 `json:"wallet_proof_chain_id,omitempty"`
	WalletProofDeadline *string `json:"wallet_proof_deadline,omitempty"`
	Active              bool    `json:"active"`
	CreatedAt           string  `json:"created_at"`
	UpdatedAt           string  `json:"updated_at"`
}

type CreateAgentIdentityInput struct {
	AgentRegistry       string  `json:"agent_registry"`
	AgentID             string  `json:"agent_id"`
	AgentURI            string  `json:"agent_uri"`
	AgentWallet         *string `json:"agent_wallet,omitempty"`
	OwnerAddress        *string `json:"owner_address,omitempty"`
	AgentCardID         *string `json:"agent_card_id,omitempty"`
	Registration        *string `json:"registration,omitempty"`
	RegistrationHash    *string `json:"registration_hash,omitempty"`
	WalletProofType     *string `json:"wallet_proof_type,omitempty"`
	WalletProof         *string `json:"wallet_proof,omitempty"`
	WalletProofChainID  *uint64 `json:"wallet_proof_chain_id,omitempty"`
	WalletProofDeadline *string `json:"wallet_proof_deadline,omitempty"`
	Active              *bool   `json:"active,omitempty"`
}

type UpdateAgentIdentityInput struct {
	AgentURI            *string `json:"agent_uri,omitempty"`
	AgentWallet         *string `json:"agent_wallet,omitempty"`
	OwnerAddress        *string `json:"owner_address,omitempty"`
	AgentCardID         *string `json:"agent_card_id,omitempty"`
	Registration        *string `json:"registration,omitempty"`
	RegistrationHash    *string `json:"registration_hash,omitempty"`
	WalletProofType     *string `json:"wallet_proof_type,omitempty"`
	WalletProof         *string `json:"wallet_proof,omitempty"`
	WalletProofChainID  *uint64 `json:"wallet_proof_chain_id,omitempty"`
	WalletProofDeadline *string `json:"wallet_proof_deadline,omitempty"`
	Active              *bool   `json:"active,omitempty"`
}

type SetAgentWalletInput struct {
	AgentRegistry string  `json:"agent_registry"`
	AgentID       string  `json:"agent_id"`
	AgentWallet   string  `json:"agent_wallet"`
	ProofType     *string `json:"proof_type,omitempty"`
	Proof         *string `json:"proof,omitempty"`
	ProofChainID  *uint64 `json:"proof_chain_id,omitempty"`
	ProofDeadline *string `json:"proof_deadline,omitempty"`
}

type AgentIdentityFilter struct {
	AgentRegistry *string `json:"agent_registry,omitempty"`
	AgentID       *string `json:"agent_id,omitempty"`
	AgentWallet   *string `json:"agent_wallet,omitempty"`
	OwnerAddress  *string `json:"owner_address,omitempty"`
	AgentCardID   *string `json:"agent_card_id,omitempty"`
	Active        *bool   `json:"active,omitempty"`
	Limit         *uint32 `json:"limit,omitempty"`
	Offset        *uint32 `json:"offset,omitempty"`
}

type AgentMetadataEntry struct {
	MetadataKey   string `json:"metadata_key"`
	MetadataValue []int  `json:"metadata_value"`
}

type AgentFeedback struct {
	ID            string  `json:"id"`
	AgentRegistry string  `json:"agent_registry"`
	AgentID       string  `json:"agent_id"`
	ClientAddress string  `json:"client_address"`
	FeedbackIndex uint64  `json:"feedback_index"`
	Value         int64   `json:"value"`
	ValueDecimals uint8   `json:"value_decimals"`
	Tag1          *string `json:"tag1,omitempty"`
	Tag2          *string `json:"tag2,omitempty"`
	Endpoint      *string `json:"endpoint,omitempty"`
	FeedbackURI   *string `json:"feedback_uri,omitempty"`
	FeedbackHash  *string `json:"feedback_hash,omitempty"`
	IsRevoked     bool    `json:"is_revoked"`
	CreatedAt     string  `json:"created_at"`
	RevokedAt     *string `json:"revoked_at,omitempty"`
}

type CreateAgentFeedbackInput struct {
	AgentRegistry string  `json:"agent_registry"`
	AgentID       string  `json:"agent_id"`
	ClientAddress string  `json:"client_address"`
	Value         int64   `json:"value"`
	ValueDecimals uint8   `json:"value_decimals"`
	Tag1          *string `json:"tag1,omitempty"`
	Tag2          *string `json:"tag2,omitempty"`
	Endpoint      *string `json:"endpoint,omitempty"`
	FeedbackURI   *string `json:"feedback_uri,omitempty"`
	FeedbackHash  *string `json:"feedback_hash,omitempty"`
}

type AgentFeedbackFilter struct {
	AgentRegistry   *string  `json:"agent_registry,omitempty"`
	AgentID         *string  `json:"agent_id,omitempty"`
	ClientAddresses []string `json:"client_addresses,omitempty"`
	Tag1            *string  `json:"tag1,omitempty"`
	Tag2            *string  `json:"tag2,omitempty"`
	IncludeRevoked  *bool    `json:"include_revoked,omitempty"`
	Limit           *uint32  `json:"limit,omitempty"`
	Offset          *uint32  `json:"offset,omitempty"`
}

type FeedbackSummaryInput struct {
	AgentRegistry   string   `json:"agent_registry"`
	AgentID         string   `json:"agent_id"`
	ClientAddresses []string `json:"client_addresses,omitempty"`
	Tag1            *string  `json:"tag1,omitempty"`
	Tag2            *string  `json:"tag2,omitempty"`
}

type FeedbackSummary struct {
	Count                uint64 `json:"count"`
	SummaryValue         int64  `json:"summary_value"`
	SummaryValueDecimals uint8  `json:"summary_value_decimals"`
}

type AgentFeedbackResponse struct {
	ID               string  `json:"id"`
	AgentRegistry    string  `json:"agent_registry"`
	AgentID          string  `json:"agent_id"`
	ClientAddress    string  `json:"client_address"`
	FeedbackIndex    uint64  `json:"feedback_index"`
	ResponderAddress string  `json:"responder_address"`
	ResponseURI      string  `json:"response_uri"`
	ResponseHash     *string `json:"response_hash,omitempty"`
	CreatedAt        string  `json:"created_at"`
}

type CreateAgentFeedbackResponseInput struct {
	AgentRegistry    string  `json:"agent_registry"`
	AgentID          string  `json:"agent_id"`
	ClientAddress    string  `json:"client_address"`
	FeedbackIndex    uint64  `json:"feedback_index"`
	ResponderAddress string  `json:"responder_address"`
	ResponseURI      string  `json:"response_uri"`
	ResponseHash     *string `json:"response_hash,omitempty"`
}

type FeedbackResponseCountInput struct {
	AgentRegistry string   `json:"agent_registry"`
	AgentID       string   `json:"agent_id"`
	ClientAddress string   `json:"client_address"`
	FeedbackIndex uint64   `json:"feedback_index"`
	Responders    []string `json:"responders,omitempty"`
}

type AgentValidationRequest struct {
	RequestHash      string `json:"request_hash"`
	AgentRegistry    string `json:"agent_registry"`
	AgentID          string `json:"agent_id"`
	ValidatorAddress string `json:"validator_address"`
	RequestURI       string `json:"request_uri"`
	CreatedAt        string `json:"created_at"`
}

type CreateAgentValidationRequestInput struct {
	RequestHash      string `json:"request_hash"`
	AgentRegistry    string `json:"agent_registry"`
	AgentID          string `json:"agent_id"`
	ValidatorAddress string `json:"validator_address"`
	RequestURI       string `json:"request_uri"`
}

type AgentValidationResponse struct {
	ID               string  `json:"id"`
	RequestHash      string  `json:"request_hash"`
	AgentRegistry    string  `json:"agent_registry"`
	AgentID          string  `json:"agent_id"`
	ValidatorAddress string  `json:"validator_address"`
	Response         uint8   `json:"response"`
	ResponseURI      *string `json:"response_uri,omitempty"`
	ResponseHash     *string `json:"response_hash,omitempty"`
	Tag              *string `json:"tag,omitempty"`
	CreatedAt        string  `json:"created_at"`
}

type CreateAgentValidationResponseInput struct {
	Response     uint8   `json:"response"`
	ResponseURI  *string `json:"response_uri,omitempty"`
	ResponseHash *string `json:"response_hash,omitempty"`
	Tag          *string `json:"tag,omitempty"`
}

type AgentValidationStatus struct {
	ValidatorAddress string  `json:"validator_address"`
	AgentRegistry    string  `json:"agent_registry"`
	AgentID          string  `json:"agent_id"`
	Response         uint8   `json:"response"`
	ResponseHash     *string `json:"response_hash,omitempty"`
	Tag              *string `json:"tag,omitempty"`
	LastUpdate       string  `json:"last_update"`
}

type ValidationSummaryInput struct {
	AgentRegistry      string   `json:"agent_registry"`
	AgentID            string   `json:"agent_id"`
	ValidatorAddresses []string `json:"validator_addresses,omitempty"`
	Tag                *string  `json:"tag,omitempty"`
}

type ValidationSummary struct {
	Count           uint64 `json:"count"`
	AverageResponse uint8  `json:"average_response"`
}

// Erc8004API provides ERC-8004 trustless agent identity, reputation, and validation operations.
type Erc8004API struct {
	commerce *Commerce
}

func (api *Erc8004API) RegisterIdentity(input CreateAgentIdentityInput) (*AgentIdentity, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AgentIdentity](C.stateset_erc8004_register_identity(api.commerce.handle, cJSON))
}

func (api *Erc8004API) GetIdentity(agentRegistry, agentID string) (*AgentIdentity, error) {
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[AgentIdentity](C.stateset_erc8004_get_identity(api.commerce.handle, cReg, cID))
}

func (api *Erc8004API) GetIdentityByWallet(agentWallet string) (*AgentIdentity, error) {
	cW := C.CString(agentWallet)
	defer C.free(unsafe.Pointer(cW))
	return parseOptionalStorefrontJSON[AgentIdentity](C.stateset_erc8004_get_identity_by_wallet(api.commerce.handle, cW))
}

func (api *Erc8004API) UpdateIdentity(agentRegistry, agentID string, input UpdateAgentIdentityInput) (*AgentIdentity, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AgentIdentity](C.stateset_erc8004_update_identity(api.commerce.handle, cReg, cID, cJSON))
}

func (api *Erc8004API) SetAgentWallet(input SetAgentWalletInput) (*AgentIdentity, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AgentIdentity](C.stateset_erc8004_set_agent_wallet(api.commerce.handle, cJSON))
}

func (api *Erc8004API) ClearAgentWallet(agentRegistry, agentID string) (*AgentIdentity, error) {
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[AgentIdentity](C.stateset_erc8004_clear_agent_wallet(api.commerce.handle, cReg, cID))
}

func (api *Erc8004API) ListIdentities(filter *AgentIdentityFilter) ([]AgentIdentity, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[AgentIdentity](C.stateset_erc8004_list_identities(api.commerce.handle, cJSON))
}

func (api *Erc8004API) CountIdentities(filter *AgentIdentityFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_erc8004_count_identities(api.commerce.handle, cJSON))
}

func (api *Erc8004API) SetIdentityMetadata(agentRegistry, agentID string, entry AgentMetadataEntry) error {
	payload, err := marshalCoreV2JSON(entry)
	if err != nil {
		return err
	}
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Unit(C.stateset_erc8004_set_identity_metadata(api.commerce.handle, cReg, cID, cJSON))
}

func (api *Erc8004API) GetIdentityMetadata(agentRegistry, agentID, metadataKey string) ([]int, error) {
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	cKey := C.CString(metadataKey)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cKey))
	res, err := parseOptionalStorefrontJSON[[]int](C.stateset_erc8004_get_identity_metadata(api.commerce.handle, cReg, cID, cKey))
	if err != nil || res == nil {
		return nil, err
	}
	return *res, nil
}

func (api *Erc8004API) DeleteIdentityMetadata(agentRegistry, agentID, metadataKey string) error {
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	cKey := C.CString(metadataKey)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cKey))
	return parseCoreV2Unit(C.stateset_erc8004_delete_identity_metadata(api.commerce.handle, cReg, cID, cKey))
}

func (api *Erc8004API) GiveFeedback(input CreateAgentFeedbackInput) (*AgentFeedback, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AgentFeedback](C.stateset_erc8004_give_feedback(api.commerce.handle, cJSON))
}

func (api *Erc8004API) RevokeFeedback(agentRegistry, agentID, clientAddress string, feedbackIndex uint64) (*AgentFeedback, error) {
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	cClient := C.CString(clientAddress)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cClient))
	return parseStorefrontJSON[AgentFeedback](C.stateset_erc8004_revoke_feedback(api.commerce.handle, cReg, cID, cClient, C.ulonglong(feedbackIndex)))
}

func (api *Erc8004API) ReadFeedback(agentRegistry, agentID, clientAddress string, feedbackIndex uint64) (*AgentFeedback, error) {
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	cClient := C.CString(clientAddress)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cClient))
	return parseOptionalStorefrontJSON[AgentFeedback](C.stateset_erc8004_read_feedback(api.commerce.handle, cReg, cID, cClient, C.ulonglong(feedbackIndex)))
}

func (api *Erc8004API) ReadAllFeedback(filter *AgentFeedbackFilter) ([]AgentFeedback, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[AgentFeedback](C.stateset_erc8004_read_all_feedback(api.commerce.handle, cJSON))
}

func (api *Erc8004API) FeedbackSummary(input FeedbackSummaryInput) (*FeedbackSummary, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[FeedbackSummary](C.stateset_erc8004_feedback_summary(api.commerce.handle, cJSON))
}

func (api *Erc8004API) AppendFeedbackResponse(input CreateAgentFeedbackResponseInput) (*AgentFeedbackResponse, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AgentFeedbackResponse](C.stateset_erc8004_append_feedback_response(api.commerce.handle, cJSON))
}

func (api *Erc8004API) FeedbackResponseCount(input FeedbackResponseCountInput) (uint64, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_erc8004_feedback_response_count(api.commerce.handle, cJSON))
}

func (api *Erc8004API) FeedbackClients(agentRegistry, agentID string) ([]string, error) {
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[string](C.stateset_erc8004_feedback_clients(api.commerce.handle, cReg, cID))
}

func (api *Erc8004API) LastFeedbackIndex(agentRegistry, agentID, clientAddress string) (uint64, error) {
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	cClient := C.CString(clientAddress)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cClient))
	return parseCoreV2Uint64(C.stateset_erc8004_last_feedback_index(api.commerce.handle, cReg, cID, cClient))
}

func (api *Erc8004API) RequestValidation(input CreateAgentValidationRequestInput) (*AgentValidationRequest, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AgentValidationRequest](C.stateset_erc8004_request_validation(api.commerce.handle, cJSON))
}

func (api *Erc8004API) RespondValidation(requestHash string, input CreateAgentValidationResponseInput) (*AgentValidationResponse, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cHash := C.CString(requestHash)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cHash))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AgentValidationResponse](C.stateset_erc8004_respond_validation(api.commerce.handle, cHash, cJSON))
}

func (api *Erc8004API) ValidationStatus(requestHash string) (*AgentValidationStatus, error) {
	cHash := C.CString(requestHash)
	defer C.free(unsafe.Pointer(cHash))
	return parseOptionalStorefrontJSON[AgentValidationStatus](C.stateset_erc8004_validation_status(api.commerce.handle, cHash))
}

func (api *Erc8004API) ValidationSummary(input ValidationSummaryInput) (*ValidationSummary, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ValidationSummary](C.stateset_erc8004_validation_summary(api.commerce.handle, cJSON))
}

func (api *Erc8004API) AgentValidations(agentRegistry, agentID string) ([]string, error) {
	cReg := C.CString(agentRegistry)
	cID := C.CString(agentID)
	defer C.free(unsafe.Pointer(cReg))
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[string](C.stateset_erc8004_agent_validations(api.commerce.handle, cReg, cID))
}

func (api *Erc8004API) ValidatorRequests(validatorAddress string) ([]string, error) {
	cAddr := C.CString(validatorAddress)
	defer C.free(unsafe.Pointer(cAddr))
	return parseStorefrontJSONArray[string](C.stateset_erc8004_validator_requests(api.commerce.handle, cAddr))
}

// =============================================================================
// x402 Payment Protocol, Credit Ledger & Agent Cards API
// =============================================================================

type X402SignatureBundle struct {
	MlDsa65Signature string `json:"ml_dsa_65_signature"`
}

type X402PublicKeyBundle struct {
	MlDsa65PublicKey string `json:"ml_dsa_65_public_key"`
}

type X402PaymentIntent struct {
	ID                   string               `json:"id"`
	Version              string               `json:"version"`
	Status               string               `json:"status"`
	PayerAddress         string               `json:"payer_address"`
	PayeeAddress         string               `json:"payee_address"`
	Amount               uint64               `json:"amount"`
	AmountDecimal        string               `json:"amount_decimal"`
	Asset                string               `json:"asset"`
	Network              string               `json:"network"`
	ChainID              uint64               `json:"chain_id"`
	TokenAddress         *string              `json:"token_address,omitempty"`
	CreatedAtUnix        uint64               `json:"created_at_unix"`
	ValidUntil           uint64               `json:"valid_until"`
	Nonce                uint64               `json:"nonce"`
	IdempotencyKey       *string              `json:"idempotency_key,omitempty"`
	ResourceURI          *string              `json:"resource_uri,omitempty"`
	ResourceMethod       *string              `json:"resource_method,omitempty"`
	Description          *string              `json:"description,omitempty"`
	CartID               *string              `json:"cart_id,omitempty"`
	OrderID              *string              `json:"order_id,omitempty"`
	InvoiceID            *string              `json:"invoice_id,omitempty"`
	MerchantID           *string              `json:"merchant_id,omitempty"`
	SigningHash          *string              `json:"signing_hash,omitempty"`
	PayerSignatureScheme *string              `json:"payer_signature_scheme,omitempty"`
	PayerSignature       *string              `json:"payer_signature,omitempty"`
	PayerPublicKey       *string              `json:"payer_public_key,omitempty"`
	PayerSignatureBundle *X402SignatureBundle `json:"payer_signature_bundle,omitempty"`
	PayerPublicKeyBundle *X402PublicKeyBundle `json:"payer_public_key_bundle,omitempty"`
	SequenceNumber       *uint64              `json:"sequence_number,omitempty"`
	SequencedAt          *string              `json:"sequenced_at,omitempty"`
	BatchID              *string              `json:"batch_id,omitempty"`
	BatchMerkleRoot      *string              `json:"batch_merkle_root,omitempty"`
	InclusionProof       []string             `json:"inclusion_proof,omitempty"`
	TxHash               *string              `json:"tx_hash,omitempty"`
	BlockNumber          *uint64              `json:"block_number,omitempty"`
	GasUsed              *uint64              `json:"gas_used,omitempty"`
	SettledAt            *string              `json:"settled_at,omitempty"`
	Metadata             *string              `json:"metadata,omitempty"`
	CreatedAt            string               `json:"created_at"`
	UpdatedAt            string               `json:"updated_at"`
}

type CreateX402PaymentIntentInput struct {
	PayerAddress    string  `json:"payer_address"`
	PayeeAddress    string  `json:"payee_address"`
	Amount          uint64  `json:"amount"`
	Asset           string  `json:"asset,omitempty"`
	Network         string  `json:"network,omitempty"`
	Nonce           *uint64 `json:"nonce,omitempty"`
	ValiditySeconds *uint64 `json:"validity_seconds,omitempty"`
	ResourceURI     *string `json:"resource_uri,omitempty"`
	ResourceMethod  *string `json:"resource_method,omitempty"`
	Description     *string `json:"description,omitempty"`
	CartID          *string `json:"cart_id,omitempty"`
	OrderID         *string `json:"order_id,omitempty"`
	InvoiceID       *string `json:"invoice_id,omitempty"`
	MerchantID      *string `json:"merchant_id,omitempty"`
	IdempotencyKey  *string `json:"idempotency_key,omitempty"`
	Metadata        *string `json:"metadata,omitempty"`
	SignatureScheme *string `json:"signature_scheme,omitempty"`
}

type SignX402PaymentIntentInput struct {
	IntentID        *string              `json:"intent_id,omitempty"`
	SignatureScheme *string              `json:"signature_scheme,omitempty"`
	Signature       string               `json:"signature,omitempty"`
	PublicKey       string               `json:"public_key,omitempty"`
	SignatureBundle *X402SignatureBundle `json:"signature_bundle,omitempty"`
	PublicKeyBundle *X402PublicKeyBundle `json:"public_key_bundle,omitempty"`
}

type X402PaymentIntentFilter struct {
	PayerAddress *string `json:"payer_address,omitempty"`
	PayeeAddress *string `json:"payee_address,omitempty"`
	Status       *string `json:"status,omitempty"`
	Network      *string `json:"network,omitempty"`
	Asset        *string `json:"asset,omitempty"`
	OrderID      *string `json:"order_id,omitempty"`
	BatchID      *string `json:"batch_id,omitempty"`
	FromDate     *string `json:"from_date,omitempty"`
	ToDate       *string `json:"to_date,omitempty"`
	Limit        *uint32 `json:"limit,omitempty"`
	Offset       *uint32 `json:"offset,omitempty"`
}

type X402CreditAccount struct {
	ID           string `json:"id"`
	PayerAddress string `json:"payer_address"`
	Asset        string `json:"asset"`
	Network      string `json:"network"`
	Balance      uint64 `json:"balance"`
	CreatedAt    string `json:"created_at"`
	UpdatedAt    string `json:"updated_at"`
}

type X402CreditTransaction struct {
	ID           string  `json:"id"`
	AccountID    string  `json:"account_id"`
	PayerAddress string  `json:"payer_address"`
	Asset        string  `json:"asset"`
	Network      string  `json:"network"`
	Direction    string  `json:"direction"`
	Amount       uint64  `json:"amount"`
	BalanceAfter uint64  `json:"balance_after"`
	Reason       *string `json:"reason,omitempty"`
	ReferenceID  *string `json:"reference_id,omitempty"`
	Metadata     *string `json:"metadata,omitempty"`
	CreatedAt    string  `json:"created_at"`
}

type X402CreditAdjustInput struct {
	PayerAddress string  `json:"payer_address"`
	Asset        string  `json:"asset,omitempty"`
	Network      string  `json:"network,omitempty"`
	Amount       uint64  `json:"amount"`
	Reason       *string `json:"reason,omitempty"`
	ReferenceID  *string `json:"reference_id,omitempty"`
	Metadata     *string `json:"metadata,omitempty"`
}

type X402CreditTransactionFilter struct {
	PayerAddress *string `json:"payer_address,omitempty"`
	Asset        *string `json:"asset,omitempty"`
	Network      *string `json:"network,omitempty"`
	Direction    *string `json:"direction,omitempty"`
	Limit        *uint32 `json:"limit,omitempty"`
	Offset       *uint32 `json:"offset,omitempty"`
}

type AgentCard struct {
	ID                   string   `json:"id"`
	Name                 string   `json:"name"`
	Description          *string  `json:"description,omitempty"`
	WalletAddress        string   `json:"wallet_address"`
	PublicKey            string   `json:"public_key"`
	SupportedNetworks    []string `json:"supported_networks"`
	SupportedAssets      []string `json:"supported_assets"`
	A2ASkills            []string `json:"a2a_skills"`
	TrustLevel           string   `json:"trust_level"`
	VerifiedAt           *string  `json:"verified_at,omitempty"`
	VerificationMethod   *string  `json:"verification_method,omitempty"`
	EndpointURL          *string  `json:"endpoint_url,omitempty"`
	EndpointProtocol     *string  `json:"endpoint_protocol,omitempty"`
	MerchantID           *string  `json:"merchant_id,omitempty"`
	MerchantName         *string  `json:"merchant_name,omitempty"`
	BusinessCategory     *string  `json:"business_category,omitempty"`
	MaxTransactionAmount *uint64  `json:"max_transaction_amount,omitempty"`
	DailyVolumeLimit     *uint64  `json:"daily_volume_limit,omitempty"`
	RequiresKYC          bool     `json:"requires_kyc"`
	Active               bool     `json:"active"`
	SuspendedAt          *string  `json:"suspended_at,omitempty"`
	SuspensionReason     *string  `json:"suspension_reason,omitempty"`
	Metadata             *string  `json:"metadata,omitempty"`
	CreatedAt            string   `json:"created_at"`
	UpdatedAt            string   `json:"updated_at"`
}

type CreateAgentCardInput struct {
	Name                 string   `json:"name"`
	Description          *string  `json:"description,omitempty"`
	WalletAddress        string   `json:"wallet_address"`
	PublicKey            string   `json:"public_key"`
	SupportedNetworks    []string `json:"supported_networks,omitempty"`
	SupportedAssets      []string `json:"supported_assets,omitempty"`
	A2ASkills            []string `json:"a2a_skills,omitempty"`
	TrustLevel           *string  `json:"trust_level,omitempty"`
	EndpointURL          *string  `json:"endpoint_url,omitempty"`
	EndpointProtocol     *string  `json:"endpoint_protocol,omitempty"`
	MerchantID           *string  `json:"merchant_id,omitempty"`
	MerchantName         *string  `json:"merchant_name,omitempty"`
	BusinessCategory     *string  `json:"business_category,omitempty"`
	MaxTransactionAmount *uint64  `json:"max_transaction_amount,omitempty"`
	DailyVolumeLimit     *uint64  `json:"daily_volume_limit,omitempty"`
	RequiresKYC          *bool    `json:"requires_kyc,omitempty"`
	Metadata             *string  `json:"metadata,omitempty"`
}

type UpdateAgentCardInput struct {
	Name                 *string  `json:"name,omitempty"`
	Description          *string  `json:"description,omitempty"`
	SupportedNetworks    []string `json:"supported_networks,omitempty"`
	SupportedAssets      []string `json:"supported_assets,omitempty"`
	A2ASkills            []string `json:"a2a_skills,omitempty"`
	TrustLevel           *string  `json:"trust_level,omitempty"`
	EndpointURL          *string  `json:"endpoint_url,omitempty"`
	EndpointProtocol     *string  `json:"endpoint_protocol,omitempty"`
	MerchantID           *string  `json:"merchant_id,omitempty"`
	MerchantName         *string  `json:"merchant_name,omitempty"`
	BusinessCategory     *string  `json:"business_category,omitempty"`
	MaxTransactionAmount *uint64  `json:"max_transaction_amount,omitempty"`
	DailyVolumeLimit     *uint64  `json:"daily_volume_limit,omitempty"`
	RequiresKYC          *bool    `json:"requires_kyc,omitempty"`
	Active               *bool    `json:"active,omitempty"`
	Metadata             *string  `json:"metadata,omitempty"`
}

type AgentCardFilter struct {
	WalletAddress *string `json:"wallet_address,omitempty"`
	TrustLevel    *string `json:"trust_level,omitempty"`
	MinTrustLevel *string `json:"min_trust_level,omitempty"`
	Network       *string `json:"network,omitempty"`
	Asset         *string `json:"asset,omitempty"`
	Skill         *string `json:"skill,omitempty"`
	Active        *bool   `json:"active,omitempty"`
	MerchantID    *string `json:"merchant_id,omitempty"`
	Limit         *uint32 `json:"limit,omitempty"`
	Offset        *uint32 `json:"offset,omitempty"`
}

type DiscoverAgentsInput struct {
	Network       *string `json:"network,omitempty"`
	Asset         *string `json:"asset,omitempty"`
	Skill         *string `json:"skill,omitempty"`
	MinTrustLevel *string `json:"min_trust_level,omitempty"`
}

// X402API provides x402 payment intents, metered credit ledgers, and agent discovery.
type X402API struct {
	commerce *Commerce
}

func (api *X402API) CreateIntent(input CreateX402PaymentIntentInput) (*X402PaymentIntent, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[X402PaymentIntent](C.stateset_x402_create_intent(api.commerce.handle, cJSON))
}

func (api *X402API) GetIntent(id string) (*X402PaymentIntent, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[X402PaymentIntent](C.stateset_x402_get_intent(api.commerce.handle, cID))
}

func (api *X402API) SignIntent(id string, input SignX402PaymentIntentInput) (*X402PaymentIntent, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[X402PaymentIntent](C.stateset_x402_sign_intent(api.commerce.handle, cID, cJSON))
}

func (api *X402API) MarkSequenced(id string, sequenceNumber uint64, batchID string) (*X402PaymentIntent, error) {
	cID := C.CString(id)
	cBatch := C.CString(batchID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cBatch))
	return parseStorefrontJSON[X402PaymentIntent](C.stateset_x402_mark_sequenced(api.commerce.handle, cID, C.ulonglong(sequenceNumber), cBatch))
}

func (api *X402API) MarkSettled(id, txHash string, blockNumber uint64) (*X402PaymentIntent, error) {
	cID := C.CString(id)
	cHash := C.CString(txHash)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cHash))
	return parseStorefrontJSON[X402PaymentIntent](C.stateset_x402_mark_settled(api.commerce.handle, cID, cHash, C.ulonglong(blockNumber)))
}

func (api *X402API) MarkFailed(id, reason string) (*X402PaymentIntent, error) {
	cID := C.CString(id)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[X402PaymentIntent](C.stateset_x402_mark_failed(api.commerce.handle, cID, cReason))
}

func (api *X402API) MarkExpired(id string) (*X402PaymentIntent, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[X402PaymentIntent](C.stateset_x402_mark_expired(api.commerce.handle, cID))
}

func (api *X402API) CancelIntent(id string) (*X402PaymentIntent, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[X402PaymentIntent](C.stateset_x402_cancel_intent(api.commerce.handle, cID))
}

func (api *X402API) IntentsForCart(cartID string) ([]X402PaymentIntent, error) {
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[X402PaymentIntent](C.stateset_x402_intents_for_cart(api.commerce.handle, cID))
}

func (api *X402API) IntentsForOrder(orderID string) ([]X402PaymentIntent, error) {
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[X402PaymentIntent](C.stateset_x402_intents_for_order(api.commerce.handle, cID))
}

func (api *X402API) GetNextNonce(payerAddress string) (uint64, error) {
	cPayer := C.CString(payerAddress)
	defer C.free(unsafe.Pointer(cPayer))
	return parseCoreV2Uint64(C.stateset_x402_get_next_nonce(api.commerce.handle, cPayer))
}

func (api *X402API) ListIntents(filter *X402PaymentIntentFilter) ([]X402PaymentIntent, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[X402PaymentIntent](C.stateset_x402_list_intents(api.commerce.handle, cJSON))
}

func (api *X402API) CountIntents(filter *X402PaymentIntentFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_x402_count_intents(api.commerce.handle, cJSON))
}

func (api *X402API) ExpireStaleIntents() (uint64, error) {
	return parseCoreV2Uint64(C.stateset_x402_expire_stale_intents(api.commerce.handle))
}

func (api *X402API) GetCreditAccount(payerAddress, asset, network string) (*X402CreditAccount, error) {
	cPayer := C.CString(payerAddress)
	cAsset := C.CString(asset)
	cNet := C.CString(network)
	defer C.free(unsafe.Pointer(cPayer))
	defer C.free(unsafe.Pointer(cAsset))
	defer C.free(unsafe.Pointer(cNet))
	return parseOptionalStorefrontJSON[X402CreditAccount](C.stateset_x402_get_credit_account(api.commerce.handle, cPayer, cAsset, cNet))
}

func (api *X402API) GetOrCreateCreditAccount(payerAddress, asset, network string) (*X402CreditAccount, error) {
	cPayer := C.CString(payerAddress)
	cAsset := C.CString(asset)
	cNet := C.CString(network)
	defer C.free(unsafe.Pointer(cPayer))
	defer C.free(unsafe.Pointer(cAsset))
	defer C.free(unsafe.Pointer(cNet))
	return parseStorefrontJSON[X402CreditAccount](C.stateset_x402_get_or_create_credit_account(api.commerce.handle, cPayer, cAsset, cNet))
}

func (api *X402API) GetCreditBalance(payerAddress, asset, network string) (uint64, error) {
	cPayer := C.CString(payerAddress)
	cAsset := C.CString(asset)
	cNet := C.CString(network)
	defer C.free(unsafe.Pointer(cPayer))
	defer C.free(unsafe.Pointer(cAsset))
	defer C.free(unsafe.Pointer(cNet))
	return parseCoreV2Uint64(C.stateset_x402_get_credit_balance(api.commerce.handle, cPayer, cAsset, cNet))
}

func (api *X402API) CreditAccount(input X402CreditAdjustInput) (*X402CreditTransaction, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[X402CreditTransaction](C.stateset_x402_credit_account(api.commerce.handle, cJSON))
}

func (api *X402API) DebitAccount(input X402CreditAdjustInput) (*X402CreditTransaction, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[X402CreditTransaction](C.stateset_x402_debit_account(api.commerce.handle, cJSON))
}

func (api *X402API) ListCreditTransactions(filter *X402CreditTransactionFilter) ([]X402CreditTransaction, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[X402CreditTransaction](C.stateset_x402_list_credit_transactions(api.commerce.handle, cJSON))
}

func (api *X402API) RegisterAgent(input CreateAgentCardInput) (*AgentCard, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AgentCard](C.stateset_x402_register_agent(api.commerce.handle, cJSON))
}

func (api *X402API) GetAgent(id string) (*AgentCard, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[AgentCard](C.stateset_x402_get_agent(api.commerce.handle, cID))
}

func (api *X402API) GetAgentByWallet(walletAddress string) (*AgentCard, error) {
	cW := C.CString(walletAddress)
	defer C.free(unsafe.Pointer(cW))
	return parseOptionalStorefrontJSON[AgentCard](C.stateset_x402_get_agent_by_wallet(api.commerce.handle, cW))
}

func (api *X402API) UpdateAgent(id string, input UpdateAgentCardInput) (*AgentCard, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AgentCard](C.stateset_x402_update_agent(api.commerce.handle, cID, cJSON))
}

func (api *X402API) DeleteAgent(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_x402_delete_agent(api.commerce.handle, cID))
}

func (api *X402API) ListAgents(filter *AgentCardFilter) ([]AgentCard, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[AgentCard](C.stateset_x402_list_agents(api.commerce.handle, cJSON))
}

func (api *X402API) CountAgents(filter *AgentCardFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_x402_count_agents(api.commerce.handle, cJSON))
}

func (api *X402API) VerifyAgent(id string) (*AgentCard, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[AgentCard](C.stateset_x402_verify_agent(api.commerce.handle, cID))
}

func (api *X402API) SuspendAgent(id, reason string) (*AgentCard, error) {
	cID := C.CString(id)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[AgentCard](C.stateset_x402_suspend_agent(api.commerce.handle, cID, cReason))
}

func (api *X402API) ReactivateAgent(id string) (*AgentCard, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[AgentCard](C.stateset_x402_reactivate_agent(api.commerce.handle, cID))
}

func (api *X402API) DiscoverAgents(input *DiscoverAgentsInput) ([]AgentCard, error) {
	payload, err := marshalCoreV2OptionalJSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[AgentCard](C.stateset_x402_discover_agents(api.commerce.handle, cJSON))
}

// X402BatchInclusion carries Merkle inclusion proof evidence for MarkBatched.
type X402BatchInclusion struct {
	MerkleRoot     string   `json:"merkle_root"`
	InclusionProof []string `json:"inclusion_proof"`
	LeafIndex      uint32   `json:"leaf_index"`
	TotalLeaves    uint32   `json:"total_leaves"`
}

// CreateCartPaymentInput creates an x402 payment intent reconciled against a cart.
// Amount is an exact base-10 decimal string (e.g. "100.00").
type CreateCartPaymentInput struct {
	CartID       string `json:"cart_id"`
	PayerAddress string `json:"payer_address"`
	PayeeAddress string `json:"payee_address"`
	Amount       string `json:"amount"`
	Network      string `json:"network,omitempty"`
	Asset        string `json:"asset,omitempty"`
}

// X402CreditAdjustmentInput applies a credit or debit ledger adjustment.
type X402CreditAdjustmentInput struct {
	PayerAddress string  `json:"payer_address"`
	Asset        string  `json:"asset"`
	Network      string  `json:"network"`
	Direction    string  `json:"direction"`
	Amount       uint64  `json:"amount"`
	Reason       *string `json:"reason,omitempty"`
	ReferenceID  *string `json:"reference_id,omitempty"`
	Metadata     *string `json:"metadata,omitempty"`
}

// QuotedItem represents an A2A quoted line item with exact decimal pricing strings.
type QuotedItem struct {
	LineNumber   uint32  `json:"line_number"`
	SKU          *string `json:"sku,omitempty"`
	Name         string  `json:"name"`
	Quantity     int32   `json:"quantity"`
	UnitPrice    string  `json:"unit_price"`
	Total        string  `json:"total"`
	Availability string  `json:"availability"`
	LeadTimeDays *int32  `json:"lead_time_days,omitempty"`
}

// A2AQuote represents a persisted agent-to-agent quote.
type A2AQuote struct {
	ID              string       `json:"id"`
	QuoteNumber     string       `json:"quote_number"`
	Status          string       `json:"status"`
	BuyerAgentID    string       `json:"buyer_agent_id"`
	SellerAgentID   string       `json:"seller_agent_id"`
	Items           []QuotedItem `json:"items"`
	Subtotal        string       `json:"subtotal"`
	TaxAmount       string       `json:"tax_amount"`
	ShippingAmount  string       `json:"shipping_amount"`
	DiscountAmount  string       `json:"discount_amount"`
	Total           string       `json:"total"`
	Currency        string       `json:"currency"`
	PaymentNetwork  *string      `json:"payment_network,omitempty"`
	PaymentAsset    *string      `json:"payment_asset,omitempty"`
	ShippingAddress *CartAddress `json:"shipping_address,omitempty"`
	ValidUntil      string       `json:"valid_until"`
	PurchaseID      *string      `json:"purchase_id,omitempty"`
	PaymentIntentID *string      `json:"payment_intent_id,omitempty"`
	Notes           *string      `json:"notes,omitempty"`
	Metadata        *string      `json:"metadata,omitempty"`
	CreatedAt       string       `json:"created_at"`
	UpdatedAt       string       `json:"updated_at"`
}

// CreateA2AQuoteInput defines parameters for creating a persisted A2A quote.
type CreateA2AQuoteInput struct {
	BuyerAgentID    string       `json:"buyer_agent_id"`
	SellerAgentID   string       `json:"seller_agent_id"`
	Items           []QuotedItem `json:"items"`
	Subtotal        string       `json:"subtotal"`
	TaxAmount       *string      `json:"tax_amount,omitempty"`
	ShippingAmount  *string      `json:"shipping_amount,omitempty"`
	DiscountAmount  *string      `json:"discount_amount,omitempty"`
	Total           string       `json:"total"`
	Currency        *string      `json:"currency,omitempty"`
	PaymentNetwork  *string      `json:"payment_network,omitempty"`
	PaymentAsset    *string      `json:"payment_asset,omitempty"`
	ShippingAddress *CartAddress `json:"shipping_address,omitempty"`
	ValidUntil      string       `json:"valid_until"`
	Notes           *string      `json:"notes,omitempty"`
	Metadata        *string      `json:"metadata,omitempty"`
}

// A2AQuoteFilter filters persisted A2A quotes.
type A2AQuoteFilter struct {
	BuyerAgentID  *string `json:"buyer_agent_id,omitempty"`
	SellerAgentID *string `json:"seller_agent_id,omitempty"`
	Status        *string `json:"status,omitempty"`
	FromDate      *string `json:"from_date,omitempty"`
	ToDate        *string `json:"to_date,omitempty"`
	Limit         *uint32 `json:"limit,omitempty"`
	Offset        *uint32 `json:"offset,omitempty"`
}

// A2APurchase represents a persisted agent-to-agent purchase.
type A2APurchase struct {
	ID                            string       `json:"id"`
	PurchaseNumber                string       `json:"purchase_number"`
	Status                        string       `json:"status"`
	BuyerAgentID                  string       `json:"buyer_agent_id"`
	SellerAgentID                 string       `json:"seller_agent_id"`
	QuoteID                       *string      `json:"quote_id,omitempty"`
	CartID                        *string      `json:"cart_id,omitempty"`
	OrderID                       *string      `json:"order_id,omitempty"`
	PaymentIntentID               *string      `json:"payment_intent_id,omitempty"`
	Items                         []QuotedItem `json:"items"`
	Total                         string       `json:"total"`
	Currency                      string       `json:"currency"`
	FulfillmentType               *string      `json:"fulfillment_type,omitempty"`
	TrackingInfo                  *string      `json:"tracking_info,omitempty"`
	DeliveredAt                   *string      `json:"delivered_at,omitempty"`
	DeliveryConfirmedAt           *string      `json:"delivery_confirmed_at,omitempty"`
	DeliveryConfirmationSignature *string      `json:"delivery_confirmation_signature,omitempty"`
	BuyerRating                   *uint8       `json:"buyer_rating,omitempty"`
	BuyerFeedback                 *string      `json:"buyer_feedback,omitempty"`
	SellerRating                  *uint8       `json:"seller_rating,omitempty"`
	SellerFeedback                *string      `json:"seller_feedback,omitempty"`
	Notes                         *string      `json:"notes,omitempty"`
	Metadata                      *string      `json:"metadata,omitempty"`
	CreatedAt                     string       `json:"created_at"`
	UpdatedAt                     string       `json:"updated_at"`
}

// CreateA2APurchaseInput defines parameters for creating a persisted A2A purchase.
type CreateA2APurchaseInput struct {
	BuyerAgentID    string       `json:"buyer_agent_id"`
	SellerAgentID   string       `json:"seller_agent_id"`
	QuoteID         *string      `json:"quote_id,omitempty"`
	PaymentIntentID *string      `json:"payment_intent_id,omitempty"`
	Items           []QuotedItem `json:"items"`
	Total           string       `json:"total"`
	Currency        *string      `json:"currency,omitempty"`
	FulfillmentType *string      `json:"fulfillment_type,omitempty"`
	Notes           *string      `json:"notes,omitempty"`
	Metadata        *string      `json:"metadata,omitempty"`
}

// A2APurchaseFilter filters persisted A2A purchases.
type A2APurchaseFilter struct {
	BuyerAgentID  *string `json:"buyer_agent_id,omitempty"`
	SellerAgentID *string `json:"seller_agent_id,omitempty"`
	Status        *string `json:"status,omitempty"`
	OrderID       *string `json:"order_id,omitempty"`
	FromDate      *string `json:"from_date,omitempty"`
	ToDate        *string `json:"to_date,omitempty"`
	Limit         *uint32 `json:"limit,omitempty"`
	Offset        *uint32 `json:"offset,omitempty"`
}

// ConfirmA2ADeliveryInput confirms delivery of an A2A purchase.
type ConfirmA2ADeliveryInput struct {
	Signature string  `json:"signature"`
	Rating    *uint8  `json:"rating,omitempty"`
	Feedback  *string `json:"feedback,omitempty"`
}

// A2ACreditTerms represents a durable, tenant-scoped net credit line between agents.
type A2ACreditTerms struct {
	ID                 string `json:"id"`
	TenantID           string `json:"tenant_id"`
	CreditorAgentID    string `json:"creditor_agent_id"`
	DebtorAgentID      string `json:"debtor_agent_id"`
	CreditLimit        string `json:"credit_limit"`
	OutstandingBalance string `json:"outstanding_balance"`
	Currency           string `json:"currency"`
	PaymentTerms       string `json:"payment_terms"`
	Status             string `json:"status"`
	MinTrustTier       string `json:"min_trust_tier"`
	CreatedAt          string `json:"created_at"`
	UpdatedAt          string `json:"updated_at"`
}

// CreateA2ACreditTermsInput opens a tenant-scoped credit line between two agents.
type CreateA2ACreditTermsInput struct {
	TenantID        string  `json:"tenant_id"`
	CreditorAgentID string  `json:"creditor_agent_id"`
	DebtorAgentID   string  `json:"debtor_agent_id"`
	CreditLimit     string  `json:"credit_limit"`
	Currency        *string `json:"currency,omitempty"`
	PaymentTerms    *string `json:"payment_terms,omitempty"`
	MinTrustTier    *string `json:"min_trust_tier,omitempty"`
}

// A2ACreditTermsFilter filters credit lines within a tenant.
type A2ACreditTermsFilter struct {
	TenantID        string  `json:"tenant_id"`
	CreditorAgentID *string `json:"creditor_agent_id,omitempty"`
	DebtorAgentID   *string `json:"debtor_agent_id,omitempty"`
	Status          *string `json:"status,omitempty"`
	Limit           *uint32 `json:"limit,omitempty"`
	Offset          *uint32 `json:"offset,omitempty"`
}

// A2ACreditEntry represents one journal entry on an A2A credit line.
type A2ACreditEntry struct {
	ID           string  `json:"id"`
	TermsID      string  `json:"terms_id"`
	TenantID     string  `json:"tenant_id"`
	EntryType    string  `json:"entry_type"`
	Amount       string  `json:"amount"`
	BalanceAfter string  `json:"balance_after"`
	ReferenceID  *string `json:"reference_id,omitempty"`
	Notes        *string `json:"notes,omitempty"`
	DueDate      *string `json:"due_date,omitempty"`
	CreatedAt    string  `json:"created_at"`
}

// A2ACreditMovementInput records a charge or payment against an A2A credit line.
type A2ACreditMovementInput struct {
	TenantID    string  `json:"tenant_id"`
	TermsID     string  `json:"terms_id"`
	Amount      string  `json:"amount"`
	ReferenceID *string `json:"reference_id,omitempty"`
	Notes       *string `json:"notes,omitempty"`
}

// A2ACreditMovementResult returns the updated credit line alongside the newly created journal entry.
type A2ACreditMovementResult struct {
	Terms A2ACreditTerms `json:"terms"`
	Entry A2ACreditEntry `json:"entry"`
}

// A2AAgentMessage represents a durable, sequenced message in an agent conversation.
type A2AAgentMessage struct {
	ID             string          `json:"id"`
	TenantID       string          `json:"tenant_id"`
	ConversationID string          `json:"conversation_id"`
	FromAgentID    string          `json:"from_agent_id"`
	ToAgentID      string          `json:"to_agent_id"`
	MessageType    string          `json:"message_type"`
	Payload        json.RawMessage `json:"payload"`
	Status         string          `json:"status"`
	SequenceNumber uint64          `json:"sequence_number"`
	Attempts       uint32          `json:"attempts"`
	MaxAttempts    uint32          `json:"max_attempts"`
	NextRetryAt    *string         `json:"next_retry_at,omitempty"`
	AcknowledgedAt *string         `json:"acknowledged_at,omitempty"`
	Error          *string         `json:"error,omitempty"`
	CreatedAt      string          `json:"created_at"`
}

// SendA2AAgentMessageInput sends a durable message between two agents.
type SendA2AAgentMessageInput struct {
	TenantID       string          `json:"tenant_id"`
	ConversationID *string         `json:"conversation_id,omitempty"`
	FromAgentID    string          `json:"from_agent_id"`
	ToAgentID      string          `json:"to_agent_id"`
	MessageType    string          `json:"message_type"`
	Payload        json.RawMessage `json:"payload"`
	MaxAttempts    *uint32         `json:"max_attempts,omitempty"`
}

// A2AAgentMessageFilter filters durable agent messages within a tenant.
type A2AAgentMessageFilter struct {
	TenantID       string  `json:"tenant_id"`
	ConversationID *string `json:"conversation_id,omitempty"`
	ToAgentID      *string `json:"to_agent_id,omitempty"`
	FromAgentID    *string `json:"from_agent_id,omitempty"`
	Status         *string `json:"status,omitempty"`
	Limit          *uint32 `json:"limit,omitempty"`
	Offset         *uint32 `json:"offset,omitempty"`
}

func (api *X402API) MarkBatched(id string, inclusion X402BatchInclusion) (*X402PaymentIntent, error) {
	payload, err := marshalCoreV2JSON(inclusion)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[X402PaymentIntent](C.stateset_x402_mark_batched(api.commerce.handle, cID, cJSON))
}

func (api *X402API) IntentsByStatus(status string) ([]X402PaymentIntent, error) {
	cStatus := C.CString(status)
	defer C.free(unsafe.Pointer(cStatus))
	return parseStorefrontJSONArray[X402PaymentIntent](C.stateset_x402_intents_by_status(api.commerce.handle, cStatus))
}

func (api *X402API) PendingIntents() ([]X402PaymentIntent, error) {
	return parseStorefrontJSONArray[X402PaymentIntent](C.stateset_x402_pending_intents(api.commerce.handle))
}

func (api *X402API) SignedIntents() ([]X402PaymentIntent, error) {
	return parseStorefrontJSONArray[X402PaymentIntent](C.stateset_x402_signed_intents(api.commerce.handle))
}

func (api *X402API) SettledIntents() ([]X402PaymentIntent, error) {
	return parseStorefrontJSONArray[X402PaymentIntent](C.stateset_x402_settled_intents(api.commerce.handle))
}

func (api *X402API) CreateCartPayment(input CreateCartPaymentInput) (*X402PaymentIntent, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[X402PaymentIntent](C.stateset_x402_create_cart_payment(api.commerce.handle, cJSON))
}

func (api *X402API) ActiveIntentForCart(cartID string) (*X402PaymentIntent, error) {
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[X402PaymentIntent](C.stateset_x402_active_intent_for_cart(api.commerce.handle, cID))
}

func (api *X402API) IsReadyForSettlement(id string) (bool, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Bool(C.stateset_x402_is_ready_for_settlement(api.commerce.handle, cID))
}

func (api *X402API) HasValidSignature(id string) (bool, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Bool(C.stateset_x402_has_valid_signature(api.commerce.handle, cID))
}

func (api *X402API) AdjustCreditBalance(input X402CreditAdjustmentInput) (*X402CreditTransaction, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[X402CreditTransaction](C.stateset_x402_adjust_credit_balance(api.commerce.handle, cJSON))
}

func (api *X402API) ActiveAgents() ([]AgentCard, error) {
	return parseStorefrontJSONArray[AgentCard](C.stateset_x402_active_agents(api.commerce.handle))
}

func (api *X402API) AgentsByTrustLevel(level string) ([]AgentCard, error) {
	cLevel := C.CString(level)
	defer C.free(unsafe.Pointer(cLevel))
	return parseStorefrontJSONArray[AgentCard](C.stateset_x402_agents_by_trust_level(api.commerce.handle, cLevel))
}

func (api *X402API) VerifiedAgents() ([]AgentCard, error) {
	return parseStorefrontJSONArray[AgentCard](C.stateset_x402_verified_agents(api.commerce.handle))
}

func (api *X402API) CreateQuote(input CreateA2AQuoteInput) (*A2AQuote, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[A2AQuote](C.stateset_x402_create_quote(api.commerce.handle, cJSON))
}

func (api *X402API) GetQuote(id string) (*A2AQuote, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[A2AQuote](C.stateset_x402_get_quote(api.commerce.handle, cID))
}

func (api *X402API) GetQuoteByNumber(quoteNumber string) (*A2AQuote, error) {
	cNum := C.CString(quoteNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[A2AQuote](C.stateset_x402_get_quote_by_number(api.commerce.handle, cNum))
}

func (api *X402API) UpdateQuoteStatus(id, status string) (*A2AQuote, error) {
	cID := C.CString(id)
	cStatus := C.CString(status)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cStatus))
	return parseStorefrontJSON[A2AQuote](C.stateset_x402_update_quote_status(api.commerce.handle, cID, cStatus))
}

func (api *X402API) ListQuotes(filter *A2AQuoteFilter) ([]A2AQuote, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[A2AQuote](C.stateset_x402_list_quotes(api.commerce.handle, cJSON))
}

func (api *X402API) CountQuotes(filter *A2AQuoteFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_x402_count_quotes(api.commerce.handle, cJSON))
}

func (api *X402API) CreatePurchase(input CreateA2APurchaseInput) (*A2APurchase, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[A2APurchase](C.stateset_x402_create_purchase(api.commerce.handle, cJSON))
}

func (api *X402API) GetPurchase(id string) (*A2APurchase, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[A2APurchase](C.stateset_x402_get_purchase(api.commerce.handle, cID))
}

func (api *X402API) GetPurchaseByNumber(purchaseNumber string) (*A2APurchase, error) {
	cNum := C.CString(purchaseNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[A2APurchase](C.stateset_x402_get_purchase_by_number(api.commerce.handle, cNum))
}

func (api *X402API) UpdatePurchaseStatus(id, status string) (*A2APurchase, error) {
	cID := C.CString(id)
	cStatus := C.CString(status)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cStatus))
	return parseStorefrontJSON[A2APurchase](C.stateset_x402_update_purchase_status(api.commerce.handle, cID, cStatus))
}

func (api *X402API) LinkPurchaseToOrder(purchaseID, orderID string) (*A2APurchase, error) {
	cPID := C.CString(purchaseID)
	cOID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cPID))
	defer C.free(unsafe.Pointer(cOID))
	return parseStorefrontJSON[A2APurchase](C.stateset_x402_link_purchase_to_order(api.commerce.handle, cPID, cOID))
}

func (api *X402API) ConfirmDelivery(purchaseID string, input ConfirmA2ADeliveryInput) (*A2APurchase, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cPID := C.CString(purchaseID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cPID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[A2APurchase](C.stateset_x402_confirm_delivery(api.commerce.handle, cPID, cJSON))
}

func (api *X402API) ListPurchases(filter *A2APurchaseFilter) ([]A2APurchase, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[A2APurchase](C.stateset_x402_list_purchases(api.commerce.handle, cJSON))
}

func (api *X402API) CountPurchases(filter *A2APurchaseFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_x402_count_purchases(api.commerce.handle, cJSON))
}

func (api *X402API) CreateCreditTerms(input CreateA2ACreditTermsInput) (*A2ACreditTerms, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[A2ACreditTerms](C.stateset_x402_create_credit_terms(api.commerce.handle, cJSON))
}

func (api *X402API) GetCreditTerms(tenantID, id string) (*A2ACreditTerms, error) {
	cTenant := C.CString(tenantID)
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cTenant))
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[A2ACreditTerms](C.stateset_x402_get_credit_terms(api.commerce.handle, cTenant, cID))
}

func (api *X402API) ListCreditTerms(filter A2ACreditTermsFilter) ([]A2ACreditTerms, error) {
	payload, err := marshalCoreV2JSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[A2ACreditTerms](C.stateset_x402_list_credit_terms(api.commerce.handle, cJSON))
}

func (api *X402API) ChargeCreditTerms(input A2ACreditMovementInput) (*A2ACreditMovementResult, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[A2ACreditMovementResult](C.stateset_x402_charge_credit_terms(api.commerce.handle, cJSON))
}

func (api *X402API) RecordCreditTermsPayment(input A2ACreditMovementInput) (*A2ACreditMovementResult, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[A2ACreditMovementResult](C.stateset_x402_record_credit_terms_payment(api.commerce.handle, cJSON))
}

func (api *X402API) ListCreditTermsEntries(tenantID, termsID string) ([]A2ACreditEntry, error) {
	cTenant := C.CString(tenantID)
	cTID := C.CString(termsID)
	defer C.free(unsafe.Pointer(cTenant))
	defer C.free(unsafe.Pointer(cTID))
	return parseStorefrontJSONArray[A2ACreditEntry](C.stateset_x402_list_credit_terms_entries(api.commerce.handle, cTenant, cTID))
}

func (api *X402API) SendAgentMessage(input SendA2AAgentMessageInput) (*A2AAgentMessage, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[A2AAgentMessage](C.stateset_x402_send_agent_message(api.commerce.handle, cJSON))
}

func (api *X402API) GetAgentMessage(tenantID, id string) (*A2AAgentMessage, error) {
	cTenant := C.CString(tenantID)
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cTenant))
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[A2AAgentMessage](C.stateset_x402_get_agent_message(api.commerce.handle, cTenant, cID))
}

func (api *X402API) ListAgentMessages(filter A2AAgentMessageFilter) ([]A2AAgentMessage, error) {
	payload, err := marshalCoreV2JSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[A2AAgentMessage](C.stateset_x402_list_agent_messages(api.commerce.handle, cJSON))
}

func (api *X402API) AcknowledgeAgentMessage(tenantID, id string) (*A2AAgentMessage, error) {
	cTenant := C.CString(tenantID)
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cTenant))
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[A2AAgentMessage](C.stateset_x402_acknowledge_agent_message(api.commerce.handle, cTenant, cID))
}

func (api *X402API) FailAgentMessage(tenantID, id, errMsg string) (*A2AAgentMessage, error) {
	cTenant := C.CString(tenantID)
	cID := C.CString(id)
	cErr := C.CString(errMsg)
	defer C.free(unsafe.Pointer(cTenant))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cErr))
	return parseStorefrontJSON[A2AAgentMessage](C.stateset_x402_fail_agent_message(api.commerce.handle, cTenant, cID, cErr))
}

// =============================================================================
// Vector Search API (21/22 = 100% of non-constructor methods)
// =============================================================================

type EmbeddingStats struct {
	ProductCount   uint64 `json:"product_count"`
	CustomerCount  uint64 `json:"customer_count"`
	OrderCount     uint64 `json:"order_count"`
	InventoryCount uint64 `json:"inventory_count"`
	Model          string `json:"model"`
	Dimensions     uint64 `json:"dimensions"`
}

type VectorSearchResult struct {
	Entity   json.RawMessage `json:"entity"`
	Distance float32         `json:"distance"`
	Score    float32         `json:"score"`
}

// VectorAPI provides hybrid semantic + lexical vector search over products, customers, orders, and inventory.
type VectorAPI struct {
	commerce *Commerce
	apiKey   string
}

func (api *VectorAPI) SearchProducts(query string, limit uint32) ([]VectorSearchResult, error) {
	cKey := C.CString(api.apiKey)
	cQ := C.CString(query)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cQ))
	return parseStorefrontJSONArray[VectorSearchResult](C.stateset_vec_search_products(api.commerce.handle, cKey, cQ, C.uint(limit)))
}

func (api *VectorAPI) SearchProductsByEmbedding(embedding []float32, limit uint32) ([]VectorSearchResult, error) {
	payload, err := marshalCoreV2JSON(embedding)
	if err != nil {
		return nil, err
	}
	cKey := C.CString(api.apiKey)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[VectorSearchResult](C.stateset_vec_search_products_by_embedding(api.commerce.handle, cKey, cJSON, C.uint(limit)))
}

func (api *VectorAPI) SearchCustomers(query string, limit uint32) ([]VectorSearchResult, error) {
	cKey := C.CString(api.apiKey)
	cQ := C.CString(query)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cQ))
	return parseStorefrontJSONArray[VectorSearchResult](C.stateset_vec_search_customers(api.commerce.handle, cKey, cQ, C.uint(limit)))
}

func (api *VectorAPI) SearchOrders(query string, limit uint32) ([]VectorSearchResult, error) {
	cKey := C.CString(api.apiKey)
	cQ := C.CString(query)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cQ))
	return parseStorefrontJSONArray[VectorSearchResult](C.stateset_vec_search_orders(api.commerce.handle, cKey, cQ, C.uint(limit)))
}

func (api *VectorAPI) SearchInventory(query string, limit uint32) ([]VectorSearchResult, error) {
	cKey := C.CString(api.apiKey)
	cQ := C.CString(query)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cQ))
	return parseStorefrontJSONArray[VectorSearchResult](C.stateset_vec_search_inventory(api.commerce.handle, cKey, cQ, C.uint(limit)))
}

func (api *VectorAPI) IndexProduct(productID string) error {
	cKey := C.CString(api.apiKey)
	cID := C.CString(productID)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_vec_index_product(api.commerce.handle, cKey, cID))
}

func (api *VectorAPI) IndexProducts(limit uint32) (uint64, error) {
	cKey := C.CString(api.apiKey)
	defer C.free(unsafe.Pointer(cKey))
	return parseCoreV2Uint64(C.stateset_vec_index_products(api.commerce.handle, cKey, C.uint(limit)))
}

func (api *VectorAPI) UnindexProduct(productID string) error {
	cKey := C.CString(api.apiKey)
	cID := C.CString(productID)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_vec_unindex_product(api.commerce.handle, cKey, cID))
}

func (api *VectorAPI) IndexCustomer(customerID string) error {
	cKey := C.CString(api.apiKey)
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_vec_index_customer(api.commerce.handle, cKey, cID))
}

func (api *VectorAPI) IndexCustomers(limit uint32) (uint64, error) {
	cKey := C.CString(api.apiKey)
	defer C.free(unsafe.Pointer(cKey))
	return parseCoreV2Uint64(C.stateset_vec_index_customers(api.commerce.handle, cKey, C.uint(limit)))
}

func (api *VectorAPI) UnindexCustomer(customerID string) error {
	cKey := C.CString(api.apiKey)
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_vec_unindex_customer(api.commerce.handle, cKey, cID))
}

func (api *VectorAPI) IndexOrder(orderID string) error {
	cKey := C.CString(api.apiKey)
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_vec_index_order(api.commerce.handle, cKey, cID))
}

func (api *VectorAPI) IndexOrders(limit uint32) (uint64, error) {
	cKey := C.CString(api.apiKey)
	defer C.free(unsafe.Pointer(cKey))
	return parseCoreV2Uint64(C.stateset_vec_index_orders(api.commerce.handle, cKey, C.uint(limit)))
}

func (api *VectorAPI) UnindexOrder(orderID string) error {
	cKey := C.CString(api.apiKey)
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_vec_unindex_order(api.commerce.handle, cKey, cID))
}

func (api *VectorAPI) IndexInventoryItem(sku string) error {
	cKey := C.CString(api.apiKey)
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cSKU))
	return parseCoreV2Unit(C.stateset_vec_index_inventory_item(api.commerce.handle, cKey, cSKU))
}

func (api *VectorAPI) IndexInventoryItems(limit uint32) (uint64, error) {
	cKey := C.CString(api.apiKey)
	defer C.free(unsafe.Pointer(cKey))
	return parseCoreV2Uint64(C.stateset_vec_index_inventory_items(api.commerce.handle, cKey, C.uint(limit)))
}

func (api *VectorAPI) UnindexInventoryItem(itemID string) error {
	cKey := C.CString(api.apiKey)
	cID := C.CString(itemID)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_vec_unindex_inventory_item(api.commerce.handle, cKey, cID))
}

func (api *VectorAPI) Stats() (*EmbeddingStats, error) {
	cKey := C.CString(api.apiKey)
	defer C.free(unsafe.Pointer(cKey))
	return parseStorefrontJSON[EmbeddingStats](C.stateset_vec_stats(api.commerce.handle, cKey))
}

func (api *VectorAPI) IsIndexed(entityType, entityID string) (bool, error) {
	cKey := C.CString(api.apiKey)
	cType := C.CString(entityType)
	cID := C.CString(entityID)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cType))
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Bool(C.stateset_vec_is_indexed(api.commerce.handle, cKey, cType, cID))
}

func (api *VectorAPI) Clear(entityType string) (uint64, error) {
	cKey := C.CString(api.apiKey)
	cType := C.CString(entityType)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cType))
	return parseCoreV2Uint64(C.stateset_vec_clear(api.commerce.handle, cKey, cType))
}

func (api *VectorAPI) ClearAll() (uint64, error) {
	cKey := C.CString(api.apiKey)
	defer C.free(unsafe.Pointer(cKey))
	return parseCoreV2Uint64(C.stateset_vec_clear_all(api.commerce.handle, cKey))
}

func (api *VectorAPI) Embed(text string) ([]float32, error) {
	cKey := C.CString(api.apiKey)
	cText := C.CString(text)
	defer C.free(unsafe.Pointer(cKey))
	defer C.free(unsafe.Pointer(cText))
	return parseStorefrontJSONArray[float32](C.stateset_vec_embed(api.commerce.handle, cKey, cText))
}
