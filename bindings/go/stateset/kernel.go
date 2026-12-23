package stateset

/*
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

typedef void* StateSetHandle;

// Thread-local error detail
extern char* stateset_last_error(void);

// Governed kernel commands & economic budgets
extern char* stateset_execute_kernel_command(StateSetHandle handle, const char* command_json, const char* policy_json);
extern char* stateset_begin_kernel_host_effect(StateSetHandle handle, const char* command_json, const char* policy_json);
extern char* stateset_finish_kernel_host_effect(StateSetHandle handle, const char* command_json, const char* policy_json, const char* confirmation_json);
extern char* stateset_reconcile_kernel_host_effect(StateSetHandle handle, const char* command_json, const char* policy_json);
extern char* stateset_provision_economic_budget(StateSetHandle handle, const char* budget_json);
extern char* stateset_economic_budget_status(StateSetHandle handle, const char* budget_id);
extern char* stateset_list_economic_budgets(StateSetHandle handle, const char* filter_json);
extern char* stateset_list_economic_budget_commitments(StateSetHandle handle, const char* budget_id, int limit);

// Engine introspection & cart tax / promotions
extern char* stateset_backend(StateSetHandle handle);
extern char* stateset_health_check(StateSetHandle handle);
extern char* stateset_metrics_snapshot(StateSetHandle handle);
extern char* stateset_calculate_cart_tax(StateSetHandle handle, const char* cart_id);
extern char* stateset_apply_cart_promotions(StateSetHandle handle, const char* cart_id);

// Read-only kernel audit verification & portable export
extern char* stateset_kernel_audit_verify_chain(StateSetHandle handle);
extern char* stateset_kernel_audit_checkpoint(StateSetHandle handle);
extern char* stateset_kernel_audit_signed_checkpoint(StateSetHandle handle, const char* signer_id, const char* key_id, const uint8_t* private_key, size_t private_key_len);
extern int stateset_kernel_audit_verify_checkpoint(StateSetHandle handle, const char* checkpoint_json);
extern char* stateset_kernel_audit_export_bundle(StateSetHandle handle);
extern char* stateset_kernel_audit_verify_bundle(const char* bundle_json);
extern char* stateset_kernel_audit_export_state_proof(StateSetHandle handle, const char* store_id);
extern char* stateset_kernel_audit_export_signed_state_proof(StateSetHandle handle, const char* signer_id, const char* signing_key_seed_hex, const char* store_id);
extern char* stateset_kernel_audit_export_signed_state_proof_mldsa87(StateSetHandle handle, const char* signer_id, const char* mldsa87_seed_hex, const char* store_id);
extern char* stateset_kernel_audit_verify_state_proof(const char* proof_json);
extern char* stateset_kernel_audit_verify_signed_state_proof(const char* signed_json, const char* public_key_hex);
extern char* stateset_kernel_audit_verify_signed_state_proof_mldsa87(const char* signed_json, const char* mldsa87_public_key_hex);
extern char* stateset_kernel_audit_verify_quorum_state_proof(const char* quorum_json, const char* trusted_keys_json, size_t required_threshold);
extern char* stateset_kernel_audit_export_signed_state_proof_mldsa87_sha384(StateSetHandle handle, const char* signer_id, const char* mldsa87_seed_hex, const char* store_id);
extern char* stateset_kernel_audit_export_signed_state_proof_hybrid_sha384(StateSetHandle handle, const char* signer_id, const char* ed25519_seed_hex, const char* mldsa87_seed_hex, const char* store_id);
extern char* stateset_kernel_audit_verify_signed_state_proof_mldsa87_with_policy(const char* signed_json, const char* mldsa87_public_key_hex, const char* policy);
extern char* stateset_kernel_audit_verify_signed_state_proof_hybrid_with_policy(const char* signed_json, const char* ed25519_public_key_hex, const char* mldsa87_public_key_hex, const char* policy);
extern char* stateset_kernel_audit_verify_quorum_state_proof_with_policy(const char* quorum_json, const char* trusted_pqc_keys_json, size_t required_threshold, const char* policy);
extern char* stateset_kernel_audit_signed_checkpoint_ed25519_hex(StateSetHandle handle, const char* signer_id, const char* key_id, const char* ed25519_seed_hex);
extern char* stateset_kernel_audit_signed_checkpoint_mldsa87_sha384(StateSetHandle handle, const char* signer_id, const char* key_id, const char* mldsa87_seed_hex);
extern char* stateset_kernel_audit_signed_checkpoint_hybrid_sha384(StateSetHandle handle, const char* signer_id, const char* key_id, const char* ed25519_seed_hex, const char* mldsa87_seed_hex);
extern int stateset_kernel_audit_verify_signed_checkpoint_pqc(const char* signed_checkpoint_json, const char* registry_json, const char* required_signer, const char* policy, const char* verify_at);
extern char* stateset_kernel_audit_verify_pq_finality_checkpoint(const char* checkpoint_json, const char* policy_json);
extern char* stateset_kernel_audit_anchor_pq_finality_checkpoint(StateSetHandle handle, const char* checkpoint_json, const char* policy_json, const char* expected_checkpoint_sha384, int strict_cnsa2);
extern char* stateset_kernel_audit_list_pq_finality_checkpoints(StateSetHandle handle, int limit);
extern char* stateset_kernel_audit_generate_mlkem1024_keypair(uint32_t kid);
extern char* stateset_kernel_audit_encrypt_payload_cnsa2(const char* payload_json, const char* aad_params_json, const char* recipients_json);
extern char* stateset_kernel_audit_decrypt_payload_cnsa2(const char* payload_encrypted_json, const char* aad_hex, uint32_t recipient_kid, const char* pq_seed_hex, const char* expected_plain_hash_hex);

// Autonomous economic agent runtime
extern int stateset_agent_validate(StateSetHandle handle, const char* agent_json, const char* authority_json);
extern char* stateset_agent_identity(StateSetHandle handle, const char* agent_json, const char* authority_json);
extern char* stateset_agent_preview_intent(StateSetHandle handle, const char* agent_json, const char* authority_json, const char* intent_json);
extern char* stateset_agent_apply_intent(StateSetHandle handle, const char* agent_json, const char* authority_json, const char* intent_json);

// Persistent kernel approvals & durable transactional outbox operator APIs
extern char* stateset_approvals_create(StateSetHandle handle, const char* input_json);
extern char* stateset_approvals_get(StateSetHandle handle, const char* id);
extern char* stateset_approvals_get_by_idempotency_key(StateSetHandle handle, const char* idempotency_key);
extern char* stateset_approvals_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_approvals_approve(StateSetHandle handle, const char* id, const char* decision_json);
extern char* stateset_approvals_deny(StateSetHandle handle, const char* id, const char* decision_json);
extern char* stateset_approvals_expire_stale(StateSetHandle handle, const char* now_rfc3339);
extern char* stateset_approvals_evidence_for(StateSetHandle handle, const char* id);

extern char* stateset_outbox_pending(StateSetHandle handle, uint32_t limit);
extern char* stateset_outbox_claim_pending(StateSetHandle handle, const char* worker_id, uint32_t limit, uint32_t lease_seconds);
extern char* stateset_outbox_mark_published_by(StateSetHandle handle, const char* id, const char* lease_token);
extern char* stateset_outbox_record_failure_by(StateSetHandle handle, const char* id, const char* lease_token, const char* error_message, uint32_t retry_after_seconds, uint32_t max_attempts);
extern char* stateset_outbox_dead_letters(StateSetHandle handle, uint32_t limit);
extern char* stateset_outbox_redrive_dead_letter(StateSetHandle handle, const char* id, int reset_attempts);
extern char* stateset_outbox_delivery_health(StateSetHandle handle);
extern int stateset_outbox_mark_published(StateSetHandle handle, const char* id);
extern int stateset_outbox_record_failure(StateSetHandle handle, const char* id, const char* error_message);
*/
import "C"

import (
	"encoding/json"
	"errors"
	"unsafe"
)

// RedSnapshot captures RED (Rate, Errors, Duration) latency telemetry.
type RedSnapshot struct {
	Requests        uint64  `json:"requests"`
	Errors          uint64  `json:"errors"`
	DurationTotalMs float64 `json:"duration_total_ms"`
	ErrorRate       float64 `json:"error_rate"`
	AvgDurationMs   float64 `json:"avg_duration_ms"`
	P50Ms           float64 `json:"p50_ms"`
	P95Ms           float64 `json:"p95_ms"`
	P99Ms           float64 `json:"p99_ms"`
}

// MetricsSnapshot captures a point-in-time snapshot of engine counters and RED latency metrics.
type MetricsSnapshot struct {
	Enabled                bool        `json:"enabled"`
	OrdersCreated          uint64      `json:"orders_created"`
	CustomersCreated       uint64      `json:"customers_created"`
	ProductsCreated        uint64      `json:"products_created"`
	ReturnsRequested       uint64      `json:"returns_requested"`
	CartsCreated           uint64      `json:"carts_created"`
	CartCheckoutsCompleted uint64      `json:"cart_checkouts_completed"`
	ShipmentsCreated       uint64      `json:"shipments_created"`
	ShipmentsDelivered     uint64      `json:"shipments_delivered"`
	SubscriptionsCreated   uint64      `json:"subscriptions_created"`
	PaymentsCompleted      uint64      `json:"payments_completed"`
	InventoryAdjustments   uint64      `json:"inventory_adjustments"`
	A2AQuotesCreated       uint64      `json:"a2a_quotes_created"`
	A2APurchasesCreated    uint64      `json:"a2a_purchases_created"`
	X402IntentsCreated     uint64      `json:"x402_intents_created"`
	X402IntentsSettled     uint64      `json:"x402_intents_settled"`
	PolicyEvaluations      uint64      `json:"policy_evaluations"`
	PolicyDenials          uint64      `json:"policy_denials"`
	AgentRegistrations     uint64      `json:"agent_registrations"`
	WebhookDeliveries      uint64      `json:"webhook_deliveries"`
	WebhookFailures        uint64      `json:"webhook_failures"`
	OrderAmountTotal       float64     `json:"order_amount_total"`
	PaymentAmountTotal     float64     `json:"payment_amount_total"`
	InventoryDeltaTotal    float64     `json:"inventory_delta_total"`
	RedGlobal              RedSnapshot `json:"red_global"`
}

// CommerceHealth describes the runtime health of a Commerce engine instance.
type CommerceHealth struct {
	Healthy           bool            `json:"healthy"`
	Backend           string          `json:"backend"`
	DatabaseReachable bool            `json:"database_reachable"`
	DatabaseError     *string         `json:"database_error,omitempty"`
	Metrics           MetricsSnapshot `json:"metrics"`
	EventSubscribers  uint64          `json:"event_subscribers"`
	CheckedAt         string          `json:"checked_at"`
}

func lastKernelError() error {
	cErr := C.stateset_last_error()
	if cErr == nil {
		return ErrOperationFailed
	}
	msg := goStringFree(cErr)
	if msg == "" {
		return ErrOperationFailed
	}
	return errors.New(msg)
}

func rawJSONResult(cstr *C.char) (string, error) {
	if cstr == nil {
		return "", lastKernelError()
	}
	return goStringFree(cstr), nil
}

// =============================================================================
// Governed Kernel Commands & Economic Budgets on Commerce
// =============================================================================

// ExecuteKernelCommand executes a versioned commerce kernel command under
// operator-supplied policy and returns the durable receipt JSON.
func (c *Commerce) ExecuteKernelCommand(commandJSON, policyJSON string) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cCmd := C.CString(commandJSON)
	cPol := C.CString(policyJSON)
	defer C.free(unsafe.Pointer(cCmd))
	defer C.free(unsafe.Pointer(cPol))

	return rawJSONResult(C.stateset_execute_kernel_command(c.handle, cCmd, cPol))
}

// BeginKernelHostEffect authorizes and claims a typed external host effect
// under operator-supplied policy and returns the HostEffectBegin JSON.
func (c *Commerce) BeginKernelHostEffect(commandJSON, policyJSON string) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cCmd := C.CString(commandJSON)
	cPol := C.CString(policyJSON)
	defer C.free(unsafe.Pointer(cCmd))
	defer C.free(unsafe.Pointer(cPol))

	return rawJSONResult(C.stateset_begin_kernel_host_effect(c.handle, cCmd, cPol))
}

// FinishKernelHostEffect seals verified evidence obtained by the worker holding
// the original dispatch token and returns the durable receipt JSON.
func (c *Commerce) FinishKernelHostEffect(commandJSON, policyJSON, confirmationJSON string) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cCmd := C.CString(commandJSON)
	cPol := C.CString(policyJSON)
	cConf := C.CString(confirmationJSON)
	defer C.free(unsafe.Pointer(cCmd))
	defer C.free(unsafe.Pointer(cPol))
	defer C.free(unsafe.Pointer(cConf))

	return rawJSONResult(C.stateset_finish_kernel_host_effect(c.handle, cCmd, cPol, cConf))
}

// ReconcileKernelHostEffect records independently verified operator evidence
// after an ambiguous host outcome and returns the durable receipt JSON.
func (c *Commerce) ReconcileKernelHostEffect(commandJSON, policyJSON string) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cCmd := C.CString(commandJSON)
	cPol := C.CString(policyJSON)
	defer C.free(unsafe.Pointer(cCmd))
	defer C.free(unsafe.Pointer(cPol))

	return rawJSONResult(C.stateset_reconcile_kernel_host_effect(c.handle, cCmd, cPol))
}

// ProvisionEconomicBudget provisions an immutable, durable monetary authority
// budget for governed commands and returns the resulting budget status JSON.
func (c *Commerce) ProvisionEconomicBudget(budgetJSON string) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cBudget := C.CString(budgetJSON)
	defer C.free(unsafe.Pointer(cBudget))

	return rawJSONResult(C.stateset_provision_economic_budget(c.handle, cBudget))
}

// EconomicBudgetStatus returns exact committed and available balances as JSON
// for a durable economic budget.
func (c *Commerce) EconomicBudgetStatus(budgetID string) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cID := C.CString(budgetID)
	defer C.free(unsafe.Pointer(cID))

	return rawJSONResult(C.stateset_economic_budget_status(c.handle, cID))
}

// ListEconomicBudgets lists operator-provisioned durable economic budgets as a
// JSON array matching an optional filter JSON (pass "" for all budgets).
func (c *Commerce) ListEconomicBudgets(filterJSON string) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cFilter := C.CString(filterJSON)
	defer C.free(unsafe.Pointer(cFilter))

	return rawJSONResult(C.stateset_list_economic_budgets(c.handle, cFilter))
}

// ListEconomicBudgetCommitments lists immutable debit commitments recorded
// against one economic budget as a JSON array. Pass limit <= 0 for the default.
func (c *Commerce) ListEconomicBudgetCommitments(budgetID string, limit int) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cID := C.CString(budgetID)
	defer C.free(unsafe.Pointer(cID))

	return rawJSONResult(C.stateset_list_economic_budget_commitments(c.handle, cID, C.int(limit)))
}

// =============================================================================
// Engine Introspection & Cart Tax / Promotions on Commerce
// =============================================================================

// Backend returns the active database backend name ("sqlite", "postgres", or "external").
func (c *Commerce) Backend() (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	return rawJSONResult(C.stateset_backend(c.handle))
}

// HealthCheck runs a lightweight, non-mutating engine health check.
func (c *Commerce) HealthCheck() (*CommerceHealth, error) {
	if c.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := rawJSONResult(C.stateset_health_check(c.handle))
	if err != nil {
		return nil, err
	}
	var health CommerceHealth
	if err := json.Unmarshal([]byte(raw), &health); err != nil {
		return nil, err
	}
	return &health, nil
}

// MetricsSnapshot captures a point-in-time snapshot of engine counters and RED latency metrics.
func (c *Commerce) MetricsSnapshot() (*MetricsSnapshot, error) {
	if c.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := rawJSONResult(C.stateset_metrics_snapshot(c.handle))
	if err != nil {
		return nil, err
	}
	var snapshot MetricsSnapshot
	if err := json.Unmarshal([]byte(raw), &snapshot); err != nil {
		return nil, err
	}
	return &snapshot, nil
}

// CalculateCartTax calculates tax for a cart using its items and shipping address
// and returns the native TaxCalculationResult as JSON.
func (c *Commerce) CalculateCartTax(cartID string) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))

	return rawJSONResult(C.stateset_calculate_cart_tax(c.handle, cID))
}

// ApplyCartPromotions evaluates and applies active promotions and coupon codes
// to a cart, returning the native ApplyPromotionsResult as JSON.
func (c *Commerce) ApplyCartPromotions(cartID string) (string, error) {
	if c.handle == nil {
		return "", ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))

	return rawJSONResult(C.stateset_apply_cart_promotions(c.handle, cID))
}

// =============================================================================
// Read-Only Kernel Audit Verification & Portable Export
// =============================================================================

// KernelAuditAPI provides read-only receipt hash-chain verification, checkpoint
// export/verification, and portable audit bundle export.
type KernelAuditAPI struct {
	commerce *Commerce
}

// VerifyChain verifies the live receipt hash chain and returns native verification JSON.
func (api *KernelAuditAPI) VerifyChain() (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	return rawJSONResult(C.stateset_kernel_audit_verify_chain(api.commerce.handle))
}

// Checkpoint exports a chain checkpoint as JSON for independent retention.
func (api *KernelAuditAPI) Checkpoint() (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	return rawJSONResult(C.stateset_kernel_audit_checkpoint(api.commerce.handle))
}

// SignedCheckpoint exports an Ed25519-signed chain checkpoint as JSON.
// privateKey must be 32 raw Ed25519 seed bytes (e.g. ed25519.PrivateKey.Seed()).
func (api *KernelAuditAPI) SignedCheckpoint(signerID, keyID string, privateKey []byte) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cSigner := C.CString(signerID)
	cKeyID := C.CString(keyID)
	defer C.free(unsafe.Pointer(cSigner))
	defer C.free(unsafe.Pointer(cKeyID))

	var keyPtr *C.uint8_t
	if len(privateKey) > 0 {
		keyPtr = (*C.uint8_t)(unsafe.Pointer(&privateKey[0]))
	}
	return rawJSONResult(C.stateset_kernel_audit_signed_checkpoint(
		api.commerce.handle,
		cSigner,
		cKeyID,
		keyPtr,
		C.size_t(len(privateKey)),
	))
}

// VerifyCheckpoint compares a retained checkpoint JSON against the live chain.
func (api *KernelAuditAPI) VerifyCheckpoint(checkpointJSON string) (bool, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	cCheckpoint := C.CString(checkpointJSON)
	defer C.free(unsafe.Pointer(cCheckpoint))

	rc := C.stateset_kernel_audit_verify_checkpoint(api.commerce.handle, cCheckpoint)
	if rc < 0 {
		return false, lastKernelError()
	}
	return rc == 1, nil
}

// ExportBundle exports the verified receipt chain and checkpoint as portable JSON.
func (api *KernelAuditAPI) ExportBundle() (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	return rawJSONResult(C.stateset_kernel_audit_export_bundle(api.commerce.handle))
}

// VerifyAuditBundle verifies an exported audit bundle JSON offline.
// No Commerce instance, database, or network connection is required.
func VerifyAuditBundle(bundleJSON string) (string, error) {
	cBundle := C.CString(bundleJSON)
	defer C.free(unsafe.Pointer(cBundle))

	return rawJSONResult(C.stateset_kernel_audit_verify_bundle(cBundle))
}

// ExportStateProof exports an offline-verifiable CNSA 2.0 (SHA-384) store state proof as JSON.
// Pass "" for storeID to use the default store identifier.
func (api *KernelAuditAPI) ExportStateProof(storeID string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	var cStore *C.char
	if storeID != "" {
		cStore = C.CString(storeID)
		defer C.free(unsafe.Pointer(cStore))
	}
	return rawJSONResult(C.stateset_kernel_audit_export_state_proof(api.commerce.handle, cStore))
}

// ExportSignedStateProof exports an Ed25519-signed state proof envelope
// (`{ public_key_hex, signed_state_proof }`) as JSON using a 64-char hex seed.
func (api *KernelAuditAPI) ExportSignedStateProof(signerID, signingKeySeedHex, storeID string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cSigner := C.CString(signerID)
	cSeed := C.CString(signingKeySeedHex)
	defer C.free(unsafe.Pointer(cSigner))
	defer C.free(unsafe.Pointer(cSeed))

	var cStore *C.char
	if storeID != "" {
		cStore = C.CString(storeID)
		defer C.free(unsafe.Pointer(cStore))
	}
	return rawJSONResult(C.stateset_kernel_audit_export_signed_state_proof(
		api.commerce.handle,
		cSigner,
		cSeed,
		cStore,
	))
}

// ExportSignedStateProofMlDsa87 exports a CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed
// state proof envelope (`{ public_key_hex, signed_state_proof }`) as JSON.
func (api *KernelAuditAPI) ExportSignedStateProofMlDsa87(signerID, mldsa87SeedHex, storeID string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cSigner := C.CString(signerID)
	cSeed := C.CString(mldsa87SeedHex)
	defer C.free(unsafe.Pointer(cSigner))
	defer C.free(unsafe.Pointer(cSeed))

	var cStore *C.char
	if storeID != "" {
		cStore = C.CString(storeID)
		defer C.free(unsafe.Pointer(cStore))
	}
	return rawJSONResult(C.stateset_kernel_audit_export_signed_state_proof_mldsa87(
		api.commerce.handle,
		cSigner,
		cSeed,
		cStore,
	))
}

// VerifyStateProof verifies a CNSA 2.0 (SHA-384) store state proof completely offline.
func VerifyStateProof(proofJSON string) (string, error) {
	cProof := C.CString(proofJSON)
	defer C.free(unsafe.Pointer(cProof))

	return rawJSONResult(C.stateset_kernel_audit_verify_state_proof(cProof))
}

// VerifySignedStateProof verifies an Ed25519-signed state proof completely offline
// using a 64-char hex Ed25519 public key.
func VerifySignedStateProof(signedJSON, publicKeyHex string) (string, error) {
	cSigned := C.CString(signedJSON)
	cPK := C.CString(publicKeyHex)
	defer C.free(unsafe.Pointer(cSigned))
	defer C.free(unsafe.Pointer(cPK))

	return rawJSONResult(C.stateset_kernel_audit_verify_signed_state_proof(cSigned, cPK))
}

// VerifySignedStateProofMlDsa87 verifies a pure CNSA 2.0 Level 5 ML-DSA-87 signed
// state proof completely offline.
func VerifySignedStateProofMlDsa87(signedJSON, mldsa87PublicKeyHex string) (string, error) {
	cSigned := C.CString(signedJSON)
	cPK := C.CString(mldsa87PublicKeyHex)
	defer C.free(unsafe.Pointer(cSigned))
	defer C.free(unsafe.Pointer(cPK))

	return rawJSONResult(C.stateset_kernel_audit_verify_signed_state_proof_mldsa87(cSigned, cPK))
}

// VerifyQuorumStateProof verifies an M-of-N Ed25519 quorum state proof completely offline.
// trustedKeysJSON is a JSON object mapping signer_id -> 64-char hex Ed25519 public key.
func VerifyQuorumStateProof(quorumJSON, trustedKeysJSON string, requiredThreshold int) (string, error) {
	if requiredThreshold < 0 {
		return "", errors.New("requiredThreshold must be non-negative")
	}
	cQuorum := C.CString(quorumJSON)
	cKeys := C.CString(trustedKeysJSON)
	defer C.free(unsafe.Pointer(cQuorum))
	defer C.free(unsafe.Pointer(cKeys))

	return rawJSONResult(C.stateset_kernel_audit_verify_quorum_state_proof(
		cQuorum,
		cKeys,
		C.size_t(requiredThreshold),
	))
}

// ExportSignedStateProofMlDsa87Sha384 exports a pure CNSA 2.0 Level 5 full 48-byte SHA-384
// ML-DSA-87 signed state proof envelope (`mldsa87-sha384`) as JSON.
func (api *KernelAuditAPI) ExportSignedStateProofMlDsa87Sha384(signerID, mldsa87SeedHex, storeID string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cSigner := C.CString(signerID)
	cSeed := C.CString(mldsa87SeedHex)
	defer C.free(unsafe.Pointer(cSigner))
	defer C.free(unsafe.Pointer(cSeed))

	var cStore *C.char
	if storeID != "" {
		cStore = C.CString(storeID)
		defer C.free(unsafe.Pointer(cStore))
	}
	return rawJSONResult(C.stateset_kernel_audit_export_signed_state_proof_mldsa87_sha384(
		api.commerce.handle,
		cSigner,
		cSeed,
		cStore,
	))
}

// ExportSignedStateProofHybridSha384 exports a hybrid Ed25519+ML-DSA-87 signed state proof
// envelope over the full 48-byte SHA-384 digest (`ed25519+mldsa87-sha384`) as JSON.
func (api *KernelAuditAPI) ExportSignedStateProofHybridSha384(signerID, ed25519SeedHex, mldsa87SeedHex, storeID string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cSigner := C.CString(signerID)
	cEdSeed := C.CString(ed25519SeedHex)
	cPqSeed := C.CString(mldsa87SeedHex)
	defer C.free(unsafe.Pointer(cSigner))
	defer C.free(unsafe.Pointer(cEdSeed))
	defer C.free(unsafe.Pointer(cPqSeed))

	var cStore *C.char
	if storeID != "" {
		cStore = C.CString(storeID)
		defer C.free(unsafe.Pointer(cStore))
	}
	return rawJSONResult(C.stateset_kernel_audit_export_signed_state_proof_hybrid_sha384(
		api.commerce.handle,
		cSigner,
		cEdSeed,
		cPqSeed,
		cStore,
	))
}

// VerifySignedStateProofMlDsa87WithPolicy verifies a pure ML-DSA-87 signed state proof offline
// under an explicit security policy (`legacy_compatible`, `post_quantum_required`, `cnsa2_strict`).
func VerifySignedStateProofMlDsa87WithPolicy(signedJSON, mldsa87PublicKeyHex, policy string) (string, error) {
	cSigned := C.CString(signedJSON)
	cPK := C.CString(mldsa87PublicKeyHex)
	cPolicy := C.CString(policy)
	defer C.free(unsafe.Pointer(cSigned))
	defer C.free(unsafe.Pointer(cPK))
	defer C.free(unsafe.Pointer(cPolicy))

	return rawJSONResult(C.stateset_kernel_audit_verify_signed_state_proof_mldsa87_with_policy(
		cSigned,
		cPK,
		cPolicy,
	))
}

// VerifySignedStateProofHybridWithPolicy verifies a hybrid Ed25519+ML-DSA-87 signed state proof
// offline under an explicit security policy.
func VerifySignedStateProofHybridWithPolicy(signedJSON, ed25519PublicKeyHex, mldsa87PublicKeyHex, policy string) (string, error) {
	cSigned := C.CString(signedJSON)
	cEdPK := C.CString(ed25519PublicKeyHex)
	cPqPK := C.CString(mldsa87PublicKeyHex)
	cPolicy := C.CString(policy)
	defer C.free(unsafe.Pointer(cSigned))
	defer C.free(unsafe.Pointer(cEdPK))
	defer C.free(unsafe.Pointer(cPqPK))
	defer C.free(unsafe.Pointer(cPolicy))

	return rawJSONResult(C.stateset_kernel_audit_verify_signed_state_proof_hybrid_with_policy(
		cSigned,
		cEdPK,
		cPqPK,
		cPolicy,
	))
}

// VerifyQuorumStateProofWithPolicy verifies an algorithm-agile M-of-N quorum state proof
// (Ed25519, ML-DSA-87, or Hybrid) offline under an explicit security policy.
func VerifyQuorumStateProofWithPolicy(quorumJSON, trustedPqcKeysJSON string, requiredThreshold int, policy string) (string, error) {
	if requiredThreshold < 0 {
		return "", errors.New("requiredThreshold must be non-negative")
	}
	cQuorum := C.CString(quorumJSON)
	cKeys := C.CString(trustedPqcKeysJSON)
	cPolicy := C.CString(policy)
	defer C.free(unsafe.Pointer(cQuorum))
	defer C.free(unsafe.Pointer(cKeys))
	defer C.free(unsafe.Pointer(cPolicy))

	return rawJSONResult(C.stateset_kernel_audit_verify_quorum_state_proof_with_policy(
		cQuorum,
		cKeys,
		C.size_t(requiredThreshold),
		cPolicy,
	))
}

// SignedCheckpointEd25519Hex mints a kernel audit checkpoint signed with an Ed25519 64-char hex seed.
func (api *KernelAuditAPI) SignedCheckpointEd25519Hex(signerID, keyID, ed25519SeedHex string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cSigner := C.CString(signerID)
	cKeyID := C.CString(keyID)
	cSeed := C.CString(ed25519SeedHex)
	defer C.free(unsafe.Pointer(cSigner))
	defer C.free(unsafe.Pointer(cKeyID))
	defer C.free(unsafe.Pointer(cSeed))

	return rawJSONResult(C.stateset_kernel_audit_signed_checkpoint_ed25519_hex(
		api.commerce.handle,
		cSigner,
		cKeyID,
		cSeed,
	))
}

// SignedCheckpointMlDsa87Sha384 mints a kernel audit checkpoint signed with pure CNSA 2.0 Level 5
// full 48-byte SHA-384 ML-DSA-87 (`mldsa87-sha384`).
func (api *KernelAuditAPI) SignedCheckpointMlDsa87Sha384(signerID, keyID, mldsa87SeedHex string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cSigner := C.CString(signerID)
	cKeyID := C.CString(keyID)
	cSeed := C.CString(mldsa87SeedHex)
	defer C.free(unsafe.Pointer(cSigner))
	defer C.free(unsafe.Pointer(cKeyID))
	defer C.free(unsafe.Pointer(cSeed))

	return rawJSONResult(C.stateset_kernel_audit_signed_checkpoint_mldsa87_sha384(
		api.commerce.handle,
		cSigner,
		cKeyID,
		cSeed,
	))
}

// SignedCheckpointHybridSha384 mints a kernel audit checkpoint signed with hybrid
// `ed25519+mldsa87-sha384`.
func (api *KernelAuditAPI) SignedCheckpointHybridSha384(signerID, keyID, ed25519SeedHex, mldsa87SeedHex string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cSigner := C.CString(signerID)
	cKeyID := C.CString(keyID)
	cEdSeed := C.CString(ed25519SeedHex)
	cPqSeed := C.CString(mldsa87SeedHex)
	defer C.free(unsafe.Pointer(cSigner))
	defer C.free(unsafe.Pointer(cKeyID))
	defer C.free(unsafe.Pointer(cEdSeed))
	defer C.free(unsafe.Pointer(cPqSeed))

	return rawJSONResult(C.stateset_kernel_audit_signed_checkpoint_hybrid_sha384(
		api.commerce.handle,
		cSigner,
		cKeyID,
		cEdSeed,
		cPqSeed,
	))
}

// VerifySignedCheckpointPqc verifies a signed audit checkpoint JSON against a
// PqcCheckpointKeyRegistry JSON under an explicit security policy. Pass "" for verifyAt to use now.
func VerifySignedCheckpointPqc(signedCheckpointJSON, registryJSON, requiredSigner, policy, verifyAt string) (bool, error) {
	cSigned := C.CString(signedCheckpointJSON)
	cRegistry := C.CString(registryJSON)
	cSigner := C.CString(requiredSigner)
	cPolicy := C.CString(policy)
	defer C.free(unsafe.Pointer(cSigned))
	defer C.free(unsafe.Pointer(cRegistry))
	defer C.free(unsafe.Pointer(cSigner))
	defer C.free(unsafe.Pointer(cPolicy))

	var cAt *C.char
	if verifyAt != "" {
		cAt = C.CString(verifyAt)
		defer C.free(unsafe.Pointer(cAt))
	}
	rc := C.stateset_kernel_audit_verify_signed_checkpoint_pqc(
		cSigned,
		cRegistry,
		cSigner,
		cPolicy,
		cAt,
	)
	if rc < 0 {
		return false, lastKernelError()
	}
	return rc == 1, nil
}

// VerifyPqFinalityCheckpoint verifies a dual-family PQ hard-finality checkpoint
// (VES_PQ_FINALITY_SHA384_V1: ML-DSA-87 lattice + LMS-SHA256 / SLH-DSA-SHA2-128s
// hash-based witness quorum) completely offline and returns the JSON verdict.
func VerifyPqFinalityCheckpoint(checkpointJSON, policyJSON string) (string, error) {
	cCheckpoint := C.CString(checkpointJSON)
	cPolicy := C.CString(policyJSON)
	defer C.free(unsafe.Pointer(cCheckpoint))
	defer C.free(unsafe.Pointer(cPolicy))

	return rawJSONResult(C.stateset_kernel_audit_verify_pq_finality_checkpoint(
		cCheckpoint,
		cPolicy,
	))
}

// AnchorPqFinalityCheckpoint verifies and durably anchors a dual-family PQ hard-finality
// checkpoint into the store database.
func (api *KernelAuditAPI) AnchorPqFinalityCheckpoint(
	checkpointJSON, policyJSON, expectedCheckpointSha384 string,
	strictCnsa2 bool,
) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cCheckpoint := C.CString(checkpointJSON)
	cPolicy := C.CString(policyJSON)
	defer C.free(unsafe.Pointer(cCheckpoint))
	defer C.free(unsafe.Pointer(cPolicy))

	var cExpected *C.char
	if expectedCheckpointSha384 != "" {
		cExpected = C.CString(expectedCheckpointSha384)
		defer C.free(unsafe.Pointer(cExpected))
	}
	strictFlag := C.int(0)
	if strictCnsa2 {
		strictFlag = 1
	}
	return rawJSONResult(C.stateset_kernel_audit_anchor_pq_finality_checkpoint(
		api.commerce.handle,
		cCheckpoint,
		cPolicy,
		cExpected,
		strictFlag,
	))
}

// ListPqFinalityCheckpoints lists durably anchored dual-family PQ hard-finality checkpoints
// ordered by ascending epoch.
func (api *KernelAuditAPI) ListPqFinalityCheckpoints(limit int) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	return rawJSONResult(C.stateset_kernel_audit_list_pq_finality_checkpoints(
		api.commerce.handle,
		C.int(limit),
	))
}

// GenerateMlKem1024Keypair generates a CNSA 2.0 Level 5 FIPS 203 ML-KEM-1024 recipient
// keypair as JSON (`{ kid, algorithm, pq_public_key_hex, pq_seed_hex }`).
func GenerateMlKem1024Keypair(kid uint32) (string, error) {
	return rawJSONResult(C.stateset_kernel_audit_generate_mlkem1024_keypair(C.uint32_t(kid)))
}

// EncryptPayloadCnsa2 encrypts a JSON payload using CNSA 2.0 Level 5
// ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM.
func EncryptPayloadCnsa2(payloadJSON, aadParamsJSON, recipientsJSON string) (string, error) {
	cPayload := C.CString(payloadJSON)
	cAad := C.CString(aadParamsJSON)
	cRecipients := C.CString(recipientsJSON)
	defer C.free(unsafe.Pointer(cPayload))
	defer C.free(unsafe.Pointer(cAad))
	defer C.free(unsafe.Pointer(cRecipients))

	return rawJSONResult(C.stateset_kernel_audit_encrypt_payload_cnsa2(cPayload, cAad, cRecipients))
}

// DecryptPayloadCnsa2 decrypts a CNSA 2.0 ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM
// payload JSON, refusing envelopes below CNSA 2.0 fail-closed.
func DecryptPayloadCnsa2(
	payloadEncryptedJSON, aadHex string,
	recipientKid uint32,
	pqSeedHex, expectedPlainHashHex string,
) (string, error) {
	cEnc := C.CString(payloadEncryptedJSON)
	cAad := C.CString(aadHex)
	cSeed := C.CString(pqSeedHex)
	cPlainHash := C.CString(expectedPlainHashHex)
	defer C.free(unsafe.Pointer(cEnc))
	defer C.free(unsafe.Pointer(cAad))
	defer C.free(unsafe.Pointer(cSeed))
	defer C.free(unsafe.Pointer(cPlainHash))

	return rawJSONResult(C.stateset_kernel_audit_decrypt_payload_cnsa2(
		cEnc,
		cAad,
		C.uint32_t(recipientKid),
		cSeed,
		cPlainHash,
	))
}

// =============================================================================
// Autonomous Economic Agent Runtime
// =============================================================================

// EconomicAgentRuntime binds a trusted economic agent identity and operator-owned
// authority to the deny-by-default governed kernel executor.
type EconomicAgentRuntime struct {
	commerce      *Commerce
	agentJSON     string
	authorityJSON string
}

// Agent validates and binds an operator-owned EconomicAgent and EconomicAuthority
// JSON pair to a deny-by-default governed EconomicAgentRuntime.
func (c *Commerce) Agent(agentJSON, authorityJSON string) (*EconomicAgentRuntime, error) {
	if c.handle == nil {
		return nil, ErrNullHandle
	}
	cAgent := C.CString(agentJSON)
	cAuth := C.CString(authorityJSON)
	defer C.free(unsafe.Pointer(cAgent))
	defer C.free(unsafe.Pointer(cAuth))

	if rc := C.stateset_agent_validate(c.handle, cAgent, cAuth); rc != 0 {
		return nil, lastKernelError()
	}
	return &EconomicAgentRuntime{
		commerce:      c,
		agentJSON:     agentJSON,
		authorityJSON: authorityJSON,
	}, nil
}

// Identity returns the validated operator-owned agent identity as JSON.
func (r *EconomicAgentRuntime) Identity() (string, error) {
	if r.commerce == nil || r.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cAgent := C.CString(r.agentJSON)
	cAuth := C.CString(r.authorityJSON)
	defer C.free(unsafe.Pointer(cAgent))
	defer C.free(unsafe.Pointer(cAuth))

	return rawJSONResult(C.stateset_agent_identity(r.commerce.handle, cAgent, cAuth))
}

// PreviewIntent previews one canonical economic intent through the governed
// kernel and returns a durable receipt JSON without mutating state.
func (r *EconomicAgentRuntime) PreviewIntent(intentJSON string) (string, error) {
	if r.commerce == nil || r.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cAgent := C.CString(r.agentJSON)
	cAuth := C.CString(r.authorityJSON)
	cIntent := C.CString(intentJSON)
	defer C.free(unsafe.Pointer(cAgent))
	defer C.free(unsafe.Pointer(cAuth))
	defer C.free(unsafe.Pointer(cIntent))

	return rawJSONResult(C.stateset_agent_preview_intent(r.commerce.handle, cAgent, cAuth, cIntent))
}

// ApplyIntent applies one canonical economic intent through the governed kernel
// and returns its durable receipt JSON.
func (r *EconomicAgentRuntime) ApplyIntent(intentJSON string) (string, error) {
	if r.commerce == nil || r.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cAgent := C.CString(r.agentJSON)
	cAuth := C.CString(r.authorityJSON)
	cIntent := C.CString(intentJSON)
	defer C.free(unsafe.Pointer(cAgent))
	defer C.free(unsafe.Pointer(cAuth))
	defer C.free(unsafe.Pointer(cIntent))

	return rawJSONResult(C.stateset_agent_apply_intent(r.commerce.handle, cAgent, cAuth, cIntent))
}

// =============================================================================
// Persistent Multi-Agent Approvals Operator API
// =============================================================================

// ApprovalsAPI provides operator access to the persistent multi-agent approval queue.
type ApprovalsAPI struct {
	commerce *Commerce
}

// Create creates a new pending approval request from CreateApprovalRequest JSON.
func (api *ApprovalsAPI) Create(inputJSON string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cInput := C.CString(inputJSON)
	defer C.free(unsafe.Pointer(cInput))
	return rawJSONResult(C.stateset_approvals_create(api.commerce.handle, cInput))
}

// Get fetches one approval request by UUID as JSON (or "null" when absent).
func (api *ApprovalsAPI) Get(id string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return rawJSONResult(C.stateset_approvals_get(api.commerce.handle, cID))
}

// GetByIdempotencyKey fetches one approval request by command idempotency key as JSON.
func (api *ApprovalsAPI) GetByIdempotencyKey(idempotencyKey string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cKey := C.CString(idempotencyKey)
	defer C.free(unsafe.Pointer(cKey))
	return rawJSONResult(C.stateset_approvals_get_by_idempotency_key(api.commerce.handle, cKey))
}

// List lists approval requests matching optional ApprovalFilter JSON.
func (api *ApprovalsAPI) List(filterJSON string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cFilter := C.CString(filterJSON)
	defer C.free(unsafe.Pointer(cFilter))
	return rawJSONResult(C.stateset_approvals_list(api.commerce.handle, cFilter))
}

// Approve approves a pending, unexpired request (rejects self-approval fail-closed).
func (api *ApprovalsAPI) Approve(id, decisionJSON string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cID := C.CString(id)
	cDec := C.CString(decisionJSON)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cDec))
	return rawJSONResult(C.stateset_approvals_approve(api.commerce.handle, cID, cDec))
}

// Deny denies a pending, unexpired request (rejects self-denial fail-closed).
func (api *ApprovalsAPI) Deny(id, decisionJSON string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cID := C.CString(id)
	cDec := C.CString(decisionJSON)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cDec))
	return rawJSONResult(C.stateset_approvals_deny(api.commerce.handle, cID, cDec))
}

// ExpireStale transitions pending requests whose expires_at <= nowRFC3339 to expired.
func (api *ApprovalsAPI) ExpireStale(nowRFC3339 string) (uint64, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return 0, ErrNullHandle
	}
	cNow := C.CString(nowRFC3339)
	defer C.free(unsafe.Pointer(cNow))
	raw, err := rawJSONResult(C.stateset_approvals_expire_stale(api.commerce.handle, cNow))
	if err != nil {
		return 0, err
	}
	var count uint64
	if err := json.Unmarshal([]byte(raw), &count); err != nil {
		return 0, err
	}
	return count, nil
}

// EvidenceFor mints ApprovalEvidence JSON for an approved, unexpired request.
func (api *ApprovalsAPI) EvidenceFor(id string) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return rawJSONResult(C.stateset_approvals_evidence_for(api.commerce.handle, cID))
}

// =============================================================================
// Durable Transactional Outbox Operator API
// =============================================================================

// OutboxAPI provides operator access to the durable transactional kernel_outbox.
type OutboxAPI struct {
	commerce *Commerce
}

// KernelOutboxHealth describes live delivery counts of the durable kernel_outbox.
type KernelOutboxHealth struct {
	Ready        uint64 `json:"ready"`
	Leased       uint64 `json:"leased"`
	Delayed      uint64 `json:"delayed"`
	DeadLettered uint64 `json:"dead_lettered"`
	Published    uint64 `json:"published"`
}

// Pending returns unpublished, deliverable outbox events as JSON.
func (api *OutboxAPI) Pending(limit uint32) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	return rawJSONResult(C.stateset_outbox_pending(api.commerce.handle, C.uint32_t(limit)))
}

// ClaimPending atomically claims deliverable outbox events with a lease owned by an opaque token.
func (api *OutboxAPI) ClaimPending(workerID string, limit, leaseSeconds uint32) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cWorker := C.CString(workerID)
	defer C.free(unsafe.Pointer(cWorker))
	return rawJSONResult(C.stateset_outbox_claim_pending(
		api.commerce.handle,
		cWorker,
		C.uint32_t(limit),
		C.uint32_t(leaseSeconds),
	))
}

// MarkPublishedBy acknowledges a leased outbox event using its opaque lease_owner token.
func (api *OutboxAPI) MarkPublishedBy(id, leaseToken string) (bool, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	cID := C.CString(id)
	cTok := C.CString(leaseToken)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cTok))
	raw, err := rawJSONResult(C.stateset_outbox_mark_published_by(api.commerce.handle, cID, cTok))
	if err != nil {
		return false, err
	}
	var ack bool
	if err := json.Unmarshal([]byte(raw), &ack); err != nil {
		return false, err
	}
	return ack, nil
}

// RecordFailureBy releases a failed lease, schedules backoff, or dead-letters after maxAttempts.
func (api *OutboxAPI) RecordFailureBy(
	id, leaseToken, errorMessage string,
	retryAfterSeconds, maxAttempts uint32,
) (bool, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	cID := C.CString(id)
	cTok := C.CString(leaseToken)
	cErr := C.CString(errorMessage)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cTok))
	defer C.free(unsafe.Pointer(cErr))
	raw, err := rawJSONResult(C.stateset_outbox_record_failure_by(
		api.commerce.handle,
		cID,
		cTok,
		cErr,
		C.uint32_t(retryAfterSeconds),
		C.uint32_t(maxAttempts),
	))
	if err != nil {
		return false, err
	}
	var updated bool
	if err := json.Unmarshal([]byte(raw), &updated); err != nil {
		return false, err
	}
	return updated, nil
}

// DeadLetters inspects dead-lettered outbox events as JSON.
func (api *OutboxAPI) DeadLetters(limit uint32) (string, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	return rawJSONResult(C.stateset_outbox_dead_letters(api.commerce.handle, C.uint32_t(limit)))
}

// RedriveDeadLetter returns a dead-lettered event to the ready queue.
func (api *OutboxAPI) RedriveDeadLetter(id string, resetAttempts bool) (bool, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	resetInt := C.int(0)
	if resetAttempts {
		resetInt = 1
	}
	raw, err := rawJSONResult(C.stateset_outbox_redrive_dead_letter(api.commerce.handle, cID, resetInt))
	if err != nil {
		return false, err
	}
	var redriven bool
	if err := json.Unmarshal([]byte(raw), &redriven); err != nil {
		return false, err
	}
	return redriven, nil
}

// DeliveryHealth returns live delivery counts of the durable kernel_outbox.
func (api *OutboxAPI) DeliveryHealth() (*KernelOutboxHealth, error) {
	if api.commerce == nil || api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := rawJSONResult(C.stateset_outbox_delivery_health(api.commerce.handle))
	if err != nil {
		return nil, err
	}
	var health KernelOutboxHealth
	if err := json.Unmarshal([]byte(raw), &health); err != nil {
		return nil, err
	}
	return &health, nil
}

// MarkPublished acknowledges an unleased, never-scheduled outbox event.
func (api *OutboxAPI) MarkPublished(id string) error {
	if api.commerce == nil || api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if rc := C.stateset_outbox_mark_published(api.commerce.handle, cID); rc != 0 {
		return lastKernelError()
	}
	return nil
}

// RecordFailure records a failure on an unleased, never-scheduled outbox event.
func (api *OutboxAPI) RecordFailure(id, errorMessage string) error {
	if api.commerce == nil || api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	cErr := C.CString(errorMessage)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cErr))
	if rc := C.stateset_outbox_record_failure(api.commerce.handle, cID, cErr); rc != 0 {
		return lastKernelError()
	}
	return nil
}
