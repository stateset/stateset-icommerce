package stateset

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func mustJSON(t *testing.T, v any) string {
	t.Helper()
	b, err := json.Marshal(v)
	if err != nil {
		t.Fatalf("marshal JSON: %v", err)
	}
	return string(b)
}

func mustParseMap(t *testing.T, raw string) map[string]any {
	t.Helper()
	var m map[string]any
	if err := json.Unmarshal([]byte(raw), &m); err != nil {
		t.Fatalf("unmarshal object (%q): %v", raw, err)
	}
	return m
}

func mustParseSlice(t *testing.T, raw string) []map[string]any {
	t.Helper()
	var s []map[string]any
	if err := json.Unmarshal([]byte(raw), &s); err != nil {
		t.Fatalf("unmarshal array (%q): %v", raw, err)
	}
	return s
}

func TestAuditBundleConformanceVectors(t *testing.T) {
	raw, err := os.ReadFile(filepath.Join("..", "..", "test-vectors", "audit-bundle-v1.json"))
	if err != nil {
		t.Fatalf("read audit vectors: %v", err)
	}
	var doc struct {
		Cases []struct {
			ID       string          `json:"id"`
			Expected string          `json:"expected"`
			Bundle   json.RawMessage `json:"bundle"`
		} `json:"cases"`
	}
	if err := json.Unmarshal(raw, &doc); err != nil {
		t.Fatalf("parse audit vectors: %v", err)
	}
	if len(doc.Cases) == 0 {
		t.Fatal("expected non-empty audit vector corpus")
	}

	for _, tc := range doc.Cases {
		t.Run(tc.ID, func(t *testing.T) {
			res, err := VerifyAuditBundle(string(tc.Bundle))
			if tc.Expected == "error" {
				if err == nil {
					t.Fatalf("case %s: expected error, got %s", tc.ID, res)
				}
				return
			}
			if err != nil {
				t.Fatalf("case %s: unexpected error: %v", tc.ID, err)
			}
			parsed := mustParseMap(t, res)
			wantValid := tc.Expected == "valid"
			if gotValid, _ := parsed["valid"].(bool); gotValid != wantValid {
				t.Fatalf("case %s: valid=%v, want %v (payload=%s)", tc.ID, gotValid, wantValid, res)
			}
		})
	}
}

func TestGovernedKernelBudgetsAndAudit(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("open commerce: %v", err)
	}
	defer c.Close()

	// Fresh store has an empty verified audit chain.
	emptyVerify, err := c.KernelAudit().VerifyChain()
	if err != nil {
		t.Fatalf("verify empty chain: %v", err)
	}
	if entries, _ := mustParseMap(t, emptyVerify)["entries"].(float64); entries != 0 {
		t.Fatalf("expected 0 entries on fresh store, got %v", entries)
	}

	now := time.Now().UTC()
	budgetDef := map[string]any{
		"budget_id":    "budget:go-agent-1",
		"principal_id": "agent:go-buyer",
		"tenant_id":    "tenant:go",
		"store_id":     "store:go",
		"limit":        map[string]any{"amount": "100.00", "currency": "USD"},
		"valid_from":   now.Add(-5 * time.Minute).Format(time.RFC3339),
		"expires_at":   now.Add(7 * 24 * time.Hour).Format(time.RFC3339),
	}

	provRaw, err := c.ProvisionEconomicBudget(mustJSON(t, budgetDef))
	if err != nil {
		t.Fatalf("provision budget: %v", err)
	}
	prov := mustParseMap(t, provRaw)
	if prov["available"].(map[string]any)["amount"] != "100.00" {
		t.Fatalf("unexpected available balance: %s", provRaw)
	}

	// Idempotent re-provisioning succeeds.
	if _, err := c.ProvisionEconomicBudget(mustJSON(t, budgetDef)); err != nil {
		t.Fatalf("idempotent re-provision: %v", err)
	}

	policy := map[string]any{
		"version":                "go-budget-v1",
		"trusted_authority_keys": map[string]any{},
		"commands": map[string]any{
			"payments.create": map[string]any{
				"required_capabilities":     []string{"payments.create"},
				"requires_approval":         false,
				"requires_tenant":           true,
				"requires_store":            true,
				"allowed_tenant_ids":        []string{"tenant:go"},
				"allowed_store_ids":         []string{"store:go"},
				"requires_agent_delegation": true,
				"requires_signed_authority": false,
			},
		},
	}

	makeCmd := func(cmdID, idemKey, amount string) string {
		return mustJSON(t, map[string]any{
			"contract_version": "1.0",
			"command_id":       cmdID,
			"idempotency_key":  idemKey,
			"command_type":     "payments.create",
			"store_id":         "store:go",
			"policy_version":   "go-budget-v1",
			"principal": map[string]any{
				"id":           "agent:go-buyer",
				"kind":         "agent",
				"tenant_id":    "tenant:go",
				"delegated_by": "operator:go-owner",
				"capabilities": []string{"payments.create"},
			},
			"commitment": map[string]any{
				"budget_id": "budget:go-agent-1",
				"amount":    map[string]any{"amount": amount, "currency": "USD"},
			},
			"payload": map[string]any{
				"amount":         amount,
				"currency":       "USD",
				"payment_method": "credit_card",
			},
			"mode":      "apply",
			"issued_at": now.Format(time.RFC3339),
		})
	}

	policyJSON := mustJSON(t, policy)
	receiptRaw, err := c.ExecuteKernelCommand(
		makeCmd("11111111-1111-4111-8111-111111111111", "go-budget-pay-1", "42.50"),
		policyJSON,
	)
	if err != nil {
		t.Fatalf("execute governed payment: %v", err)
	}
	receipt := mustParseMap(t, receiptRaw)
	if receipt["status"] != "succeeded" {
		t.Fatalf("expected succeeded receipt, got %s", receiptRaw)
	}

	// Overrun ($70.00 > $57.50 remaining) is cleanly rejected with kernel.budget_exceeded.
	overrunRaw, err := c.ExecuteKernelCommand(
		makeCmd("22222222-2222-4222-8222-222222222222", "go-budget-pay-overrun", "70.00"),
		policyJSON,
	)
	if err != nil {
		t.Fatalf("execute overrun payment: %v", err)
	}
	overrun := mustParseMap(t, overrunRaw)
	if overrun["status"] != "rejected" || overrun["error_code"] != "kernel.budget_exceeded" {
		t.Fatalf("expected budget_exceeded rejection, got %s", overrunRaw)
	}

	// Budget status, listing, and commitment trail reflect exact decimal math.
	statusRaw, err := c.EconomicBudgetStatus("budget:go-agent-1")
	if err != nil {
		t.Fatalf("budget status: %v", err)
	}
	status := mustParseMap(t, statusRaw)
	if status["committed"].(map[string]any)["amount"] != "42.50" || status["available"].(map[string]any)["amount"] != "57.50" {
		t.Fatalf("unexpected budget balances: %s", statusRaw)
	}

	listedRaw, err := c.ListEconomicBudgets(mustJSON(t, map[string]any{
		"principal_id": "agent:go-buyer",
		"currency":     "USD",
	}))
	if err != nil {
		t.Fatalf("list budgets: %v", err)
	}
	listed := mustParseSlice(t, listedRaw)
	if len(listed) != 1 {
		t.Fatalf("expected 1 listed budget, got %d", len(listed))
	}

	commitmentsRaw, err := c.ListEconomicBudgetCommitments("budget:go-agent-1", 10)
	if err != nil {
		t.Fatalf("list commitments: %v", err)
	}
	commitments := mustParseSlice(t, commitmentsRaw)
	if len(commitments) != 1 || commitments[0]["idempotency_key"] != "go-budget-pay-1" {
		t.Fatalf("unexpected commitments: %s", commitmentsRaw)
	}

	// Audit chain, checkpoint, bundle export, offline verification, and tamper detection.
	checkpointJSON, err := c.KernelAudit().Checkpoint()
	if err != nil {
		t.Fatalf("checkpoint: %v", err)
	}
	ok, err := c.KernelAudit().VerifyCheckpoint(checkpointJSON)
	if err != nil || !ok {
		t.Fatalf("verify checkpoint: ok=%v err=%v", ok, err)
	}

	bundleJSON, err := c.KernelAudit().ExportBundle()
	if err != nil {
		t.Fatalf("export bundle: %v", err)
	}
	verifyRaw, err := VerifyAuditBundle(bundleJSON)
	if err != nil {
		t.Fatalf("offline verify bundle: %v", err)
	}
	if valid, _ := mustParseMap(t, verifyRaw)["valid"].(bool); !valid {
		t.Fatalf("expected exported bundle to verify valid, got %s", verifyRaw)
	}

	// Tampering a single cent in the receipt breaks the hash chain offline.
	tampered := strings.Replace(bundleJSON, `"42.50"`, `"42.51"`, 1)
	tamperedVerifyRaw, err := VerifyAuditBundle(tampered)
	if err != nil {
		t.Fatalf("offline verify tampered bundle: %v", err)
	}
	if valid, _ := mustParseMap(t, tamperedVerifyRaw)["valid"].(bool); valid {
		t.Fatalf("tampered bundle must NOT verify valid: %s", tamperedVerifyRaw)
	}
}

func TestEconomicAgentRuntimeAndIntrospection(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("open commerce: %v", err)
	}
	defer c.Close()

	// 1. Introspection: Backend, HealthCheck, MetricsSnapshot
	backend, err := c.Backend()
	if err != nil {
		t.Fatalf("backend: %v", err)
	}
	if backend != "sqlite" {
		t.Fatalf("backend=%q, want sqlite", backend)
	}

	health, err := c.HealthCheck()
	if err != nil {
		t.Fatalf("health check: %v", err)
	}
	if !health.Healthy || !health.DatabaseReachable || health.Backend != "sqlite" || health.CheckedAt == "" {
		t.Fatalf("unexpected health: %+v", health)
	}

	metrics, err := c.MetricsSnapshot()
	if err != nil {
		t.Fatalf("metrics snapshot: %v", err)
	}
	_ = metrics.RedGlobal.Requests

	// 2. Cart tax & promotions helpers on Commerce (using governed cart item + shipping address setup)
	cart, err := c.Carts().Create("", "USD")
	if err != nil {
		t.Fatalf("create cart: %v", err)
	}
	cartPolicy := mustJSON(t, map[string]any{
		"version":                "go-cart-v1",
		"trusted_authority_keys": map[string]any{},
		"commands": map[string]any{
			"carts.item.add": map[string]any{
				"required_capabilities":     []string{"carts.item.add"},
				"requires_approval":         false,
				"requires_tenant":           true,
				"requires_store":            true,
				"allowed_tenant_ids":        []string{"tenant:go"},
				"allowed_store_ids":         []string{"store:go"},
				"requires_agent_delegation": true,
				"requires_signed_authority": false,
			},
			"carts.shipping_address.set": map[string]any{
				"required_capabilities":     []string{"carts.shipping_address.set"},
				"requires_approval":         false,
				"requires_tenant":           true,
				"requires_store":            true,
				"allowed_tenant_ids":        []string{"tenant:go"},
				"allowed_store_ids":         []string{"store:go"},
				"requires_agent_delegation": true,
				"requires_signed_authority": false,
			},
		},
	})
	nowCart := time.Now().UTC().Format(time.RFC3339)
	addItemCmd := mustJSON(t, map[string]any{
		"contract_version": "1.0",
		"command_id":       "77777777-7777-4777-8777-777777777777",
		"idempotency_key":  "go-cart-add-item-1",
		"command_type":     "carts.item.add",
		"store_id":         "store:go",
		"policy_version":   "go-cart-v1",
		"principal": map[string]any{
			"id":           "agent:go-cart",
			"kind":         "agent",
			"tenant_id":    "tenant:go",
			"delegated_by": "operator:go-owner",
			"capabilities": []string{"carts.item.add", "carts.shipping_address.set"},
		},
		"payload": map[string]any{
			"cart_id": cart.ID,
			"item": map[string]any{
				"sku":        "GO-TAX-1",
				"name":       "Widget",
				"quantity":   2,
				"unit_price": "25.00",
			},
		},
		"mode":      "apply",
		"issued_at": nowCart,
	})
	if res, err := c.ExecuteKernelCommand(addItemCmd, cartPolicy); err != nil || mustParseMap(t, res)["status"] != "succeeded" {
		t.Fatalf("add cart item via kernel: err=%v res=%s", err, res)
	}
	setAddrCmd := mustJSON(t, map[string]any{
		"contract_version": "1.0",
		"command_id":       "88888888-8888-4888-8888-888888888888",
		"idempotency_key":  "go-cart-set-addr-1",
		"command_type":     "carts.shipping_address.set",
		"store_id":         "store:go",
		"policy_version":   "go-cart-v1",
		"principal": map[string]any{
			"id":           "agent:go-cart",
			"kind":         "agent",
			"tenant_id":    "tenant:go",
			"delegated_by": "operator:go-owner",
			"capabilities": []string{"carts.item.add", "carts.shipping_address.set"},
		},
		"payload": map[string]any{
			"cart_id": cart.ID,
			"address": map[string]any{
				"first_name":  "Grace",
				"last_name":   "Hopper",
				"line1":       "100 Market St",
				"city":        "San Francisco",
				"state":       "CA",
				"postal_code": "94105",
				"country":     "US",
			},
		},
		"mode":      "apply",
		"issued_at": nowCart,
	})
	if res, err := c.ExecuteKernelCommand(setAddrCmd, cartPolicy); err != nil || mustParseMap(t, res)["status"] != "succeeded" {
		t.Fatalf("set cart shipping address via kernel: err=%v res=%s", err, res)
	}
	taxRaw, err := c.CalculateCartTax(cart.ID)
	if err != nil {
		t.Fatalf("calculate cart tax: %v", err)
	}
	taxMap := mustParseMap(t, taxRaw)
	if subtotal, _ := taxMap["subtotal"].(string); !sameDecimal(subtotal, "50.00") {
		t.Fatalf("expected tax subtotal 50.00, got %s", taxRaw)
	}
	promoRaw, err := c.ApplyCartPromotions(cart.ID)
	if err != nil {
		t.Fatalf("apply cart promotions: %v", err)
	}
	if _, ok := mustParseMap(t, promoRaw)["total_discount"]; !ok {
		t.Fatalf("expected total_discount field in promotions result: %s", promoRaw)
	}

	// 3. EconomicAgentRuntime: preview -> promote -> replay -> approval gate -> fail-closed
	agent := map[string]any{
		"id":           "agent:go-treasury",
		"principal_id": "operator:go-owner",
		"role":         "payments",
		"tenant_id":    "tenant:go",
		"store_id":     "store:go",
		"capabilities": []string{"payments.create"},
	}
	authority := map[string]any{
		"version": "go-authority-v1",
		"commands": map[string]any{
			"payments.create": map[string]any{
				"capability":       "payments.create",
				"autonomous_up_to": map[string]any{"amount": "20.00", "currency": "USD"},
				"approval_up_to":   map[string]any{"amount": "100.00", "currency": "USD"},
			},
		},
	}

	runtime, err := c.Agent(mustJSON(t, agent), mustJSON(t, authority))
	if err != nil {
		t.Fatalf("create agent runtime: %v", err)
	}

	idRaw, err := runtime.Identity()
	if err != nil {
		t.Fatalf("identity: %v", err)
	}
	idMap := mustParseMap(t, idRaw)
	if idMap["id"] != "agent:go-treasury" || idMap["store_id"] != "store:go" {
		t.Fatalf("unexpected identity: %s", idRaw)
	}

	nowISO := time.Now().UTC().Format(time.RFC3339)
	payIntent := map[string]any{
		"intent_id":       "33333333-3333-4333-8333-333333333333",
		"idempotency_key": "go-intent-pay-1",
		"verb":            "pay",
		"agent_id":        agent["id"],
		"principal_id":    agent["principal_id"],
		"tenant_id":       agent["tenant_id"],
		"store_id":        agent["store_id"],
		"commitment":      map[string]any{"amount": map[string]any{"amount": "12.34", "currency": "USD"}},
		"payload": map[string]any{
			"amount":         "12.34",
			"currency":       "USD",
			"payment_method": "credit_card",
		},
		"created_at": nowISO,
	}

	previewRaw, err := runtime.PreviewIntent(mustJSON(t, payIntent))
	if err != nil {
		t.Fatalf("preview intent: %v", err)
	}
	if mustParseMap(t, previewRaw)["status"] != "previewed" {
		t.Fatalf("expected previewed receipt, got %s", previewRaw)
	}
	paymentsBefore, err := c.Payments().List()
	if err != nil {
		t.Fatalf("list payments before apply: %v", err)
	}
	if len(paymentsBefore) != 0 {
		t.Fatalf("preview must not mutate payments, got %d", len(paymentsBefore))
	}

	appliedRaw, err := runtime.ApplyIntent(mustJSON(t, payIntent))
	if err != nil {
		t.Fatalf("apply intent: %v", err)
	}
	applied := mustParseMap(t, appliedRaw)
	if applied["status"] != "succeeded" {
		t.Fatalf("expected succeeded receipt, got %s", appliedRaw)
	}

	// Idempotent replay returns identical receipt_id without duplicating the payment.
	replayRaw, err := runtime.ApplyIntent(mustJSON(t, payIntent))
	if err != nil {
		t.Fatalf("replay intent: %v", err)
	}
	if mustParseMap(t, replayRaw)["receipt_id"] != applied["receipt_id"] {
		t.Fatalf("replay receipt mismatch: %s vs %s", replayRaw, appliedRaw)
	}
	paymentsAfter, err := c.Payments().List()
	if err != nil {
		t.Fatalf("list payments after apply: %v", err)
	}
	if len(paymentsAfter) != 1 {
		t.Fatalf("expected exactly 1 payment after replay, got %d", len(paymentsAfter))
	}

	// Above autonomous_up_to requires operator approval.
	overAutonomous := map[string]any{
		"intent_id":       "44444444-4444-4444-8444-444444444444",
		"idempotency_key": "go-intent-pay-approval",
		"verb":            "pay",
		"agent_id":        agent["id"],
		"principal_id":    agent["principal_id"],
		"tenant_id":       agent["tenant_id"],
		"store_id":        agent["store_id"],
		"commitment":      map[string]any{"amount": map[string]any{"amount": "30.00", "currency": "USD"}},
		"payload": map[string]any{
			"amount":         "30.00",
			"currency":       "USD",
			"payment_method": "credit_card",
		},
		"created_at": nowISO,
	}
	rejRaw, err := runtime.PreviewIntent(mustJSON(t, overAutonomous))
	if err != nil {
		t.Fatalf("preview over-autonomous: %v", err)
	}
	rej := mustParseMap(t, rejRaw)
	if rej["status"] != "rejected" {
		t.Fatalf("expected rejected receipt above autonomous limit, got %s", rejRaw)
	}

	// Impostor agent_id fails closed.
	impostor := map[string]any{
		"intent_id":       "55555555-5555-4555-8555-555555555555",
		"idempotency_key": "go-intent-impostor",
		"verb":            "pay",
		"agent_id":        "agent:impostor",
		"principal_id":    agent["principal_id"],
		"tenant_id":       agent["tenant_id"],
		"store_id":        agent["store_id"],
		"commitment":      map[string]any{"amount": map[string]any{"amount": "5.00", "currency": "USD"}},
		"payload": map[string]any{
			"amount":         "5.00",
			"currency":       "USD",
			"payment_method": "credit_card",
		},
		"created_at": nowISO,
	}
	if _, err := runtime.PreviewIntent(mustJSON(t, impostor)); err == nil || !strings.Contains(err.Error(), "identity does not match") {
		t.Fatalf("expected identity mismatch error, got %v", err)
	}

	// Unsupported verb fails closed.
	quoteIntent := map[string]any{
		"intent_id":       "66666666-6666-4666-8666-666666666666",
		"idempotency_key": "go-intent-quote",
		"verb":            "quote",
		"agent_id":        agent["id"],
		"principal_id":    agent["principal_id"],
		"tenant_id":       agent["tenant_id"],
		"store_id":        agent["store_id"],
		"commitment":      nil,
		"payload":         map[string]any{},
		"created_at":      nowISO,
	}
	if _, err := runtime.PreviewIntent(mustJSON(t, quoteIntent)); err == nil || !strings.Contains(err.Error(), "no atomic governed execution mapping") {
		t.Fatalf("expected unsupported verb error, got %v", err)
	}
}

func TestStateProofExportAndOfflineVerification(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("open commerce: %v", err)
	}
	defer c.Close()

	// 1. Export unsigned CNSA 2.0 (SHA-384) store state proof & verify offline.
	proofJSON, err := c.KernelAudit().ExportStateProof("store:go-proof-test")
	if err != nil {
		t.Fatalf("export state proof: %v", err)
	}
	proof := mustParseMap(t, proofJSON)
	if proof["schema_version"] != "stateset.state_proof.v1" || proof["hash_algorithm"] != "sha384-jcs-v1" {
		t.Fatalf("unexpected state proof header: %s", proofJSON)
	}
	if proof["store_id"] != "store:go-proof-test" {
		t.Fatalf("unexpected store_id: %v", proof["store_id"])
	}

	verifyRaw, err := VerifyStateProof(proofJSON)
	if err != nil {
		t.Fatalf("verify state proof: %v", err)
	}
	if valid, _ := mustParseMap(t, verifyRaw)["valid"].(bool); !valid {
		t.Fatalf("expected valid state proof, got %s", verifyRaw)
	}

	// Tampering a leaf field must fail offline SHA-384 Merkle verification.
	tamperedProof := strings.Replace(proofJSON, `"record_count":0`, `"record_count":99`, 1)
	tamperedRaw, err := VerifyStateProof(tamperedProof)
	if err != nil {
		t.Fatalf("verify tampered proof: %v", err)
	}
	if valid, _ := mustParseMap(t, tamperedRaw)["valid"].(bool); valid {
		t.Fatalf("tampered state proof must NOT verify valid: %s", tamperedRaw)
	}

	// 2. Ed25519 signed state proof export & offline verification.
	edSeedHex := strings.Repeat("42", 32)
	edEnvelopeRaw, err := c.KernelAudit().ExportSignedStateProof("operator:go-node", edSeedHex, "store:go-proof-test")
	if err != nil {
		t.Fatalf("export Ed25519 signed state proof: %v", err)
	}
	edEnv := mustParseMap(t, edEnvelopeRaw)
	edPK, _ := edEnv["public_key_hex"].(string)
	edSignedJSON := mustJSON(t, edEnv["signed_state_proof"])
	edCheckRaw, err := VerifySignedStateProof(edSignedJSON, edPK)
	if err != nil {
		t.Fatalf("verify Ed25519 signed state proof: %v", err)
	}
	if valid, _ := mustParseMap(t, edCheckRaw)["valid"].(bool); !valid {
		t.Fatalf("expected valid Ed25519 signed state proof, got %s", edCheckRaw)
	}
	// Tampering store_id must invalidate the Ed25519 signature.
	edTamperedRaw, err := VerifySignedStateProof(strings.Replace(edSignedJSON, "store:go-proof-test", "store:go-tampered", 1), edPK)
	if err != nil {
		t.Fatalf("verify tampered Ed25519 proof: %v", err)
	}
	if valid, _ := mustParseMap(t, edTamperedRaw)["valid"].(bool); valid {
		t.Fatalf("tampered Ed25519 proof must NOT verify valid: %s", edTamperedRaw)
	}

	// 3. CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof export & offline verification.
	pqcSeedHex := strings.Repeat("55", 32)
	pqcEnvelopeRaw, err := c.KernelAudit().ExportSignedStateProofMlDsa87("operator:go-cnsa2", pqcSeedHex, "store:go-proof-test")
	if err != nil {
		t.Fatalf("export ML-DSA-87 signed state proof: %v", err)
	}
	pqcEnv := mustParseMap(t, pqcEnvelopeRaw)
	pqcPK, _ := pqcEnv["public_key_hex"].(string)
	pqcSignedJSON := mustJSON(t, pqcEnv["signed_state_proof"])
	pqcCheckRaw, err := VerifySignedStateProofMlDsa87(pqcSignedJSON, pqcPK)
	if err != nil {
		t.Fatalf("verify ML-DSA-87 signed state proof: %v", err)
	}
	if valid, _ := mustParseMap(t, pqcCheckRaw)["valid"].(bool); !valid {
		t.Fatalf("expected valid ML-DSA-87 signed state proof, got %s", pqcCheckRaw)
	}
	// Tampering store_id must invalidate the ML-DSA-87 signature.
	pqcTamperedRaw, err := VerifySignedStateProofMlDsa87(strings.Replace(pqcSignedJSON, "store:go-proof-test", "store:go-tampered", 1), pqcPK)
	if err != nil {
		t.Fatalf("verify tampered ML-DSA-87 proof: %v", err)
	}
	if valid, _ := mustParseMap(t, pqcTamperedRaw)["valid"].(bool); valid {
		t.Fatalf("tampered ML-DSA-87 proof must NOT verify valid: %s", pqcTamperedRaw)
	}

	// 4. Golden cross-language Ed25519 signed state proof conformance vector.
	vecRaw, err := os.ReadFile(filepath.Join("..", "..", "test-vectors", "signed-state-proof-ed25519-v1.json"))
	if err != nil {
		t.Fatalf("read signed state proof vector: %v", err)
	}
	var signedVec struct {
		PublicKeyHex     string          `json:"public_key_hex"`
		SignedStateProof json.RawMessage `json:"signed_state_proof"`
	}
	if err := json.Unmarshal(vecRaw, &signedVec); err != nil {
		t.Fatalf("parse signed state proof vector: %v", err)
	}
	vecVerifyRaw, err := VerifySignedStateProof(string(signedVec.SignedStateProof), signedVec.PublicKeyHex)
	if err != nil {
		t.Fatalf("verify signed state proof vector: %v", err)
	}
	if valid, _ := mustParseMap(t, vecVerifyRaw)["valid"].(bool); !valid {
		t.Fatalf("golden signed state proof vector failed: %s", vecVerifyRaw)
	}

	// 5. Golden cross-language 2-of-3 Ed25519 quorum state proof conformance vector.
	quorumRaw, err := os.ReadFile(filepath.Join("..", "..", "test-vectors", "quorum-state-proof-ed25519-v1.json"))
	if err != nil {
		t.Fatalf("read quorum state proof vector: %v", err)
	}
	var quorumVec struct {
		RequiredThreshold int             `json:"required_threshold"`
		TrustedKeys       json.RawMessage `json:"trusted_keys"`
		QuorumStateProof  json.RawMessage `json:"quorum_state_proof"`
	}
	if err := json.Unmarshal(quorumRaw, &quorumVec); err != nil {
		t.Fatalf("parse quorum state proof vector: %v", err)
	}
	qPassRaw, err := VerifyQuorumStateProof(string(quorumVec.QuorumStateProof), string(quorumVec.TrustedKeys), quorumVec.RequiredThreshold)
	if err != nil {
		t.Fatalf("verify 2-of-3 quorum vector: %v", err)
	}
	if valid, _ := mustParseMap(t, qPassRaw)["valid"].(bool); !valid {
		t.Fatalf("golden 2-of-3 quorum vector failed: %s", qPassRaw)
	}

	// Requiring 3-of-3 on the 2-signature vector must fail cleanly.
	qShortRaw, err := VerifyQuorumStateProof(string(quorumVec.QuorumStateProof), string(quorumVec.TrustedKeys), 3)
	if err != nil {
		t.Fatalf("verify 3-of-3 shortfall: %v", err)
	}
	if valid, _ := mustParseMap(t, qShortRaw)["valid"].(bool); valid {
		t.Fatalf("3-of-3 threshold must NOT pass with 2 signatures: %s", qShortRaw)
	}
}

func TestApprovalsAndOutboxLifecycle(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:): %v", err)
	}
	defer c.Close()

	createdRaw, err := c.Approvals().Create(`{
		"command_type": "payments.create_refund",
		"idempotency_key": "go-approval-1",
		"requested_by": "agent:refund-bot",
		"tenant_id": "tenant:acme",
		"store_id": "store:prod",
		"scope": "payments.create_refund",
		"reason": "Damaged shipment",
		"amount": { "amount": "149.99", "currency": "USD" },
		"payload_summary": { "order_id": "ord-go-1" }
	}`)
	if err != nil {
		t.Fatalf("Approvals.Create: %v", err)
	}
	created := mustParseMap(t, createdRaw)
	approvalID, _ := created["id"].(string)
	if approvalID == "" {
		t.Fatalf("expected approval id, got %s", createdRaw)
	}
	if status, _ := created["status"].(string); status != "pending" {
		t.Fatalf("expected pending status, got %q", status)
	}

	byKeyRaw, err := c.Approvals().GetByIdempotencyKey("go-approval-1")
	if err != nil {
		t.Fatalf("Approvals.GetByIdempotencyKey: %v", err)
	}
	if id, _ := mustParseMap(t, byKeyRaw)["id"].(string); id != approvalID {
		t.Fatalf("GetByIdempotencyKey mismatch: got %q want %q", id, approvalID)
	}

	// Self-approval must fail closed.
	if _, err := c.Approvals().Approve(approvalID, `{"decided_by":"agent:refund-bot"}`); err == nil {
		t.Fatalf("expected self-approval to fail closed")
	}

	approvedRaw, err := c.Approvals().Approve(approvalID, `{"decided_by":"operator:alice","note":"verified"}`)
	if err != nil {
		t.Fatalf("Approvals.Approve: %v", err)
	}
	if status, _ := mustParseMap(t, approvedRaw)["status"].(string); status != "approved" {
		t.Fatalf("expected approved status, got %q", status)
	}

	evidenceRaw, err := c.Approvals().EvidenceFor(approvalID)
	if err != nil {
		t.Fatalf("Approvals.EvidenceFor: %v", err)
	}
	evidence := mustParseMap(t, evidenceRaw)
	if evidence["approval_id"] != approvalID || evidence["approved_by"] != "operator:alice" {
		t.Fatalf("unexpected evidence: %s", evidenceRaw)
	}

	// Outbox received kernel.approval.created + kernel.approval.approved atomically.
	healthBefore, err := c.Outbox().DeliveryHealth()
	if err != nil {
		t.Fatalf("Outbox.DeliveryHealth: %v", err)
	}
	if healthBefore.Ready < 2 || healthBefore.DeadLettered != 0 {
		t.Fatalf("unexpected initial outbox health: %+v", healthBefore)
	}

	claimedRaw, err := c.Outbox().ClaimPending("worker-go-1", 1, 30)
	if err != nil {
		t.Fatalf("Outbox.ClaimPending: %v", err)
	}
	var claimed []map[string]any
	if err := json.Unmarshal([]byte(claimedRaw), &claimed); err != nil || len(claimed) != 1 {
		t.Fatalf("expected 1 claimed event, got %s (err=%v)", claimedRaw, err)
	}
	evID, _ := claimed[0]["id"].(string)
	leaseToken, _ := claimed[0]["lease_owner"].(string)
	if evID == "" || leaseToken == "" {
		t.Fatalf("expected id and lease_owner on claimed event: %s", claimedRaw)
	}

	// Fail with maxAttempts=1 -> dead-lettered immediately.
	failed, err := c.Outbox().RecordFailureBy(evID, leaseToken, "downstream 503", 0, 1)
	if err != nil || !failed {
		t.Fatalf("Outbox.RecordFailureBy: updated=%v err=%v", failed, err)
	}
	deadRaw, err := c.Outbox().DeadLetters(10)
	if err != nil {
		t.Fatalf("Outbox.DeadLetters: %v", err)
	}
	var dead []map[string]any
	if err := json.Unmarshal([]byte(deadRaw), &dead); err != nil || len(dead) != 1 {
		t.Fatalf("expected 1 dead letter, got %s", deadRaw)
	}

	// Redrive dead letter and publish all ready events cleanly.
	redriven, err := c.Outbox().RedriveDeadLetter(evID, true)
	if err != nil || !redriven {
		t.Fatalf("Outbox.RedriveDeadLetter: redriven=%v err=%v", redriven, err)
	}
	reclaimedRaw, err := c.Outbox().ClaimPending("worker-go-2", 10, 30)
	if err != nil {
		t.Fatalf("Outbox.ClaimPending (reclaim): %v", err)
	}
	var reclaimed []map[string]any
	if err := json.Unmarshal([]byte(reclaimedRaw), &reclaimed); err != nil || len(reclaimed) < 2 {
		t.Fatalf("expected >= 2 reclaimed events, got %s", reclaimedRaw)
	}
	for _, ev := range reclaimed {
		id, _ := ev["id"].(string)
		tok, _ := ev["lease_owner"].(string)
		ack, err := c.Outbox().MarkPublishedBy(id, tok)
		if err != nil || !ack {
			t.Fatalf("Outbox.MarkPublishedBy(%s): ack=%v err=%v", id, ack, err)
		}
	}

	healthAfter, err := c.Outbox().DeliveryHealth()
	if err != nil {
		t.Fatalf("Outbox.DeliveryHealth (after): %v", err)
	}
	if healthAfter.Ready != 0 || healthAfter.DeadLettered != 0 || healthAfter.Published < 2 {
		t.Fatalf("unexpected final outbox health: %+v", healthAfter)
	}

	edCpRaw, err := c.KernelAudit().SignedCheckpointEd25519Hex("operator:go-ed", "ed-key-1", strings.Repeat("42", 32))
	if err != nil {
		t.Fatalf("KernelAudit.SignedCheckpointEd25519Hex: %v", err)
	}
	edCp := mustParseMap(t, edCpRaw)
	if pk, _ := edCp["public_key_hex"].(string); len(pk) != 64 {
		t.Fatalf("expected 64-char Ed25519 public key hex, got %s", edCpRaw)
	}
}
