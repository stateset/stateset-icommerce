package stateset

import (
	"crypto/ed25519"
	"crypto/rand"
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"strings"
	"testing"
	"time"
)

func computeX402BatchLeafHashGo(t *testing.T, intent *X402PaymentIntent, signingHash []byte, rawSig []byte) string {
	t.Helper()
	if intent.SequenceNumber == nil {
		t.Fatal("intent missing sequence_number")
	}
	idBytes, err := hex.DecodeString(strings.ReplaceAll(intent.ID, "-", ""))
	if err != nil {
		t.Fatalf("decode intent id: %v", err)
	}
	writeU64BE := func(h interface{ Write([]byte) (int, error) }, v uint64) {
		var buf [8]byte
		binary.BigEndian.PutUint64(buf[:], v)
		h.Write(buf[:])
	}

	h := sha256.New()
	h.Write(idBytes)
	writeU64BE(h, *intent.SequenceNumber)
	h.Write([]byte(intent.PayerAddress))
	h.Write([]byte(intent.PayeeAddress))
	writeU64BE(h, intent.Amount)
	h.Write([]byte(strings.ToLower(intent.Asset)))
	h.Write([]byte(intent.Network))
	writeU64BE(h, intent.ChainID)
	writeU64BE(h, intent.Nonce)
	writeU64BE(h, intent.ValidUntil)
	h.Write(signingHash)
	h.Write([]byte("ed25519"))
	h.Write([]byte{1})
	writeU64BE(h, uint64(len(rawSig)))
	h.Write(rawSig)
	h.Write([]byte{0})
	return "0x" + hex.EncodeToString(h.Sum(nil))
}

func TestParityTranche5EventsKernelAuditAndTax(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer c.Close()

	// 1. Commerce Events & Webhooks (+2: TryRegisterWebhook, EmitEvent)
	badName := "bad-local-try"
	badID, err := c.Events().TryRegisterWebhook(CreateWebhookInput{
		Name: &badName,
		URL:  "http://127.0.0.1:9999/hook",
	})
	if err != nil {
		t.Fatalf("TryRegisterWebhook(loopback) unexpected error: %v", err)
	}
	if badID != nil {
		t.Fatalf("expected nil ID for unsafe loopback webhook, got %q", *badID)
	}

	goodName := "try-hook"
	goodID, err := c.Events().TryRegisterWebhook(CreateWebhookInput{
		Name: &goodName,
		URL:  "https://example.com/webhooks/go-try",
	})
	if err != nil || goodID == nil || *goodID == "" {
		t.Fatalf("TryRegisterWebhook(https) failed: id=%v err=%v", goodID, err)
	}

	sub, err := c.Events().Subscribe()
	if err != nil {
		t.Fatalf("Events.Subscribe failed: %v", err)
	}
	defer sub.Close()

	emittedCustomerID := "11111111-2222-4333-8444-555555555555"
	eventPayload := mustJSON(t, map[string]any{
		"type":        "customer_created",
		"customer_id": emittedCustomerID,
		"email":       "emitted-go@example.com",
		"timestamp":   time.Now().UTC().Format(time.RFC3339Nano),
	})
	if err := c.Events().EmitEvent(eventPayload); err != nil {
		t.Fatalf("Events.EmitEvent failed: %v", err)
	}
	receivedRaw, err := sub.TryRecv()
	if err != nil || len(receivedRaw) == 0 {
		t.Fatalf("EventSubscription.TryRecv failed: raw=%q err=%v", string(receivedRaw), err)
	}
	received := mustParseMap(t, string(receivedRaw))
	if received["customer_id"] != emittedCustomerID {
		t.Fatalf("expected emitted customer_id %s, got %+v", emittedCustomerID, received)
	}
	if err := c.Events().EmitEvent("not-valid-json"); err == nil {
		t.Fatal("expected error for invalid event JSON")
	}

	// 2. KernelAudit (+1: SignedCheckpoint)
	if _, err := c.KernelAudit().SignedCheckpoint("signer:go", "key:1", make([]byte, 16)); err == nil {
		t.Fatal("expected validation error for 16-byte Ed25519 seed")
	}
	_, auditPriv, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatalf("ed25519.GenerateKey: %v", err)
	}
	signedCheckpointJSON, err := c.KernelAudit().SignedCheckpoint("signer:go-ops", "ed25519:v1", auditPriv.Seed())
	if err != nil {
		t.Fatalf("KernelAudit.SignedCheckpoint failed: %v", err)
	}
	signedCheckpoint := mustParseMap(t, signedCheckpointJSON)
	if signedCheckpoint["signer_id"] != "signer:go-ops" || signedCheckpoint["key_id"] != "ed25519:v1" {
		t.Fatalf("unexpected signed checkpoint metadata: %+v", signedCheckpoint)
	}
	if sig, _ := signedCheckpoint["signature"].(string); sig == "" {
		t.Fatalf("expected non-empty checkpoint signature: %+v", signedCheckpoint)
	}

	// 3. Tax (+2: CustomerIsExemptOn, GetRatesForAddress)
	tax := c.Tax()
	customer, err := c.Customers().Create("tax-on-date@example.com", "Ada", "Lovelace", "")
	if err != nil {
		t.Fatalf("Customers.Create failed: %v", err)
	}
	jur, err := tax.CreateJurisdiction(CreateTaxJurisdictionInput{
		Name:        "Go Parity State",
		Code:        "ZZ-GP",
		Level:       "state",
		CountryCode: "ZZ",
		StateCode:   "GP",
	})
	if err != nil {
		t.Fatalf("Tax.CreateJurisdiction failed: %v", err)
	}
	createdRate, err := tax.CreateRate(CreateTaxRateInput{
		JurisdictionID:  jur.ID,
		TaxType:         "sales_tax",
		ProductCategory: "standard",
		Rate:            "0.0750",
		Name:            "Go Parity Sales Tax",
		Priority:        1,
		EffectiveFrom:   "2026-01-01",
	})
	if err != nil {
		t.Fatalf("Tax.CreateRate failed: %v", err)
	}

	addr := TaxAddress{Country: "ZZ", State: "GP", PostalCode: "94105"}
	rates, err := tax.GetRatesForAddress(addr, "standard", "2026-06-15")
	if err != nil || len(rates) == 0 {
		t.Fatalf("Tax.GetRatesForAddress failed: len=%d err=%v", len(rates), err)
	}
	foundRate := false
	for _, r := range rates {
		if r.ID == createdRate.ID && r.Rate == "0.0750" {
			foundRate = true
			break
		}
	}
	if !foundRate {
		t.Fatalf("expected rate %s (0.0750) in GetRatesForAddress result, got %+v", createdRate.ID, rates)
	}

	ex, err := tax.CreateExemption(CreateTaxExemptionInput{
		CustomerID:        customer.ID,
		ExemptionType:     "resale",
		CertificateNumber: "RESALE-T5-GO",
		JurisdictionIDs:   []string{jur.ID},
		ExemptCategories:  []string{"standard"},
		EffectiveFrom:     "2026-03-01",
		ExpiresAt:         "2026-09-30",
	})
	if err != nil {
		t.Fatalf("Tax.CreateExemption failed: %v", err)
	}
	if _, err := tax.VerifyExemption(ex.ID, true); err != nil {
		t.Fatalf("Tax.VerifyExemption failed: %v", err)
	}

	exemptMidYear, err := tax.CustomerIsExemptOn(customer.ID, "2026-06-15")
	if err != nil || !exemptMidYear {
		t.Fatalf("expected CustomerIsExemptOn(2026-06-15)=true, got %v err=%v", exemptMidYear, err)
	}
	exemptBeforeStart, err := tax.CustomerIsExemptOn(customer.ID, "2026-02-01")
	if err != nil || exemptBeforeStart {
		t.Fatalf("expected CustomerIsExemptOn(2026-02-01)=false, got %v err=%v", exemptBeforeStart, err)
	}
	exemptAfterEnd, err := tax.CustomerIsExemptOn(customer.ID, "2026-11-01")
	if err != nil || exemptAfterEnd {
		t.Fatalf("expected CustomerIsExemptOn(2026-11-01)=false, got %v err=%v", exemptAfterEnd, err)
	}
}

func TestParityTranche5X402FullAgenticCommerce(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer c.Close()

	x402 := c.X402()

	// 1. Agent Cards (+3: ActiveAgents, AgentsByTrustLevel, VerifiedAgents)
	buyer, err := x402.RegisterAgent(CreateAgentCardInput{
		Name:              "Go Buyer Agent",
		WalletAddress:     "0x1111111111111111111111111111111111111111",
		PublicKey:         "0x" + strings.Repeat("11", 32),
		SupportedNetworks: []string{"set_chain"},
		SupportedAssets:   []string{"usdc"},
		A2ASkills:         []string{"buy"},
	})
	if err != nil {
		t.Fatalf("RegisterAgent(buyer) failed: %v", err)
	}
	seller, err := x402.RegisterAgent(CreateAgentCardInput{
		Name:              "Go Seller Agent",
		WalletAddress:     "0x2222222222222222222222222222222222222222",
		PublicKey:         "0x" + strings.Repeat("22", 32),
		SupportedNetworks: []string{"set_chain"},
		SupportedAssets:   []string{"usdc"},
		A2ASkills:         []string{"sell", "quote"},
	})
	if err != nil {
		t.Fatalf("RegisterAgent(seller) failed: %v", err)
	}
	if _, err := x402.VerifyAgent(seller.ID); err != nil {
		t.Fatalf("VerifyAgent failed: %v", err)
	}

	activeAgents, err := x402.ActiveAgents()
	if err != nil || len(activeAgents) != 2 {
		t.Fatalf("ActiveAgents failed: len=%d err=%v", len(activeAgents), err)
	}
	byTrust, err := x402.AgentsByTrustLevel("verified")
	if err != nil || len(byTrust) != 1 || byTrust[0].ID != seller.ID {
		t.Fatalf("AgentsByTrustLevel(verified) failed: %+v err=%v", byTrust, err)
	}
	verifiedAgents, err := x402.VerifiedAgents()
	if err != nil || len(verifiedAgents) != 1 || verifiedAgents[0].ID != seller.ID {
		t.Fatalf("VerifiedAgents failed: %+v err=%v", verifiedAgents, err)
	}

	// 2. Payment Intents & Convenience (+9: CreateCartPayment, ActiveIntentForCart, IntentsByStatus,
	//    PendingIntents, SignedIntents, SettledIntents, MarkBatched, IsReadyForSettlement, HasValidSignature)
	cust, err := c.Customers().Create("go-x402-buyer@example.com", "Buyer", "Agent", "")
	if err != nil {
		t.Fatalf("Customers.Create: %v", err)
	}
	prod, err := c.Products().Create("Go Widget", "WIDGET-GO-X", 5.00, "x402 widget")
	if err != nil {
		t.Fatalf("Products.Create: %v", err)
	}
	if _, err := c.Products().Publish(prod.ID); err != nil {
		t.Fatalf("Products.Publish: %v", err)
	}
	order, err := c.Orders().Create(cust.ID, []OrderItem{
		{
			ProductID: prod.ID,
			SKU:       "WIDGET-GO-X",
			Name:      "Go Widget",
			Quantity:  1,
			UnitPrice: "5.00",
		},
	}, "USD")
	if err != nil {
		t.Fatalf("Orders.Create: %v", err)
	}

	cart, err := c.Carts().Create(cust.ID, "USD")
	if err != nil {
		t.Fatalf("Carts.Create: %v", err)
	}
	if _, err := c.Carts().AddLineItem(cart.ID, AddCartItemInput{
		SKU:       "WIDGET-CART-GO",
		Name:      "Go Cart Widget",
		Quantity:  1,
		UnitPrice: "12.50",
	}); err != nil {
		t.Fatalf("Carts.AddLineItem: %v", err)
	}

	cartIntent, err := x402.CreateCartPayment(CreateCartPaymentInput{
		CartID:       cart.ID,
		PayerAddress: buyer.WalletAddress,
		PayeeAddress: seller.WalletAddress,
		Amount:       "12.50",
		Network:      "set_chain",
		Asset:        "usdc",
	})
	if err != nil || cartIntent.CartID == nil || *cartIntent.CartID != cart.ID {
		t.Fatalf("CreateCartPayment failed: %+v err=%v", cartIntent, err)
	}
	if cartIntent.Amount != 12500000 {
		t.Fatalf("expected 12500000 smallest units, got %d", cartIntent.Amount)
	}

	activeCartIntent, err := x402.ActiveIntentForCart(cart.ID)
	if err != nil || activeCartIntent == nil || activeCartIntent.ID != cartIntent.ID {
		t.Fatalf("ActiveIntentForCart failed: %+v err=%v", activeCartIntent, err)
	}

	edScheme := "ed25519"
	orderIntent, err := x402.CreateIntent(CreateX402PaymentIntentInput{
		PayerAddress:    buyer.WalletAddress,
		PayeeAddress:    seller.WalletAddress,
		Amount:          5000000,
		Asset:           "usdc",
		Network:         "set_chain",
		OrderID:         &order.ID,
		SignatureScheme: &edScheme,
	})
	if err != nil {
		t.Fatalf("CreateIntent(order) failed: %v", err)
	}

	pending, err := x402.PendingIntents()
	if err != nil || len(pending) < 2 {
		t.Fatalf("PendingIntents failed: len=%d err=%v", len(pending), err)
	}
	byCreated, err := x402.IntentsByStatus("created")
	if err != nil || len(byCreated) < 2 {
		t.Fatalf("IntentsByStatus(created) failed: len=%d err=%v", len(byCreated), err)
	}
	if valid, err := x402.HasValidSignature(orderIntent.ID); err != nil || valid {
		t.Fatalf("expected HasValidSignature=false before signing, got %v err=%v", valid, err)
	}
	if ready, err := x402.IsReadyForSettlement(orderIntent.ID); err != nil || ready {
		t.Fatalf("expected IsReadyForSettlement=false before signing, got %v err=%v", ready, err)
	}

	// Real Ed25519 signing -> verify -> sequence -> Merkle proof batch -> settle
	edPub, edPriv, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatalf("ed25519.GenerateKey: %v", err)
	}
	if orderIntent.SigningHash == nil {
		t.Fatal("expected signing_hash on created intent")
	}
	signingHashBytes, err := hex.DecodeString(strings.TrimPrefix(*orderIntent.SigningHash, "0x"))
	if err != nil || len(signingHashBytes) != 32 {
		t.Fatalf("decode signing_hash (%q): len=%d err=%v", *orderIntent.SigningHash, len(signingHashBytes), err)
	}
	rawSig := ed25519.Sign(edPriv, signingHashBytes)
	signed, err := x402.SignIntent(orderIntent.ID, SignX402PaymentIntentInput{
		SignatureScheme: &edScheme,
		Signature:       "0x" + hex.EncodeToString(rawSig),
		PublicKey:       "0x" + hex.EncodeToString(edPub),
	})
	if err != nil || signed.Status != "signed" {
		t.Fatalf("SignIntent failed: %+v err=%v", signed, err)
	}
	if valid, err := x402.HasValidSignature(signed.ID); err != nil || !valid {
		t.Fatalf("expected HasValidSignature=true, got %v err=%v", valid, err)
	}
	if ready, err := x402.IsReadyForSettlement(signed.ID); err != nil || !ready {
		t.Fatalf("expected IsReadyForSettlement=true, got %v err=%v", ready, err)
	}
	signedList, err := x402.SignedIntents()
	if err != nil || len(signedList) != 1 || signedList[0].ID != signed.ID {
		t.Fatalf("SignedIntents failed: %+v err=%v", signedList, err)
	}

	seqIntent, err := x402.MarkSequenced(signed.ID, 42, "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee")
	if err != nil {
		t.Fatalf("MarkSequenced failed: %v", err)
	}
	merkleRoot := computeX402BatchLeafHashGo(t, seqIntent, signingHashBytes, rawSig)
	batched, err := x402.MarkBatched(signed.ID, X402BatchInclusion{
		MerkleRoot:     merkleRoot,
		InclusionProof: []string{},
		LeafIndex:      0,
		TotalLeaves:    1,
	})
	if err != nil || batched.Status != "batched" || batched.BatchMerkleRoot == nil || *batched.BatchMerkleRoot != merkleRoot {
		t.Fatalf("MarkBatched failed: %+v err=%v", batched, err)
	}

	settled, err := x402.MarkSettled(signed.ID, "0x"+strings.Repeat("ee", 32), 12345)
	if err != nil || settled.Status != "settled" {
		t.Fatalf("MarkSettled failed: %+v err=%v", settled, err)
	}
	settledList, err := x402.SettledIntents()
	if err != nil || len(settledList) != 1 || settledList[0].ID != settled.ID {
		t.Fatalf("SettledIntents failed: %+v err=%v", settledList, err)
	}

	// 3. Credit Ledger (+1: AdjustCreditBalance)
	if _, err := x402.GetOrCreateCreditAccount(buyer.WalletAddress, "usdc", "set_chain"); err != nil {
		t.Fatalf("GetOrCreateCreditAccount failed: %v", err)
	}
	creditReason := "topup"
	credTx, err := x402.AdjustCreditBalance(X402CreditAdjustmentInput{
		PayerAddress: buyer.WalletAddress,
		Asset:        "usdc",
		Network:      "set_chain",
		Direction:    "credit",
		Amount:       100000,
		Reason:       &creditReason,
	})
	if err != nil || credTx.BalanceAfter != 100000 {
		t.Fatalf("AdjustCreditBalance(credit) failed: %+v err=%v", credTx, err)
	}
	debitReason := "usage"
	debTx, err := x402.AdjustCreditBalance(X402CreditAdjustmentInput{
		PayerAddress: buyer.WalletAddress,
		Asset:        "usdc",
		Network:      "set_chain",
		Direction:    "debit",
		Amount:       25000,
		Reason:       &debitReason,
	})
	if err != nil || debTx.BalanceAfter != 75000 {
		t.Fatalf("AdjustCreditBalance(debit) failed: %+v err=%v", debTx, err)
	}

	// 4. A2A Quotes (+6: CreateQuote, GetQuote, GetQuoteByNumber, UpdateQuoteStatus, ListQuotes, CountQuotes)
	sku := "WIDGET-GO-X"
	leadDays := int32(2)
	quoteItems := []QuotedItem{
		{
			LineNumber:   1,
			SKU:          &sku,
			Name:         "Go Widget",
			Quantity:     2,
			UnitPrice:    "25.00",
			Total:        "50.00",
			Availability: "in_stock",
			LeadTimeDays: &leadDays,
		},
	}
	taxAmt := "4.00"
	shipAmt := "6.00"
	usd := "USD"
	net := "set_chain"
	asset := "usdc"
	stateCA := "CA"
	notes := "Go RFQ response"
	quote, err := x402.CreateQuote(CreateA2AQuoteInput{
		BuyerAgentID:   buyer.ID,
		SellerAgentID:  seller.ID,
		Items:          quoteItems,
		Subtotal:       "50.00",
		TaxAmount:      &taxAmt,
		ShippingAmount: &shipAmt,
		Total:          "60.00",
		Currency:       &usd,
		PaymentNetwork: &net,
		PaymentAsset:   &asset,
		ShippingAddress: &CartAddress{
			FirstName:  "Ada",
			LastName:   "Lovelace",
			Line1:      "100 Main St",
			City:       "San Francisco",
			State:      &stateCA,
			PostalCode: "94105",
			Country:    "US",
		},
		ValidUntil: time.Now().UTC().Add(24 * time.Hour).Format(time.RFC3339),
		Notes:      &notes,
	})
	if err != nil || quote.Total != "60.00" {
		t.Fatalf("CreateQuote failed: %+v err=%v", quote, err)
	}
	gotQuote, err := x402.GetQuote(quote.ID)
	if err != nil || gotQuote == nil || gotQuote.ID != quote.ID {
		t.Fatalf("GetQuote failed: %+v err=%v", gotQuote, err)
	}
	gotQuoteByNum, err := x402.GetQuoteByNumber(quote.QuoteNumber)
	if err != nil || gotQuoteByNum == nil || gotQuoteByNum.ID != quote.ID {
		t.Fatalf("GetQuoteByNumber failed: %+v err=%v", gotQuoteByNum, err)
	}
	if q, err := x402.UpdateQuoteStatus(quote.ID, "quoted"); err != nil || q.Status != "quoted" {
		t.Fatalf("UpdateQuoteStatus(quoted) failed: %+v err=%v", q, err)
	}
	if q, err := x402.UpdateQuoteStatus(quote.ID, "accepted"); err != nil || q.Status != "accepted" {
		t.Fatalf("UpdateQuoteStatus(accepted) failed: %+v err=%v", q, err)
	}
	listedQuotes, err := x402.ListQuotes(&A2AQuoteFilter{BuyerAgentID: &buyer.ID})
	if err != nil || len(listedQuotes) != 1 {
		t.Fatalf("ListQuotes failed: len=%d err=%v", len(listedQuotes), err)
	}
	quoteCount, err := x402.CountQuotes(&A2AQuoteFilter{SellerAgentID: &seller.ID})
	if err != nil || quoteCount != 1 {
		t.Fatalf("CountQuotes failed: count=%d err=%v", quoteCount, err)
	}

	// 5. A2A Purchases (+8: CreatePurchase, GetPurchase, GetPurchaseByNumber, UpdatePurchaseStatus,
	//    LinkPurchaseToOrder, ConfirmDelivery, ListPurchases, CountPurchases)
	fulfillType := "shipping"
	purchase, err := x402.CreatePurchase(CreateA2APurchaseInput{
		BuyerAgentID:    buyer.ID,
		SellerAgentID:   seller.ID,
		QuoteID:         &quote.ID,
		PaymentIntentID: &settled.ID,
		Items:           quoteItems,
		Total:           "60.00",
		Currency:        &usd,
		FulfillmentType: &fulfillType,
	})
	if err != nil || purchase.Total != "60.00" {
		t.Fatalf("CreatePurchase failed: %+v err=%v", purchase, err)
	}
	gotPurchase, err := x402.GetPurchase(purchase.ID)
	if err != nil || gotPurchase == nil || gotPurchase.ID != purchase.ID {
		t.Fatalf("GetPurchase failed: %+v err=%v", gotPurchase, err)
	}
	gotPurchaseByNum, err := x402.GetPurchaseByNumber(purchase.PurchaseNumber)
	if err != nil || gotPurchaseByNum == nil || gotPurchaseByNum.ID != purchase.ID {
		t.Fatalf("GetPurchaseByNumber failed: %+v err=%v", gotPurchaseByNum, err)
	}
	for _, st := range []string{"payment_pending", "paid", "fulfilling", "shipped"} {
		updated, err := x402.UpdatePurchaseStatus(purchase.ID, st)
		if err != nil || updated.Status != st {
			t.Fatalf("UpdatePurchaseStatus(%s) failed: %+v err=%v", st, updated, err)
		}
	}
	linked, err := x402.LinkPurchaseToOrder(purchase.ID, order.ID)
	if err != nil || linked.OrderID == nil || *linked.OrderID != order.ID {
		t.Fatalf("LinkPurchaseToOrder failed: %+v err=%v", linked, err)
	}
	rating := uint8(5)
	feedback := "fast go delivery"
	confirmed, err := x402.ConfirmDelivery(purchase.ID, ConfirmA2ADeliveryInput{
		Signature: "0x" + strings.Repeat("ff", 32),
		Rating:    &rating,
		Feedback:  &feedback,
	})
	if err != nil || confirmed.Status != "completed" || confirmed.BuyerRating == nil || *confirmed.BuyerRating != 5 {
		t.Fatalf("ConfirmDelivery failed: %+v err=%v", confirmed, err)
	}
	listedPurchases, err := x402.ListPurchases(&A2APurchaseFilter{BuyerAgentID: &buyer.ID})
	if err != nil || len(listedPurchases) != 1 {
		t.Fatalf("ListPurchases failed: len=%d err=%v", len(listedPurchases), err)
	}
	purchaseCount, err := x402.CountPurchases(&A2APurchaseFilter{SellerAgentID: &seller.ID})
	if err != nil || purchaseCount != 1 {
		t.Fatalf("CountPurchases failed: count=%d err=%v", purchaseCount, err)
	}

	// 6. A2A Credit Terms (+6: CreateCreditTerms, GetCreditTerms, ListCreditTerms,
	//    ChargeCreditTerms, RecordCreditTermsPayment, ListCreditTermsEntries)
	tenantID := "tenant-go-t5"
	usdcCur := "USDC"
	net30 := "net_30"
	minTrust := "verified"
	terms, err := x402.CreateCreditTerms(CreateA2ACreditTermsInput{
		TenantID:        tenantID,
		CreditorAgentID: seller.ID,
		DebtorAgentID:   buyer.ID,
		CreditLimit:     "5000.00",
		Currency:        &usdcCur,
		PaymentTerms:    &net30,
		MinTrustTier:    &minTrust,
	})
	if err != nil || terms.CreditLimit != "5000.00" {
		t.Fatalf("CreateCreditTerms failed: %+v err=%v", terms, err)
	}
	gotTerms, err := x402.GetCreditTerms(tenantID, terms.ID)
	if err != nil || gotTerms == nil || gotTerms.ID != terms.ID {
		t.Fatalf("GetCreditTerms failed: %+v err=%v", gotTerms, err)
	}
	listedTerms, err := x402.ListCreditTerms(A2ACreditTermsFilter{TenantID: tenantID})
	if err != nil || len(listedTerms) != 1 {
		t.Fatalf("ListCreditTerms failed: len=%d err=%v", len(listedTerms), err)
	}
	chargeNotes := "invoice charge"
	charged, err := x402.ChargeCreditTerms(A2ACreditMovementInput{
		TenantID:    tenantID,
		TermsID:     terms.ID,
		Amount:      "1250.50",
		ReferenceID: &purchase.ID,
		Notes:       &chargeNotes,
	})
	if err != nil || charged.Terms.OutstandingBalance != "1250.50" || charged.Entry.Amount != "1250.50" {
		t.Fatalf("ChargeCreditTerms failed: %+v err=%v", charged, err)
	}
	payRef := "pay-go-1"
	payNotes := "partial repayment"
	paidBack, err := x402.RecordCreditTermsPayment(A2ACreditMovementInput{
		TenantID:    tenantID,
		TermsID:     terms.ID,
		Amount:      "250.50",
		ReferenceID: &payRef,
		Notes:       &payNotes,
	})
	if err != nil || paidBack.Terms.OutstandingBalance != "1000.00" || paidBack.Entry.BalanceAfter != "1000.00" {
		t.Fatalf("RecordCreditTermsPayment failed: %+v err=%v", paidBack, err)
	}
	entries, err := x402.ListCreditTermsEntries(tenantID, terms.ID)
	if err != nil || len(entries) != 2 {
		t.Fatalf("ListCreditTermsEntries failed: len=%d err=%v", len(entries), err)
	}

	// 7. A2A Agent Messaging (+5: SendAgentMessage, GetAgentMessage, ListAgentMessages,
	//    AcknowledgeAgentMessage, FailAgentMessage)
	maxAttempts := uint32(3)
	msg1, err := x402.SendAgentMessage(SendA2AAgentMessageInput{
		TenantID:    tenantID,
		FromAgentID: buyer.ID,
		ToAgentID:   seller.ID,
		MessageType: "quote.request",
		Payload:     json.RawMessage(`{"sku":"WIDGET-GO-X","qty":2}`),
		MaxAttempts: &maxAttempts,
	})
	if err != nil || msg1.MessageType != "quote.request" {
		t.Fatalf("SendAgentMessage(1) failed: %+v err=%v", msg1, err)
	}
	gotMsg, err := x402.GetAgentMessage(tenantID, msg1.ID)
	if err != nil || gotMsg == nil || gotMsg.ID != msg1.ID {
		t.Fatalf("GetAgentMessage failed: %+v err=%v", gotMsg, err)
	}
	acked, err := x402.AcknowledgeAgentMessage(tenantID, msg1.ID)
	if err != nil || acked.AcknowledgedAt == nil || acked.Status != "acknowledged" {
		t.Fatalf("AcknowledgeAgentMessage failed: %+v err=%v", acked, err)
	}

	msg2, err := x402.SendAgentMessage(SendA2AAgentMessageInput{
		TenantID:       tenantID,
		ConversationID: &msg1.ConversationID,
		FromAgentID:    seller.ID,
		ToAgentID:      buyer.ID,
		MessageType:    "quote.offer",
		Payload:        json.RawMessage(`{"price":"60.00"}`),
	})
	if err != nil {
		t.Fatalf("SendAgentMessage(2) failed: %v", err)
	}
	failedMsg, err := x402.FailAgentMessage(tenantID, msg2.ID, "endpoint timeout")
	if err != nil || failedMsg.Error == nil || *failedMsg.Error != "endpoint timeout" {
		t.Fatalf("FailAgentMessage failed: %+v err=%v", failedMsg, err)
	}
	listedMsgs, err := x402.ListAgentMessages(A2AAgentMessageFilter{
		TenantID:       tenantID,
		ConversationID: &msg1.ConversationID,
	})
	if err != nil || len(listedMsgs) != 2 {
		t.Fatalf("ListAgentMessages failed: len=%d err=%v", len(listedMsgs), err)
	}
}
