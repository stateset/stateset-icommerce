package stateset

import (
	"encoding/json"
	"path/filepath"
	"testing"
)

func uint64PtrWL(v uint64) *uint64 { return &v }

func TestStorefrontFinanceAndB2BFinishOffParity(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer c.Close()

	// 1. General Ledger v2 Extensions (isolated store so active GL auto-posting & closed periods don't affect non-GL fixtures)
	glStore, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) for GL failed: %v", err)
	}
	defer glStore.Close()
	gl := glStore.GeneralLedger()
	isPosting := true
	batchRes, err := gl.CreateAccountsBatch([]CreateGlAccountInput{
		{AccountNumber: "1010", Name: "Operating Cash", AccountType: "asset", AccountSubType: "cash", IsPosting: &isPosting, Currency: "USD"},
		{AccountNumber: "1200", Name: "Accounts Receivable", AccountType: "asset", AccountSubType: "accounts_receivable", IsPosting: &isPosting, Currency: "USD"},
		{AccountNumber: "1300", Name: "Inventory Asset", AccountType: "asset", AccountSubType: "inventory", IsPosting: &isPosting, Currency: "USD"},
		{AccountNumber: "2000", Name: "Accounts Payable", AccountType: "liability", AccountSubType: "accounts_payable", IsPosting: &isPosting, Currency: "USD"},
		{AccountNumber: "4010", Name: "Sales Revenue", AccountType: "revenue", AccountSubType: "sales_revenue", IsPosting: &isPosting, Currency: "USD"},
		{AccountNumber: "5010", Name: "Cost of Goods Sold", AccountType: "expense", AccountSubType: "cost_of_goods_sold", IsPosting: &isPosting, Currency: "USD"},
		{AccountNumber: "3100", Name: "Retained Earnings", AccountType: "equity", AccountSubType: "retained_earnings", IsPosting: &isPosting, Currency: "USD"},
	})
	if err != nil || batchRes.SuccessCount != 7 {
		t.Fatalf("CreateAccountsBatch failed: %+v err=%v", batchRes, err)
	}
	cashID := batchRes.Succeeded[0].ID
	arID := batchRes.Succeeded[1].ID
	invID := batchRes.Succeeded[2].ID
	apID := batchRes.Succeeded[3].ID
	revID := batchRes.Succeeded[4].ID
	cogsID := batchRes.Succeeded[5].ID

	fetchedAccounts, err := gl.GetAccountsBatch([]string{cashID, revID})
	if err != nil || len(fetchedAccounts) != 2 {
		t.Fatalf("GetAccountsBatch failed: len=%d err=%v", len(fetchedAccounts), err)
	}

	autoCfg, err := gl.SetAutoPostingConfig(CreateAutoPostingConfigInput{
		ConfigName:                  "default",
		CashAccountID:               cashID,
		AccountsReceivableAccountID: arID,
		InventoryAccountID:          invID,
		AccountsPayableAccountID:    apID,
		SalesRevenueAccountID:       revID,
		CogsAccountID:               cogsID,
	})
	if err != nil || autoCfg.CashAccountID != cashID {
		t.Fatalf("SetAutoPostingConfig failed: %+v err=%v", autoCfg, err)
	}
	gotCfg, err := gl.GetAutoPostingConfig()
	if err != nil || gotCfg == nil || gotCfg.ID != autoCfg.ID {
		t.Fatalf("GetAutoPostingConfig failed: %+v err=%v", gotCfg, err)
	}

	period, err := gl.CreatePeriod(CreateGlPeriodInput{
		PeriodName:   "2026-07",
		FiscalYear:   2026,
		PeriodNumber: 7,
		StartDate:    "2026-07-01",
		EndDate:      "2026-07-31",
	})
	if err != nil {
		t.Fatalf("CreatePeriod failed: %v", err)
	}
	if _, err := gl.OpenPeriod(period.ID); err != nil {
		t.Fatalf("OpenPeriod failed: %v", err)
	}

	entry, err := gl.CreateJournalEntryAs(CreateJournalEntryInput{
		EntryDate:   "2026-07-15",
		EntryType:   "standard",
		Description: "Actor-attributed sale",
		AutoPost:    boolPtr(true),
		Lines: []CreateJournalEntryLineInput{
			{AccountID: cashID, DebitAmount: "250.50", CreditAmount: "0"},
			{AccountID: revID, DebitAmount: "0", CreditAmount: "250.50"},
		},
	}, "finance-controller@example.com")
	if err != nil || entry.Status != "posted" {
		t.Fatalf("CreateJournalEntryAs failed: %+v err=%v", entry, err)
	}
	txns, err := gl.GetAccountTransactions(cashID, nil)
	if err != nil || len(txns) < 1 {
		t.Fatalf("GetAccountTransactions failed: len=%d err=%v", len(txns), err)
	}

	dryClose, err := gl.CloseMonth(period.ID, &CloseMonthOptions{
		DryRun:                 true,
		SkipDepreciation:       true,
		SkipRevenueRecognition: true,
		SkipFxRevaluation:      true,
		ClosedBy:               strPtr("finance-controller@example.com"),
	})
	if err != nil || !dryClose.DryRun {
		t.Fatalf("CloseMonth dry-run failed: %+v err=%v", dryClose, err)
	}
	if _, err := gl.RunPeriodClose(period.ID, "finance-controller@example.com"); err != nil {
		t.Fatalf("RunPeriodClose failed: %v", err)
	}
	if _, err := gl.ReopenPeriod(period.ID); err != nil {
		t.Fatalf("ReopenPeriod failed: %v", err)
	}
	if _, err := gl.ReclosePeriod(period.ID, "finance-controller@example.com"); err != nil {
		t.Fatalf("ReclosePeriod failed: %v", err)
	}

	// 2. Gift Cards, Store Credits & Loyalty IsSupported / Update
	if ok, err := c.GiftCards().IsSupported(); err != nil || !ok {
		t.Fatalf("GiftCards.IsSupported: ok=%v err=%v", ok, err)
	}
	if ok, err := c.StoreCredits().IsSupported(); err != nil || !ok {
		t.Fatalf("StoreCredits.IsSupported: ok=%v err=%v", ok, err)
	}
	if ok, err := c.Loyalty().IsSupported(); err != nil || !ok {
		t.Fatalf("Loyalty.IsSupported: ok=%v err=%v", ok, err)
	}
	gc, err := c.GiftCards().Create(CreateGiftCardInput{
		Code:           "GIFT-WL-50",
		InitialBalance: "50.00",
		Currency:       "USD",
		RecipientEmail: "old@example.com",
	})
	if err != nil {
		t.Fatalf("GiftCards.Create: %v", err)
	}
	gcUpdated, err := c.GiftCards().Update(gc.ID, UpdateGiftCardInput{
		RecipientEmail: strPtr("new@example.com"),
	})
	if err != nil || gcUpdated.RecipientEmail == nil || *gcUpdated.RecipientEmail != "new@example.com" {
		t.Fatalf("GiftCards.Update failed: %+v err=%v", gcUpdated, err)
	}

	// 3. Promotions v2 Extensions
	customer, err := c.Customers().Create("promo-buyer@example.com", "Grace", "Hopper", "")
	if err != nil {
		t.Fatalf("Customers.Create: %v", err)
	}
	promo, err := c.Promotions().Create(CreatePromotionInput{
		Code:          "WL-SAVE10",
		Name:          "Wave L 10% Off",
		PromotionType: "percentage_off",
		PercentageOff: "10",
		Currency:      "USD",
	})
	if err != nil {
		t.Fatalf("Promotions.Create: %v", err)
	}
	promo, err = c.Promotions().Update(promo.ID, UpdatePromotionInput{
		Description: strPtr("Updated wave L description"),
	})
	if err != nil {
		t.Fatalf("Promotions.Update: %v", err)
	}
	if _, err := c.Promotions().AddCondition(promo.ID, CreatePromotionConditionInput{
		ConditionType: "minimum_subtotal",
		Operator:      "greater_than_or_equal",
		Value:         "25.00",
	}); err != nil {
		t.Fatalf("Promotions.AddCondition: %v", err)
	}
	if _, err := c.Promotions().Activate(promo.ID); err != nil {
		t.Fatalf("Promotions.Activate: %v", err)
	}
	if valid, err := c.Promotions().IsValid(promo.ID); err != nil || !valid {
		t.Fatalf("Promotions.IsValid: valid=%v err=%v", valid, err)
	}
	if active, err := c.Promotions().GetActive(); err != nil || len(active) < 1 {
		t.Fatalf("Promotions.GetActive: len=%d err=%v", len(active), err)
	}
	coupon, err := c.Promotions().CreateCoupon(CreateCouponCodeInput{
		PromotionID: promo.ID,
		Code:        "WAVEL10",
	})
	if err != nil {
		t.Fatalf("Promotions.CreateCoupon: %v", err)
	}
	validatedCoupon, err := c.Promotions().ValidateCoupon("WAVEL10")
	if err != nil || validatedCoupon == nil || validatedCoupon.ID != coupon.ID {
		t.Fatalf("Promotions.ValidateCoupon: %+v err=%v", validatedCoupon, err)
	}
	appliedPromo, err := c.Promotions().Apply(ApplyPromotionsRequest{
		CustomerID:  strPtr(customer.ID),
		CouponCodes: []string{"WAVEL10"},
		Subtotal:    "100.00",
		Currency:    "USD",
	})
	if err != nil || len(appliedPromo) == 0 {
		t.Fatalf("Promotions.Apply: raw=%s err=%v", string(appliedPromo), err)
	}
	usage, err := c.Promotions().RecordUsage(RecordPromotionUsageInput{
		PromotionID:    promo.ID,
		CouponID:       strPtr(coupon.ID),
		CustomerID:     strPtr(customer.ID),
		DiscountAmount: "10.00",
		Currency:       "USD",
	})
	if err != nil || usage.DiscountAmount != "10.00" {
		t.Fatalf("Promotions.RecordUsage: %+v err=%v", usage, err)
	}
	if usages, err := c.Promotions().ListUsage(&PromotionUsageFilter{PromotionID: strPtr(promo.ID)}); err != nil || len(usages) != 1 {
		t.Fatalf("Promotions.ListUsage: len=%d err=%v", len(usages), err)
	}

	// 4. Subscriptions v2 Extensions
	plan, err := c.Subscriptions().CreatePlan(CreateSubscriptionPlanInput{
		Code:            "WL-PRO",
		Name:            "Wave L Pro",
		BillingInterval: "monthly",
		Price:           "49.00",
		Currency:        "USD",
	})
	if err != nil {
		t.Fatalf("Subscriptions.CreatePlan: %v", err)
	}
	plan, err = c.Subscriptions().UpdatePlan(plan.ID, UpdateSubscriptionPlanInput{
		Description: strPtr("Updated plan"),
	})
	if err != nil {
		t.Fatalf("Subscriptions.UpdatePlan: %v", err)
	}
	if _, err := c.Subscriptions().ActivatePlan(plan.ID); err != nil {
		t.Fatalf("Subscriptions.ActivatePlan: %v", err)
	}
	if activePlans, err := c.Subscriptions().GetActivePlans(); err != nil || len(activePlans) < 1 {
		t.Fatalf("Subscriptions.GetActivePlans: len=%d err=%v", len(activePlans), err)
	}
	sub, err := c.Subscriptions().Subscribe(CreateSubscriptionInput{
		CustomerID:      customer.ID,
		PlanID:          plan.ID,
		PaymentMethodID: "pm_wave_l",
	})
	if err != nil {
		t.Fatalf("Subscriptions.Subscribe: %v", err)
	}
	if _, err := c.Subscriptions().Update(sub.ID, UpdateSubscriptionInput{
		CouponCode: strPtr("WAVEL10"),
	}); err != nil {
		t.Fatalf("Subscriptions.Update: %v", err)
	}
	if active, err := c.Subscriptions().IsActive(sub.ID); err != nil || !active {
		t.Fatalf("Subscriptions.IsActive: active=%v err=%v", active, err)
	}
	if _, err := c.Subscriptions().IsInTrial(sub.ID); err != nil {
		t.Fatalf("Subscriptions.IsInTrial: %v", err)
	}
	if custSubs, err := c.Subscriptions().GetCustomerSubscriptions(customer.ID); err != nil || len(custSubs) != 1 {
		t.Fatalf("Subscriptions.GetCustomerSubscriptions: len=%d err=%v", len(custSubs), err)
	}
	if activeSubs, err := c.Subscriptions().GetActiveCustomerSubscriptions(customer.ID); err != nil || len(activeSubs) != 1 {
		t.Fatalf("Subscriptions.GetActiveCustomerSubscriptions: len=%d err=%v", len(activeSubs), err)
	}
	cycle, err := c.Subscriptions().CreateBillingCycle(sub.ID, 2, "2026-08-01T00:00:00Z", "2026-09-01T00:00:00Z")
	if err != nil {
		t.Fatalf("Subscriptions.CreateBillingCycle: %v", err)
	}
	if gotCycle, err := c.Subscriptions().GetBillingCycle(cycle.ID); err != nil || gotCycle == nil || gotCycle.ID != cycle.ID {
		t.Fatalf("Subscriptions.GetBillingCycle: %+v err=%v", gotCycle, err)
	}
	if cycles, err := c.Subscriptions().ListBillingCycles(&BillingCycleFilter{SubscriptionID: strPtr(sub.ID)}); err != nil || len(cycles) < 1 {
		t.Fatalf("Subscriptions.ListBillingCycles: len=%d err=%v", len(cycles), err)
	}
	if paidCycle, err := c.Subscriptions().MarkCyclePaid(cycle.ID); err != nil || paidCycle.Status != "paid" {
		t.Fatalf("Subscriptions.MarkCyclePaid: %+v err=%v", paidCycle, err)
	}
	if events, err := c.Subscriptions().GetEvents(sub.ID); err != nil || len(events) < 1 {
		t.Fatalf("Subscriptions.GetEvents: len=%d err=%v", len(events), err)
	}
	if _, err := c.Subscriptions().GetDueForBilling("2099-01-01T00:00:00Z"); err != nil {
		t.Fatalf("Subscriptions.GetDueForBilling: %v", err)
	}
	if _, err := c.Subscriptions().ClaimDueForBilling(5, "worker-wl-1", 60, "2099-01-01T00:00:00Z"); err != nil {
		t.Fatalf("Subscriptions.ClaimDueForBilling: %v", err)
	}
	if _, err := c.Subscriptions().ReleaseBillingClaim(sub.ID, "worker-wl-1"); err != nil {
		t.Fatalf("Subscriptions.ReleaseBillingClaim: %v", err)
	}
	if _, err := c.Subscriptions().GetTrialsEnding(14); err != nil {
		t.Fatalf("Subscriptions.GetTrialsEnding: %v", err)
	}

	// 5. Payments.RouteCard offline introspection ("selected" & "expire")
	cardProd, err := c.Products().Create("Card Widget", "WL-CARD-1", 19.95, "Routed card test item")
	if err != nil {
		t.Fatalf("Products.Create(card): %v", err)
	}
	if _, err := c.Products().Activate(cardProd.ID); err != nil {
		t.Fatalf("Products.Activate(card): %v", err)
	}
	if _, err := c.Inventory().CreateItem("WL-CARD-1", "Card Widget", 10); err != nil {
		t.Fatalf("Inventory.CreateItem(card): %v", err)
	}
	order, err := c.Orders().Create(customer.ID, []OrderItem{
		{ProductID: cardProd.ID, SKU: "WL-CARD-1", Name: "Card Widget", Quantity: 1, UnitPrice: "19.95"},
	}, "USD")
	if err != nil {
		t.Fatalf("Orders.Create: %v", err)
	}
	pay, err := c.Payments().Create(order.ID, 19.95, "USD", "credit_card")
	if err != nil {
		t.Fatalf("Payments.Create: %v", err)
	}
	sel, err := c.Payments().RouteCard(RouteCardInput{PaymentID: pay.ID, Action: "selected"})
	if err != nil || sel.State != "unselected" {
		t.Fatalf("Payments.RouteCard(selected): %+v err=%v", sel, err)
	}
	exp, err := c.Payments().RouteCard(RouteCardInput{PaymentID: pay.ID, Action: "expire"})
	if err != nil || (exp.State != "expired" && exp.State != "retained") {
		t.Fatalf("Payments.RouteCard(expire): %+v err=%v", exp, err)
	}

	// 6. Payment Obligations, Prepayments, Vendor Credits & Vendor Returns
	supplier, err := c.Suppliers().Create("Wave L Components", "ap@wavel.example", "+1-555-0199")
	if err != nil {
		t.Fatalf("Suppliers.Create: %v", err)
	}
	bill, err := c.AccountsPayable().CreateBill(CreateApBillInput{
		SupplierID:   supplier.ID,
		DueDate:      "2026-12-31T00:00:00Z",
		PaymentTerms: "Net 30",
		Currency:     "USD",
		CreatedBy:    "ap-clerk",
		Items:        []CreateApBillItemInput{{Description: "Bulk parts", Quantity: "1", UnitPrice: "300.00"}},
	})
	if err != nil {
		t.Fatalf("AccountsPayable.CreateBill: %v", err)
	}
	if _, err := c.AccountsPayable().ApproveBillAs(bill.ID, "ap-approver", ""); err != nil {
		t.Fatalf("AccountsPayable.ApproveBillAs: %v", err)
	}

	if ok, err := c.PaymentObligations().IsSupported(); err != nil || !ok {
		t.Fatalf("PaymentObligations.IsSupported: ok=%v err=%v", ok, err)
	}
	obl, err := c.PaymentObligations().Create(CreatePaymentObligationInput{
		SupplierID: supplier.ID,
		Amount:     "300.00",
		Currency:   strPtr("USD"),
		DueDate:    "2026-08-31",
		Notes:      strPtr("Q3 supply commitment"),
	})
	if err != nil || obl.Amount != "300.00" {
		t.Fatalf("PaymentObligations.Create: %+v err=%v", obl, err)
	}
	if got, err := c.PaymentObligations().Get(obl.ID); err != nil || got == nil || got.ID != obl.ID {
		t.Fatalf("PaymentObligations.Get: %+v err=%v", got, err)
	}
	if list, err := c.PaymentObligations().List(&PaymentObligationFilter{SupplierID: strPtr(supplier.ID)}); err != nil || len(list) != 1 {
		t.Fatalf("PaymentObligations.List: len=%d err=%v", len(list), err)
	}
	if linked, err := c.PaymentObligations().LinkBill(obl.ID, bill.ID); err != nil || len(linked.LinkedBillIDs) != 1 {
		t.Fatalf("PaymentObligations.LinkBill: %+v err=%v", linked, err)
	}
	if paidObl, err := c.PaymentObligations().RecordPayment(obl.ID, "100.00"); err != nil || paidObl.AmountPaid != "100.00" {
		t.Fatalf("PaymentObligations.RecordPayment: %+v err=%v", paidObl, err)
	}
	if dash, err := c.PaymentObligations().Dashboard("2026-08-01"); err != nil || dash.OpenCount < 1 {
		t.Fatalf("PaymentObligations.Dashboard: %+v err=%v", dash, err)
	}

	if ok, err := c.Prepayments().IsSupported(); err != nil || !ok {
		t.Fatalf("Prepayments.IsSupported: ok=%v err=%v", ok, err)
	}
	prepay, err := c.Prepayments().Create(CreatePrepaymentInput{
		SupplierID: supplier.ID,
		Amount:     "120.00",
		Currency:   strPtr("USD"),
		Method:     strPtr("ach"),
		Memo:       strPtr("Deposit"),
	})
	if err != nil || prepay.Remaining != "120.00" {
		t.Fatalf("Prepayments.Create: %+v err=%v", prepay, err)
	}
	if got, err := c.Prepayments().Get(prepay.ID); err != nil || got == nil {
		t.Fatalf("Prepayments.Get: %v", err)
	}
	if list, err := c.Prepayments().List(&PrepaymentFilter{SupplierID: strPtr(supplier.ID)}); err != nil || len(list) != 1 {
		t.Fatalf("Prepayments.List: len=%d err=%v", len(list), err)
	}
	if _, err := c.Prepayments().Apply(prepay.ID, ApplyPrepaymentInput{
		TargetType: "bill",
		TargetID:   bill.ID,
		Amount:     "45.00",
	}); err != nil {
		t.Fatalf("Prepayments.Apply: %v", err)
	}
	ppApps, err := c.Prepayments().ListApplications(prepay.ID)
	if err != nil || len(ppApps) != 1 {
		t.Fatalf("Prepayments.ListApplications: len=%d err=%v", len(ppApps), err)
	}
	if _, err := c.Prepayments().ReverseApplication(prepay.ID, ppApps[0].ID); err != nil {
		t.Fatalf("Prepayments.ReverseApplication: %v", err)
	}
	if refunded, err := c.Prepayments().Refund(prepay.ID); err != nil || refunded.Status != "refunded" {
		t.Fatalf("Prepayments.Refund: %+v err=%v", refunded, err)
	}

	if ok, err := c.VendorCredits().IsSupported(); err != nil || !ok {
		t.Fatalf("VendorCredits.IsSupported: ok=%v err=%v", ok, err)
	}
	vc, err := c.VendorCredits().Create(CreateVendorCreditInput{
		SupplierID: supplier.ID,
		Amount:     "75.00",
		Currency:   strPtr("USD"),
		Memo:       strPtr("Damaged carton credit"),
	})
	if err != nil || vc.Remaining != "75.00" {
		t.Fatalf("VendorCredits.Create: %+v err=%v", vc, err)
	}
	if got, err := c.VendorCredits().Get(vc.ID); err != nil || got == nil {
		t.Fatalf("VendorCredits.Get: %v", err)
	}
	if list, err := c.VendorCredits().List(&VendorCreditFilter{SupplierID: strPtr(supplier.ID)}); err != nil || len(list) != 1 {
		t.Fatalf("VendorCredits.List: len=%d err=%v", len(list), err)
	}
	if _, err := c.VendorCredits().Apply(vc.ID, ApplyVendorCreditInput{
		TargetType: "bill",
		TargetID:   bill.ID,
		Amount:     "25.00",
	}); err != nil {
		t.Fatalf("VendorCredits.Apply: %v", err)
	}
	vcApps, err := c.VendorCredits().ListApplications(vc.ID)
	if err != nil || len(vcApps) != 1 {
		t.Fatalf("VendorCredits.ListApplications: len=%d err=%v", len(vcApps), err)
	}
	if _, err := c.VendorCredits().ReverseApplication(vc.ID, vcApps[0].ID); err != nil {
		t.Fatalf("VendorCredits.ReverseApplication: %v", err)
	}
	if cancelledVC, err := c.VendorCredits().Cancel(vc.ID); err != nil || cancelledVC.Status != "cancelled" {
		t.Fatalf("VendorCredits.Cancel: %+v err=%v", cancelledVC, err)
	}

	if ok, err := c.VendorReturns().IsSupported(); err != nil || !ok {
		t.Fatalf("VendorReturns.IsSupported: ok=%v err=%v", ok, err)
	}
	prod, err := c.Products().Create("Wave L Sensor", "WLS-01", 25.00, "Industrial sensor")
	if err != nil {
		t.Fatalf("Products.Create: %v", err)
	}
	wh, err := c.Warehouse().CreateWarehouse(CreateWarehouseInput{
		Code:          "WH-WL-1",
		Name:          "Wave L Hub",
		WarehouseType: "distribution",
	})
	if err != nil {
		t.Fatalf("Warehouse.CreateWarehouse: %v", err)
	}
	loc, err := c.Warehouse().CreateLocation(CreateLocationInput{
		WarehouseID:  wh.ID,
		Code:         strPtr("RTV-BIN-1"),
		LocationType: "returns",
	})
	if err != nil {
		t.Fatalf("Warehouse.CreateLocation: %v", err)
	}
	vr, err := c.VendorReturns().Create(CreateVendorReturnInput{
		SupplierID:  supplier.ID,
		WarehouseID: wh.ID,
		Currency:    strPtr("USD"),
		Items: []CreateVendorReturnItemInput{{
			ProductID:        prod.ID,
			SKU:              "WLS-01",
			SourceLocationID: loc.ID,
			Quantity:         "2",
			UnitCost:         "15.00",
			Reason:           "defective",
		}},
	})
	if err != nil || vr.Status != "draft" {
		t.Fatalf("VendorReturns.Create: %+v err=%v", vr, err)
	}
	if got, err := c.VendorReturns().Get(vr.ID); err != nil || got == nil {
		t.Fatalf("VendorReturns.Get: %v", err)
	}
	if list, err := c.VendorReturns().List(&VendorReturnFilter{SupplierID: strPtr(supplier.ID)}); err != nil || len(list) != 1 {
		t.Fatalf("VendorReturns.List: len=%d err=%v", len(list), err)
	}
	if submitted, err := c.VendorReturns().Submit(vr.ID); err != nil || submitted.Status != "pending" {
		t.Fatalf("VendorReturns.Submit: %+v err=%v", submitted, err)
	}
	if cancelledVR, err := c.VendorReturns().Cancel(vr.ID); err != nil || cancelledVR.Status != "cancelled" {
		t.Fatalf("VendorReturns.Cancel: %+v err=%v", cancelledVR, err)
	}
}

func TestCatalogPricingIntegrationsMaintenanceAndOpsParity(t *testing.T) {
	tmpDir := t.TempDir()
	dbPath := filepath.Join(tmpDir, "wave-l-catalog.db")
	c, err := New(dbPath)
	if err != nil {
		t.Fatalf("New(%s) failed: %v", dbPath, err)
	}
	defer c.Close()

	prod, err := c.Products().Create("Precision Bolt", "BOLT-10", 4.50, "M10 stainless")
	if err != nil {
		t.Fatalf("Products.Create: %v", err)
	}
	supplier, err := c.Suppliers().Create("Fastener Works", "sales@fastener.example", "+1-555-0144")
	if err != nil {
		t.Fatalf("Suppliers.Create: %v", err)
	}

	// 1. Activity Logs (5/5)
	if ok, err := c.ActivityLogs().IsSupported(); err != nil || !ok {
		t.Fatalf("ActivityLogs.IsSupported: ok=%v err=%v", ok, err)
	}
	entry, err := c.ActivityLogs().Record(RecordActivityInput{
		SubjectType: "product",
		SubjectID:   prod.ID,
		Action:      "price_updated",
		Summary:     "Updated wholesale tier pricing",
		ActorKind:   "user",
		Actor:       strPtr("ops@example.com"),
	})
	if err != nil || entry.SubjectID != prod.ID {
		t.Fatalf("ActivityLogs.Record: %+v err=%v", entry, err)
	}
	if got, err := c.ActivityLogs().Get(entry.ID); err != nil || got == nil || got.ID != entry.ID {
		t.Fatalf("ActivityLogs.Get: %+v err=%v", got, err)
	}
	if list, err := c.ActivityLogs().List(&ActivityLogFilter{SubjectType: strPtr("product")}); err != nil || len(list) != 1 {
		t.Fatalf("ActivityLogs.List: len=%d err=%v", len(list), err)
	}
	if hist, err := c.ActivityLogs().HistoryForSubject("product", prod.ID); err != nil || len(hist) != 1 {
		t.Fatalf("ActivityLogs.HistoryForSubject: len=%d err=%v", len(hist), err)
	}

	// 2. Channels (9/9)
	if ok, err := c.Channels().IsSupported(); err != nil || !ok {
		t.Fatalf("Channels.IsSupported: ok=%v err=%v", ok, err)
	}
	ch, err := c.Channels().Create(CreateChannelInput{
		Name:        "Shopify US",
		ChannelType: "sales_channel",
		Integration: strPtr("shopify"),
		Tags:        []string{"us", "dtc"},
	})
	if err != nil {
		t.Fatalf("Channels.Create: %v", err)
	}
	if got, err := c.Channels().Get(ch.ID); err != nil || got == nil {
		t.Fatalf("Channels.Get: %v", err)
	}
	if updated, err := c.Channels().Update(ch.ID, UpdateChannelInput{Name: strPtr("Shopify North America")}); err != nil || updated.Name != "Shopify North America" {
		t.Fatalf("Channels.Update: %+v err=%v", updated, err)
	}
	if list, err := c.Channels().List(nil); err != nil || len(list) != 1 {
		t.Fatalf("Channels.List: len=%d err=%v", len(list), err)
	}
	if locked, err := c.Channels().SetLock(ch.ID, true); err != nil || !locked.APILocked {
		t.Fatalf("Channels.SetLock(true): %+v err=%v", locked, err)
	}
	if _, err := c.Channels().SyncProducts(ch.ID, []ChannelProductSyncItem{
		{ChannelSKU: "SHOP-BOLT-10", ProductID: strPtr(prod.ID), InternalSKU: strPtr("BOLT-10")},
	}); err == nil {
		t.Fatal("expected Channels.SyncProducts to reject writes while API-locked")
	}
	if unlocked, err := c.Channels().SetLock(ch.ID, false); err != nil || unlocked.APILocked {
		t.Fatalf("Channels.SetLock(false): %+v err=%v", unlocked, err)
	}
	if synced, err := c.Channels().SyncProducts(ch.ID, []ChannelProductSyncItem{
		{ChannelSKU: "SHOP-BOLT-10", ProductID: strPtr(prod.ID), InternalSKU: strPtr("BOLT-10")},
	}); err != nil || synced != 1 {
		t.Fatalf("Channels.SyncProducts: synced=%d err=%v", synced, err)
	}
	if mappings, err := c.Channels().ListProductMappings(ch.ID); err != nil || len(mappings) != 1 {
		t.Fatalf("Channels.ListProductMappings: len=%d err=%v", len(mappings), err)
	}

	// 3. Custom Objects (12/12)
	coType, err := c.CustomObjects().CreateType(CreateCustomObjectTypeInput{
		Handle:      "warranty_policy",
		DisplayName: "Warranty Policy",
		Fields: []CustomFieldDefinition{
			{Key: "months", FieldType: "integer", Required: true},
		},
	})
	if err != nil {
		t.Fatalf("CustomObjects.CreateType: %v", err)
	}
	if got, err := c.CustomObjects().GetType(coType.ID); err != nil || got == nil {
		t.Fatalf("CustomObjects.GetType: %v", err)
	}
	if got, err := c.CustomObjects().GetTypeByHandle("warranty_policy"); err != nil || got == nil {
		t.Fatalf("CustomObjects.GetTypeByHandle: %v", err)
	}
	if _, err := c.CustomObjects().UpdateType(coType.ID, UpdateCustomObjectTypeInput{DisplayName: strPtr("Extended Warranty Policy")}); err != nil {
		t.Fatalf("CustomObjects.UpdateType: %v", err)
	}
	if types, err := c.CustomObjects().ListTypes(nil); err != nil || len(types) != 1 {
		t.Fatalf("CustomObjects.ListTypes: len=%d err=%v", len(types), err)
	}
	coObj, err := c.CustomObjects().CreateObject(CreateCustomObjectInput{
		TypeHandle: "warranty_policy",
		Handle:     strPtr("gold-24m"),
		Values:     json.RawMessage(`{"months":24}`),
	})
	if err != nil {
		t.Fatalf("CustomObjects.CreateObject: %v", err)
	}
	if got, err := c.CustomObjects().GetObject(coObj.ID); err != nil || got == nil {
		t.Fatalf("CustomObjects.GetObject: %v", err)
	}
	if got, err := c.CustomObjects().GetObjectByHandle("warranty_policy", "gold-24m"); err != nil || got == nil {
		t.Fatalf("CustomObjects.GetObjectByHandle: %v", err)
	}
	if _, err := c.CustomObjects().UpdateObject(coObj.ID, UpdateCustomObjectInput{Values: json.RawMessage(`{"months":36}`)}); err != nil {
		t.Fatalf("CustomObjects.UpdateObject: %v", err)
	}
	if objs, err := c.CustomObjects().ListObjects(&CustomObjectFilter{TypeHandle: strPtr("warranty_policy")}); err != nil || len(objs) != 1 {
		t.Fatalf("CustomObjects.ListObjects: len=%d err=%v", len(objs), err)
	}
	if err := c.CustomObjects().DeleteObject(coObj.ID); err != nil {
		t.Fatalf("CustomObjects.DeleteObject: %v", err)
	}
	if err := c.CustomObjects().DeleteType(coType.ID); err != nil {
		t.Fatalf("CustomObjects.DeleteType: %v", err)
	}

	// 4. EDI Documents (6/6)
	if ok, err := c.EdiDocuments().IsSupported(); err != nil || !ok {
		t.Fatalf("EdiDocuments.IsSupported: ok=%v err=%v", ok, err)
	}
	ediDoc, err := c.EdiDocuments().Create(CreateEdiDocumentInput{
		DocumentType: "850",
		Direction:    "inbound",
		Partner:      strPtr("ACME-EDI"),
		Reference:    strPtr("PO-850-001"),
		Payload:      strPtr("ISA*00*..."),
	})
	if err != nil || ediDoc.Status != "pending" {
		t.Fatalf("EdiDocuments.Create: %+v err=%v", ediDoc, err)
	}
	if got, err := c.EdiDocuments().Get(ediDoc.ID); err != nil || got == nil {
		t.Fatalf("EdiDocuments.Get: %v", err)
	}
	if list, err := c.EdiDocuments().List(&EdiDocumentFilter{DocumentType: strPtr("850")}); err != nil || len(list) != 1 {
		t.Fatalf("EdiDocuments.List: len=%d err=%v", len(list), err)
	}
	if updated, err := c.EdiDocuments().SetStatus(ediDoc.ID, "processed", nil); err != nil || updated.Status != "processed" {
		t.Fatalf("EdiDocuments.SetStatus: %+v err=%v", updated, err)
	}
	if summary, err := c.EdiDocuments().Summary(); err != nil || summary.Total != 1 {
		t.Fatalf("EdiDocuments.Summary: %+v err=%v", summary, err)
	}

	// 5. Integration Field Mappings (9/9) & Integration Mappings (8/8)
	if ok, err := c.IntegrationFieldMappings().IsSupported(); err != nil || !ok {
		t.Fatalf("IntegrationFieldMappings.IsSupported: ok=%v err=%v", ok, err)
	}
	ifm, err := c.IntegrationFieldMappings().Create(CreateIntegrationFieldMappingInput{
		IntegrationAccount: "shopify-us",
		MappingGroup:       "orders",
		SourceField:        "order_name",
		DestinationField:   "order_number",
		Transform:          "trim",
	})
	if err != nil {
		t.Fatalf("IntegrationFieldMappings.Create: %v", err)
	}
	if got, err := c.IntegrationFieldMappings().Get(ifm.ID); err != nil || got == nil {
		t.Fatalf("IntegrationFieldMappings.Get: %v", err)
	}
	if _, err := c.IntegrationFieldMappings().Update(ifm.ID, UpdateIntegrationFieldMappingInput{Transform: strPtr("uppercase")}); err != nil {
		t.Fatalf("IntegrationFieldMappings.Update: %v", err)
	}
	if groups, err := c.IntegrationFieldMappings().DistinctGroups("shopify-us"); err != nil || len(groups) != 1 {
		t.Fatalf("IntegrationFieldMappings.DistinctGroups: %v err=%v", groups, err)
	}
	if created, err := c.IntegrationFieldMappings().BulkCreate([]CreateIntegrationFieldMappingInput{
		{IntegrationAccount: "shopify-us", MappingGroup: "customers", SourceField: "email", DestinationField: "email"},
	}); err != nil || created != 1 {
		t.Fatalf("IntegrationFieldMappings.BulkCreate: %d err=%v", created, err)
	}
	allIfms, err := c.IntegrationFieldMappings().List(nil)
	if err != nil || len(allIfms) != 2 {
		t.Fatalf("IntegrationFieldMappings.List: len=%d err=%v", len(allIfms), err)
	}
	if err := c.IntegrationFieldMappings().Delete(ifm.ID); err != nil {
		t.Fatalf("IntegrationFieldMappings.Delete: %v", err)
	}
	otherIfmID := ""
	for _, item := range allIfms {
		if item.ID != ifm.ID {
			otherIfmID = item.ID
			break
		}
	}
	if deleted, err := c.IntegrationFieldMappings().BulkDelete([]string{otherIfmID}); err != nil || deleted != 1 {
		t.Fatalf("IntegrationFieldMappings.BulkDelete: %d err=%v", deleted, err)
	}

	if ok, err := c.IntegrationMappings().IsSupported(); err != nil || !ok {
		t.Fatalf("IntegrationMappings.IsSupported: ok=%v err=%v", ok, err)
	}
	im, err := c.IntegrationMappings().Create(CreateIntegrationMappingInput{
		Integration:   "netsuite",
		MappingGroup:  "shipping",
		FieldName:     "carrier",
		ExternalValue: "UPS_GND",
		InternalValue: "ups_ground",
	})
	if err != nil {
		t.Fatalf("IntegrationMappings.Create: %v", err)
	}
	if got, err := c.IntegrationMappings().Get(im.ID); err != nil || got == nil {
		t.Fatalf("IntegrationMappings.Get: %v", err)
	}
	if _, err := c.IntegrationMappings().Update(im.ID, UpdateIntegrationMappingInput{InternalValue: strPtr("ups_ground_std")}); err != nil {
		t.Fatalf("IntegrationMappings.Update: %v", err)
	}
	if resolved, err := c.IntegrationMappings().Resolve(MappingLookup{
		Integration:   "netsuite",
		MappingGroup:  "shipping",
		FieldName:     "carrier",
		ExternalValue: "UPS_GND",
	}); err != nil || resolved == nil || *resolved != "ups_ground_std" {
		t.Fatalf("IntegrationMappings.Resolve: %v err=%v", resolved, err)
	}
	if upserted, err := c.IntegrationMappings().BulkUpsert([]CreateIntegrationMappingInput{
		{Integration: "netsuite", MappingGroup: "shipping", FieldName: "carrier", ExternalValue: "FEDEX_2D", InternalValue: "fedex_2day"},
	}); err != nil || upserted != 1 {
		t.Fatalf("IntegrationMappings.BulkUpsert: %d err=%v", upserted, err)
	}
	if list, err := c.IntegrationMappings().List(nil); err != nil || len(list) != 2 {
		t.Fatalf("IntegrationMappings.List: len=%d err=%v", len(list), err)
	}
	if err := c.IntegrationMappings().Delete(im.ID); err != nil {
		t.Fatalf("IntegrationMappings.Delete: %v", err)
	}

	// 6. Price Levels (9/9) & Price Schedules (10/10)
	if ok, err := c.PriceLevels().IsSupported(); err != nil || !ok {
		t.Fatalf("PriceLevels.IsSupported: ok=%v err=%v", ok, err)
	}
	pl, err := c.PriceLevels().Create(CreatePriceLevelInput{
		Name:            "Wholesale Tier A",
		Code:            "WS-A",
		AdjustmentType:  "percentage_discount",
		AdjustmentValue: "15",
		Currency:        strPtr("USD"),
	})
	if err != nil {
		t.Fatalf("PriceLevels.Create: %v", err)
	}
	if got, err := c.PriceLevels().Get(pl.ID); err != nil || got == nil {
		t.Fatalf("PriceLevels.Get: %v", err)
	}
	if _, err := c.PriceLevels().Update(pl.ID, UpdatePriceLevelInput{Name: strPtr("Wholesale Gold")}); err != nil {
		t.Fatalf("PriceLevels.Update: %v", err)
	}
	if list, err := c.PriceLevels().List(nil); err != nil || len(list) != 1 {
		t.Fatalf("PriceLevels.List: len=%d err=%v", len(list), err)
	}
	if entryPL, err := c.PriceLevels().SetEntry(pl.ID, prod.ID, "3.75"); err != nil || entryPL.Price != "3.75" {
		t.Fatalf("PriceLevels.SetEntry: %+v err=%v", entryPL, err)
	}
	if entriesPL, err := c.PriceLevels().ListEntries(pl.ID); err != nil || len(entriesPL) != 1 {
		t.Fatalf("PriceLevels.ListEntries: len=%d err=%v", len(entriesPL), err)
	}
	if err := c.PriceLevels().DeleteEntry(pl.ID, prod.ID); err != nil {
		t.Fatalf("PriceLevels.DeleteEntry: %v", err)
	}
	if err := c.PriceLevels().Delete(pl.ID); err != nil {
		t.Fatalf("PriceLevels.Delete: %v", err)
	}

	if ok, err := c.PriceSchedules().IsSupported(); err != nil || !ok {
		t.Fatalf("PriceSchedules.IsSupported: ok=%v err=%v", ok, err)
	}
	ps, err := c.PriceSchedules().Create(CreatePriceScheduleInput{
		Name:     "Summer Promo Schedule",
		Code:     strPtr("SUM-2026"),
		Currency: strPtr("USD"),
		StartsAt: strPtr("2026-06-01T00:00:00Z"),
		EndsAt:   strPtr("2026-09-01T00:00:00Z"),
		Priority: 10,
	})
	if err != nil {
		t.Fatalf("PriceSchedules.Create: %v", err)
	}
	if got, err := c.PriceSchedules().Get(ps.ID); err != nil || got == nil {
		t.Fatalf("PriceSchedules.Get: %v", err)
	}
	if _, err := c.PriceSchedules().Update(ps.ID, UpdatePriceScheduleInput{Priority: int32Ptr(20)}); err != nil {
		t.Fatalf("PriceSchedules.Update: %v", err)
	}
	if list, err := c.PriceSchedules().List(nil); err != nil || len(list) != 1 {
		t.Fatalf("PriceSchedules.List: len=%d err=%v", len(list), err)
	}
	if _, err := c.PriceSchedules().SetEntry(ps.ID, prod.ID, "3.25"); err != nil {
		t.Fatalf("PriceSchedules.SetEntry: %v", err)
	}
	if entriesPS, err := c.PriceSchedules().ListEntries(ps.ID); err != nil || len(entriesPS) != 1 {
		t.Fatalf("PriceSchedules.ListEntries: len=%d err=%v", len(entriesPS), err)
	}
	if resolvedPrice, err := c.PriceSchedules().ResolvePrice(prod.ID, "2026-07-15T12:00:00Z"); err != nil || resolvedPrice == nil || *resolvedPrice != "3.25" {
		t.Fatalf("PriceSchedules.ResolvePrice: %v err=%v", resolvedPrice, err)
	}
	if err := c.PriceSchedules().DeleteEntry(ps.ID, prod.ID); err != nil {
		t.Fatalf("PriceSchedules.DeleteEntry: %v", err)
	}
	if err := c.PriceSchedules().Delete(ps.ID); err != nil {
		t.Fatalf("PriceSchedules.Delete: %v", err)
	}

	// 7. Print Stations (9/9)
	if ok, err := c.PrintStations().IsSupported(); err != nil || !ok {
		t.Fatalf("PrintStations.IsSupported: ok=%v err=%v", ok, err)
	}
	paired, err := c.PrintStations().Pair(CreatePrintStationInput{
		Name:     "PackBench-1",
		Printers: []string{"Zebra-ZP450"},
	})
	if err != nil || paired.Token == "" {
		t.Fatalf("PrintStations.Pair: %+v err=%v", paired, err)
	}
	if stations, err := c.PrintStations().ListStations(); err != nil || len(stations) != 1 {
		t.Fatalf("PrintStations.ListStations: len=%d err=%v", len(stations), err)
	}
	if got, err := c.PrintStations().GetStation(paired.Station.ID); err != nil || got == nil {
		t.Fatalf("PrintStations.GetStation: %v", err)
	}
	job, err := c.PrintStations().EnqueueJob(paired.Station.ID, EnqueuePrintJobInput{
		PrinterName: strPtr("Zebra-ZP450"),
		PayloadKind: "zpl",
		Payload:     "^XA^FO50,50^FDStateSet^FS^XZ",
	})
	if err != nil {
		t.Fatalf("PrintStations.EnqueueJob: %v", err)
	}
	if next, err := c.PrintStations().NextJob(paired.Station.ID); err != nil || next == nil || next.ID != job.ID {
		t.Fatalf("PrintStations.NextJob: %+v err=%v", next, err)
	}
	if done, err := c.PrintStations().CompleteJob(job.ID, true); err != nil || done.Status != "printed" {
		t.Fatalf("PrintStations.CompleteJob: %+v err=%v", done, err)
	}
	if jobs, err := c.PrintStations().ListJobs(paired.Station.ID, nil); err != nil || len(jobs) != 1 {
		t.Fatalf("PrintStations.ListJobs: len=%d err=%v", len(jobs), err)
	}
	if revoked, err := c.PrintStations().RevokeStation(paired.Station.ID); err != nil || !revoked.Revoked {
		t.Fatalf("PrintStations.RevokeStation: %+v err=%v", revoked, err)
	}

	// 8. Purgatory (7/7)
	if ok, err := c.Purgatory().IsSupported(); err != nil || !ok {
		t.Fatalf("Purgatory.IsSupported: ok=%v err=%v", ok, err)
	}
	po, err := c.Purgatory().Ingest(IngestOrderInput{
		ChannelID:       strPtr(ch.ID),
		ExternalOrderID: "SHOP-99881",
		Items:           []IngestLineItemInput{{ExternalSKU: "UNMAPPED-SKU-1", Quantity: "2"}},
	})
	if err != nil || len(po.Items) != 1 {
		t.Fatalf("Purgatory.Ingest: %+v err=%v", po, err)
	}
	if got, err := c.Purgatory().Get(po.ID); err != nil || got == nil {
		t.Fatalf("Purgatory.Get: %v", err)
	}
	if list, err := c.Purgatory().List(nil); err != nil || len(list) != 1 {
		t.Fatalf("Purgatory.List: len=%d err=%v", len(list), err)
	}
	if mapped, err := c.Purgatory().MapLine(po.ID, po.Items[0].ID, MapPurgatoryLineInput{ProductID: strPtr(prod.ID)}); err != nil || mapped.Items[0].ProductID == nil {
		t.Fatalf("Purgatory.MapLine: %+v err=%v", mapped, err)
	}
	if posted, err := c.Purgatory().Post(po.ID); err != nil || !posted.IsPosted {
		t.Fatalf("Purgatory.Post: %+v err=%v", posted, err)
	}
	if err := c.Purgatory().Delete(po.ID); err != nil {
		t.Fatalf("Purgatory.Delete: %v", err)
	}
	if err := c.Channels().Delete(ch.ID); err != nil {
		t.Fatalf("Channels.Delete: %v", err)
	}

	// 9. Search Config (8/8)
	if ok, err := c.SearchConfig().IsSupported(); err != nil || !ok {
		t.Fatalf("SearchConfig.IsSupported: ok=%v err=%v", ok, err)
	}
	sc, err := c.SearchConfig().Create(CreateSearchConfigInput{
		Name: "Default Catalog Search",
		SearchableFields: []SearchField{
			{FieldName: "name", Weight: 2.0, Tokenizer: "standard", Enabled: true},
		},
	})
	if err != nil {
		t.Fatalf("SearchConfig.Create: %v", err)
	}
	if got, err := c.SearchConfig().Get(sc.ID); err != nil || got == nil {
		t.Fatalf("SearchConfig.Get: %v", err)
	}
	if _, err := c.SearchConfig().Update(sc.ID, UpdateSearchConfigInput{Description: strPtr("Tuned v2")}); err != nil {
		t.Fatalf("SearchConfig.Update: %v", err)
	}
	if list, err := c.SearchConfig().List(nil); err != nil || len(list) != 1 {
		t.Fatalf("SearchConfig.List: len=%d err=%v", len(list), err)
	}
	if activeSC, err := c.SearchConfig().SetActive(sc.ID); err != nil || !activeSC.IsActive {
		t.Fatalf("SearchConfig.SetActive: %+v err=%v", activeSC, err)
	}
	if gotActive, err := c.SearchConfig().GetActive(); err != nil || gotActive == nil || gotActive.ID != sc.ID {
		t.Fatalf("SearchConfig.GetActive: %+v err=%v", gotActive, err)
	}
	if err := c.SearchConfig().Delete(sc.ID); err != nil {
		t.Fatalf("SearchConfig.Delete: %v", err)
	}

	// 10. Stock Snapshots (7/7), Supplier SKUs (7/7), Topology Snapshots (6/6), Units of Measure (11/11)
	if ok, err := c.StockSnapshots().IsSupported(); err != nil || !ok {
		t.Fatalf("StockSnapshots.IsSupported: ok=%v err=%v", ok, err)
	}
	ssnap, err := c.StockSnapshots().Capture(&CaptureStockSnapshotInput{Label: strPtr("EOD-2026-07")})
	if err != nil {
		t.Fatalf("StockSnapshots.Capture: %v", err)
	}
	if got, err := c.StockSnapshots().Get(ssnap.ID); err != nil || got == nil {
		t.Fatalf("StockSnapshots.Get: %v", err)
	}
	if latest, err := c.StockSnapshots().Latest(); err != nil || latest == nil || latest.ID != ssnap.ID {
		t.Fatalf("StockSnapshots.Latest: %+v err=%v", latest, err)
	}
	if list, err := c.StockSnapshots().List(nil); err != nil || len(list) != 1 {
		t.Fatalf("StockSnapshots.List: len=%d err=%v", len(list), err)
	}
	if aging, err := c.StockSnapshots().InventoryAging("2026-07-31"); err != nil || len(aging) == 0 {
		t.Fatalf("StockSnapshots.InventoryAging: %s err=%v", string(aging), err)
	}
	if err := c.StockSnapshots().Delete(ssnap.ID); err != nil {
		t.Fatalf("StockSnapshots.Delete: %v", err)
	}

	if ok, err := c.SupplierSkus().IsSupported(); err != nil || !ok {
		t.Fatalf("SupplierSkus.IsSupported: ok=%v err=%v", ok, err)
	}
	ssku, err := c.SupplierSkus().Create(CreateSupplierSkuInput{
		ProductID:    prod.ID,
		SupplierID:   supplier.ID,
		SKU:          "SUP-BOLT-M10",
		UnitCost:     strPtr("2.10"),
		Currency:     strPtr("USD"),
		LeadTimeDays: int32Ptr(5),
	})
	if err != nil {
		t.Fatalf("SupplierSkus.Create: %v", err)
	}
	if got, err := c.SupplierSkus().Get(ssku.ID); err != nil || got == nil {
		t.Fatalf("SupplierSkus.Get: %v", err)
	}
	if _, err := c.SupplierSkus().Update(ssku.ID, UpdateSupplierSkuInput{IsPreferred: boolPtr(true)}); err != nil {
		t.Fatalf("SupplierSkus.Update: %v", err)
	}
	if count, err := c.SupplierSkus().BulkUpsert(supplier.ID, []BulkSupplierSkuItem{
		{ProductID: prod.ID, SKU: "SUP-BOLT-M10-BULK", UnitCost: strPtr("1.95")},
	}); err != nil || count != 1 {
		t.Fatalf("SupplierSkus.BulkUpsert: %d err=%v", count, err)
	}
	if list, err := c.SupplierSkus().List(&SupplierSkuFilter{SupplierID: strPtr(supplier.ID)}); err != nil || len(list) < 1 {
		t.Fatalf("SupplierSkus.List: len=%d err=%v", len(list), err)
	}
	if err := c.SupplierSkus().Delete(ssku.ID); err != nil {
		t.Fatalf("SupplierSkus.Delete: %v", err)
	}

	if ok, err := c.TopologySnapshots().IsSupported(); err != nil || !ok {
		t.Fatalf("TopologySnapshots.IsSupported: ok=%v err=%v", ok, err)
	}
	tsnap, err := c.TopologySnapshots().Capture(CaptureTopologySnapshotInput{
		ChannelsTotal:   3,
		ChannelsActive:  3,
		WarehousesTotal: 2,
		ProductsTotal:   100,
		OpenOrders:      4,
	})
	if err != nil {
		t.Fatalf("TopologySnapshots.Capture: %v", err)
	}
	if got, err := c.TopologySnapshots().Get(tsnap.ID); err != nil || got == nil {
		t.Fatalf("TopologySnapshots.Get: %v", err)
	}
	if latest, err := c.TopologySnapshots().Latest(); err != nil || latest == nil || latest.ID != tsnap.ID {
		t.Fatalf("TopologySnapshots.Latest: %+v err=%v", latest, err)
	}
	if list, err := c.TopologySnapshots().List(nil); err != nil || len(list) != 1 {
		t.Fatalf("TopologySnapshots.List: len=%d err=%v", len(list), err)
	}
	if err := c.TopologySnapshots().Delete(tsnap.ID); err != nil {
		t.Fatalf("TopologySnapshots.Delete: %v", err)
	}

	if ok, err := c.UnitsOfMeasure().IsSupported(); err != nil || !ok {
		t.Fatalf("UnitsOfMeasure.IsSupported: ok=%v err=%v", ok, err)
	}
	uClass, err := c.UnitsOfMeasure().CreateClass(CreateUnitClassInput{Name: "Count"})
	if err != nil {
		t.Fatalf("UnitsOfMeasure.CreateClass: %v", err)
	}
	if classes, err := c.UnitsOfMeasure().ListClasses(); err != nil || len(classes) != 1 {
		t.Fatalf("UnitsOfMeasure.ListClasses: len=%d err=%v", len(classes), err)
	}
	eachUom, err := c.UnitsOfMeasure().CreateUOM(CreateUnitOfMeasureInput{
		UnitClassID:  uClass.ID,
		Name:         "Each",
		Abbreviation: "EA",
		Factor:       "1",
	})
	if err != nil {
		t.Fatalf("UnitsOfMeasure.CreateUOM(EA): %v", err)
	}
	caseUom, err := c.UnitsOfMeasure().CreateUOM(CreateUnitOfMeasureInput{
		UnitClassID:  uClass.ID,
		Name:         "Case",
		Abbreviation: "CS",
		Factor:       "12",
	})
	if err != nil {
		t.Fatalf("UnitsOfMeasure.CreateUOM(CS): %v", err)
	}
	if base, err := c.UnitsOfMeasure().SetBaseUOM(eachUom.ID); err != nil || !base.IsBase {
		t.Fatalf("UnitsOfMeasure.SetBaseUOM: %+v err=%v", base, err)
	}
	if uoms, err := c.UnitsOfMeasure().ListUOMs(&UnitOfMeasureFilter{ClassID: strPtr(uClass.ID)}); err != nil || len(uoms) != 2 {
		t.Fatalf("UnitsOfMeasure.ListUOMs: len=%d err=%v", len(uoms), err)
	}
	rule, err := c.UnitsOfMeasure().CreateRule(CreateUnitConversionRuleInput{
		RuleType:  "SYSTEM",
		FromUomID: caseUom.ID,
		ToUomID:   eachUom.ID,
		Factor:    "12",
	})
	if err != nil {
		t.Fatalf("UnitsOfMeasure.CreateRule: %v", err)
	}
	if rules, err := c.UnitsOfMeasure().ListRules(); err != nil || len(rules) != 1 {
		t.Fatalf("UnitsOfMeasure.ListRules: len=%d err=%v", len(rules), err)
	}
	if err := c.UnitsOfMeasure().DeleteRule(rule.ID); err != nil {
		t.Fatalf("UnitsOfMeasure.DeleteRule: %v", err)
	}
	if err := c.UnitsOfMeasure().DeleteUOM(caseUom.ID); err != nil {
		t.Fatalf("UnitsOfMeasure.DeleteUOM: %v", err)
	}
	if err := c.UnitsOfMeasure().DeleteUOM(eachUom.ID); err != nil {
		t.Fatalf("UnitsOfMeasure.DeleteUOM(base): %v", err)
	}
	if err := c.UnitsOfMeasure().DeleteClass(uClass.ID); err != nil {
		t.Fatalf("UnitsOfMeasure.DeleteClass: %v", err)
	}

	// 11. Maintenance (10/10 — Backup, Restore, Export, Import on real SQLite file)
	if ok, err := c.Maintenance().SupportsBackup(); err != nil || !ok {
		t.Fatalf("Maintenance.SupportsBackup: ok=%v err=%v", ok, err)
	}
	if expDomains, err := c.Maintenance().ExportableDomains(); err != nil || len(expDomains) == 0 {
		t.Fatalf("Maintenance.ExportableDomains: len=%d err=%v", len(expDomains), err)
	}
	if impDomains, err := c.Maintenance().ImportableDomains(); err != nil || len(impDomains) == 0 {
		t.Fatalf("Maintenance.ImportableDomains: len=%d err=%v", len(impDomains), err)
	}
	exported, err := c.Maintenance().ExportAll(&ExportOptions{Domains: []string{"products"}})
	if err != nil || exported.Total < 1 || exported.Data == "" {
		t.Fatalf("Maintenance.ExportAll: total=%d err=%v", exported.Total, err)
	}
	if _, err := c.Maintenance().ImportAll(exported.Data, &ImportOptions{DryRun: true, OnConflict: "skip"}); err != nil {
		t.Fatalf("Maintenance.ImportAll(dry_run): %v", err)
	}
	exportPath1 := filepath.Join(tmpDir, "export1.json")
	if rep, err := c.Maintenance().ExportToFile(exportPath1); err != nil || rep.Total < 1 {
		t.Fatalf("Maintenance.ExportToFile: %+v err=%v", rep, err)
	}
	exportPath2 := filepath.Join(tmpDir, "export2.json")
	if rep, err := c.Maintenance().ExportToFileWith(exportPath2, &ExportOptions{Domains: []string{"products"}, Pretty: true}); err != nil || rep.Total < 1 {
		t.Fatalf("Maintenance.ExportToFileWith: %+v err=%v", rep, err)
	}
	if _, err := c.Maintenance().ImportFromFile(exportPath2, &ImportOptions{DryRun: true, OnConflict: "skip"}); err != nil {
		t.Fatalf("Maintenance.ImportFromFile(dry_run): %v", err)
	}
	backupPath := filepath.Join(tmpDir, "backup.db")
	bRep, err := c.Maintenance().BackupTo(backupPath)
	if err != nil || bRep.Manifest.Checksum == "" {
		t.Fatalf("Maintenance.BackupTo: %+v err=%v", bRep, err)
	}
	restorePath := filepath.Join(tmpDir, "restored.db")
	rRep, err := c.Maintenance().RestoreFrom(backupPath, restorePath, &RestoreOptions{Overwrite: true})
	if err != nil || !rRep.ChecksumVerified {
		t.Fatalf("Maintenance.RestoreFrom: %+v err=%v", rRep, err)
	}
}

func TestAgenticErc8004X402EventsAndVectorParity(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer c.Close()

	// 1. Events & Webhooks
	sub, err := c.Events().Subscribe()
	if err != nil {
		t.Fatalf("Events.Subscribe: %v", err)
	}
	defer sub.Close()
	if _, err := c.Customers().Create("events-test@example.com", "Ada", "Lovelace", ""); err != nil {
		t.Fatalf("Customers.Create for event: %v", err)
	}
	ev, err := sub.TryRecv()
	if err != nil || len(ev) == 0 {
		t.Fatalf("Events.TryRecv expected CommerceEvent JSON, got=%s err=%v", string(ev), err)
	}
	if err := sub.Close(); err != nil {
		t.Fatalf("EventSubscription.Close: %v", err)
	}

	// SSRF-strict registration must refuse localhost/loopback URL cleanly.
	if _, err := c.Events().RegisterWebhookStrict(CreateWebhookInput{
		Name: strPtr("Blocked Loopback"),
		URL:  "http://127.0.0.1:9999/hook",
	}); err == nil {
		t.Fatal("expected RegisterWebhookStrict to reject loopback SSRF URL")
	}
	whID, err := c.Events().RegisterWebhook(CreateWebhookInput{
		Name:       strPtr("Order Events"),
		URL:        "https://webhooks.example.com/stateset",
		EventTypes: []string{"order_created"},
	})
	if err != nil || whID == "" {
		t.Fatalf("Events.RegisterWebhook: id=%q err=%v", whID, err)
	}
	if hooks, err := c.Events().ListWebhooks(); err != nil || len(hooks) != 1 {
		t.Fatalf("Events.ListWebhooks: len=%d err=%v", len(hooks), err)
	}
	if _, err := c.Events().WebhookDeliveries(whID); err != nil {
		t.Fatalf("Events.WebhookDeliveries: %v", err)
	}
	if removed, err := c.Events().UnregisterWebhook(whID); err != nil || !removed {
		t.Fatalf("Events.UnregisterWebhook: removed=%v err=%v", removed, err)
	}

	// 2. ERC-8004 Trustless Agents (26/26)
	const reg = "eip155:1:0x1111111111111111111111111111111111111111"
	const agentID = "agent-42"
	const wallet = "0x2222222222222222222222222222222222222222"
	const clientAddr = "0x3333333333333333333333333333333333333333"
	const validatorAddr = "0x4444444444444444444444444444444444444444"

	idRec, err := c.Erc8004().RegisterIdentity(CreateAgentIdentityInput{
		AgentRegistry: reg,
		AgentID:       agentID,
		AgentURI:      "https://agents.example.com/agent-42.json",
		OwnerAddress:  strPtr("0x5555555555555555555555555555555555555555"),
	})
	if err != nil || idRec.AgentID != agentID {
		t.Fatalf("Erc8004.RegisterIdentity: %+v err=%v", idRec, err)
	}
	if got, err := c.Erc8004().GetIdentity(reg, agentID); err != nil || got == nil {
		t.Fatalf("Erc8004.GetIdentity: %v", err)
	}
	if _, err := c.Erc8004().UpdateIdentity(reg, agentID, UpdateAgentIdentityInput{AgentURI: strPtr("https://agents.example.com/agent-42-v2.json")}); err != nil {
		t.Fatalf("Erc8004.UpdateIdentity: %v", err)
	}
	if _, err := c.Erc8004().SetAgentWallet(SetAgentWalletInput{AgentRegistry: reg, AgentID: agentID, AgentWallet: wallet}); err != nil {
		t.Fatalf("Erc8004.SetAgentWallet: %v", err)
	}
	if byWallet, err := c.Erc8004().GetIdentityByWallet(wallet); err != nil || byWallet == nil || byWallet.AgentID != agentID {
		t.Fatalf("Erc8004.GetIdentityByWallet: %+v err=%v", byWallet, err)
	}
	if _, err := c.Erc8004().ClearAgentWallet(reg, agentID); err != nil {
		t.Fatalf("Erc8004.ClearAgentWallet: %v", err)
	}
	if list, err := c.Erc8004().ListIdentities(nil); err != nil || len(list) != 1 {
		t.Fatalf("Erc8004.ListIdentities: len=%d err=%v", len(list), err)
	}
	if cnt, err := c.Erc8004().CountIdentities(nil); err != nil || cnt != 1 {
		t.Fatalf("Erc8004.CountIdentities: %d err=%v", cnt, err)
	}
	if err := c.Erc8004().SetIdentityMetadata(reg, agentID, AgentMetadataEntry{MetadataKey: "tier", MetadataValue: []int{1, 2, 3}}); err != nil {
		t.Fatalf("Erc8004.SetIdentityMetadata: %v", err)
	}
	if meta, err := c.Erc8004().GetIdentityMetadata(reg, agentID, "tier"); err != nil || len(meta) != 3 {
		t.Fatalf("Erc8004.GetIdentityMetadata: %v err=%v", meta, err)
	}
	if err := c.Erc8004().DeleteIdentityMetadata(reg, agentID, "tier"); err != nil {
		t.Fatalf("Erc8004.DeleteIdentityMetadata: %v", err)
	}

	fb, err := c.Erc8004().GiveFeedback(CreateAgentFeedbackInput{
		AgentRegistry: reg,
		AgentID:       agentID,
		ClientAddress: clientAddr,
		Value:         9500,
		ValueDecimals: 2,
		Tag1:          strPtr("fulfillment"),
	})
	if err != nil {
		t.Fatalf("Erc8004.GiveFeedback: %v", err)
	}
	if got, err := c.Erc8004().ReadFeedback(reg, agentID, clientAddr, fb.FeedbackIndex); err != nil || got == nil {
		t.Fatalf("Erc8004.ReadFeedback: %v", err)
	}
	if allFB, err := c.Erc8004().ReadAllFeedback(&AgentFeedbackFilter{AgentID: strPtr(agentID)}); err != nil || len(allFB) != 1 {
		t.Fatalf("Erc8004.ReadAllFeedback: len=%d err=%v", len(allFB), err)
	}
	if sum, err := c.Erc8004().FeedbackSummary(FeedbackSummaryInput{
		AgentRegistry:   reg,
		AgentID:         agentID,
		ClientAddresses: []string{clientAddr},
	}); err != nil || sum.Count != 1 {
		t.Fatalf("Erc8004.FeedbackSummary: %+v err=%v", sum, err)
	}
	if _, err := c.Erc8004().AppendFeedbackResponse(CreateAgentFeedbackResponseInput{
		AgentRegistry:    reg,
		AgentID:          agentID,
		ClientAddress:    clientAddr,
		FeedbackIndex:    fb.FeedbackIndex,
		ResponderAddress: wallet,
		ResponseURI:      "https://agents.example.com/resp-1.json",
	}); err != nil {
		t.Fatalf("Erc8004.AppendFeedbackResponse: %v", err)
	}
	if rc, err := c.Erc8004().FeedbackResponseCount(FeedbackResponseCountInput{
		AgentRegistry: reg,
		AgentID:       agentID,
		ClientAddress: clientAddr,
		FeedbackIndex: fb.FeedbackIndex,
	}); err != nil || rc != 1 {
		t.Fatalf("Erc8004.FeedbackResponseCount: %d err=%v", rc, err)
	}
	if clients, err := c.Erc8004().FeedbackClients(reg, agentID); err != nil || len(clients) != 1 {
		t.Fatalf("Erc8004.FeedbackClients: %v err=%v", clients, err)
	}
	if lastIdx, err := c.Erc8004().LastFeedbackIndex(reg, agentID, clientAddr); err != nil || lastIdx != fb.FeedbackIndex {
		t.Fatalf("Erc8004.LastFeedbackIndex: %d err=%v", lastIdx, err)
	}
	if revoked, err := c.Erc8004().RevokeFeedback(reg, agentID, clientAddr, fb.FeedbackIndex); err != nil || !revoked.IsRevoked {
		t.Fatalf("Erc8004.RevokeFeedback: %+v err=%v", revoked, err)
	}

	const reqHash = "0xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
	if _, err := c.Erc8004().RequestValidation(CreateAgentValidationRequestInput{
		RequestHash:      reqHash,
		AgentRegistry:    reg,
		AgentID:          agentID,
		ValidatorAddress: validatorAddr,
		RequestURI:       "https://validators.example.com/req-1.json",
	}); err != nil {
		t.Fatalf("Erc8004.RequestValidation: %v", err)
	}
	if _, err := c.Erc8004().RespondValidation(reqHash, CreateAgentValidationResponseInput{
		Response: 100,
		Tag:      strPtr("sla"),
	}); err != nil {
		t.Fatalf("Erc8004.RespondValidation: %v", err)
	}
	if st, err := c.Erc8004().ValidationStatus(reqHash); err != nil || st == nil || st.Response != 100 {
		t.Fatalf("Erc8004.ValidationStatus: %+v err=%v", st, err)
	}
	if vs, err := c.Erc8004().ValidationSummary(ValidationSummaryInput{AgentRegistry: reg, AgentID: agentID}); err != nil || vs.Count != 1 {
		t.Fatalf("Erc8004.ValidationSummary: %+v err=%v", vs, err)
	}
	if av, err := c.Erc8004().AgentValidations(reg, agentID); err != nil || len(av) != 1 {
		t.Fatalf("Erc8004.AgentValidations: %v err=%v", av, err)
	}
	if vr, err := c.Erc8004().ValidatorRequests(validatorAddr); err != nil || len(vr) != 1 {
		t.Fatalf("Erc8004.ValidatorRequests: %v err=%v", vr, err)
	}

	// 3. x402 Payment Protocol, Credit Ledger & Agent Cards
	const payer = "0x7777777777777777777777777777777777777777"
	const payee = "0x8888888888888888888888888888888888888888"
	nonce, err := c.X402().GetNextNonce(payer)
	if err != nil {
		t.Fatalf("X402.GetNextNonce: %v", err)
	}
	intent, err := c.X402().CreateIntent(CreateX402PaymentIntentInput{
		PayerAddress: payer,
		PayeeAddress: payee,
		Amount:       1000000,
		Asset:        "usdc",
		Network:      "set_chain",
		Nonce:        uint64PtrWL(nonce),
		Description:  strPtr("Wave L API access"),
	})
	if err != nil || intent.Amount != 1000000 {
		t.Fatalf("X402.CreateIntent: %+v err=%v", intent, err)
	}
	if got, err := c.X402().GetIntent(intent.ID); err != nil || got == nil {
		t.Fatalf("X402.GetIntent: %v", err)
	}
	if list, err := c.X402().ListIntents(&X402PaymentIntentFilter{PayerAddress: strPtr(payer)}); err != nil || len(list) != 1 {
		t.Fatalf("X402.ListIntents: len=%d err=%v", len(list), err)
	}
	if cnt, err := c.X402().CountIntents(&X402PaymentIntentFilter{PayerAddress: strPtr(payer)}); err != nil || cnt != 1 {
		t.Fatalf("X402.CountIntents: %d err=%v", cnt, err)
	}
	if cancelled, err := c.X402().CancelIntent(intent.ID); err != nil || cancelled.Status != "cancelled" {
		t.Fatalf("X402.CancelIntent: %+v err=%v", cancelled, err)
	}
	if _, err := c.X402().ExpireStaleIntents(); err != nil {
		t.Fatalf("X402.ExpireStaleIntents: %v", err)
	}

	acct, err := c.X402().GetOrCreateCreditAccount(payer, "usdc", "set_chain")
	if err != nil || acct.PayerAddress != payer {
		t.Fatalf("X402.GetOrCreateCreditAccount: %+v err=%v", acct, err)
	}
	if got, err := c.X402().GetCreditAccount(payer, "usdc", "set_chain"); err != nil || got == nil {
		t.Fatalf("X402.GetCreditAccount: %v", err)
	}
	if tx, err := c.X402().CreditAccount(X402CreditAdjustInput{
		PayerAddress: payer,
		Asset:        "usdc",
		Network:      "set_chain",
		Amount:       500000,
		Reason:       strPtr("Top-up"),
	}); err != nil || tx.BalanceAfter != 500000 {
		t.Fatalf("X402.CreditAccount: %+v err=%v", tx, err)
	}
	if tx, err := c.X402().DebitAccount(X402CreditAdjustInput{
		PayerAddress: payer,
		Asset:        "usdc",
		Network:      "set_chain",
		Amount:       125000,
		Reason:       strPtr("Metered call"),
	}); err != nil || tx.BalanceAfter != 375000 {
		t.Fatalf("X402.DebitAccount: %+v err=%v", tx, err)
	}
	if bal, err := c.X402().GetCreditBalance(payer, "usdc", "set_chain"); err != nil || bal != 375000 {
		t.Fatalf("X402.GetCreditBalance: %d err=%v", bal, err)
	}
	if txns, err := c.X402().ListCreditTransactions(&X402CreditTransactionFilter{PayerAddress: strPtr(payer)}); err != nil || len(txns) != 2 {
		t.Fatalf("X402.ListCreditTransactions: len=%d err=%v", len(txns), err)
	}

	card, err := c.X402().RegisterAgent(CreateAgentCardInput{
		Name:              "Procurement Agent",
		WalletAddress:     "0x9999999999999999999999999999999999999999",
		PublicKey:         "0xabcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789",
		SupportedNetworks: []string{"set_chain"},
		SupportedAssets:   []string{"usdc"},
		A2ASkills:         []string{"quote", "buy"},
	})
	if err != nil {
		t.Fatalf("X402.RegisterAgent: %v", err)
	}
	if got, err := c.X402().GetAgent(card.ID); err != nil || got == nil {
		t.Fatalf("X402.GetAgent: %v", err)
	}
	if byW, err := c.X402().GetAgentByWallet(card.WalletAddress); err != nil || byW == nil {
		t.Fatalf("X402.GetAgentByWallet: %v", err)
	}
	if _, err := c.X402().UpdateAgent(card.ID, UpdateAgentCardInput{Description: strPtr("Autonomous B2B buyer")}); err != nil {
		t.Fatalf("X402.UpdateAgent: %v", err)
	}
	if verified, err := c.X402().VerifyAgent(card.ID); err != nil || verified.VerifiedAt == nil {
		t.Fatalf("X402.VerifyAgent: %+v err=%v", verified, err)
	}
	if discovered, err := c.X402().DiscoverAgents(&DiscoverAgentsInput{Network: strPtr("set_chain"), Skill: strPtr("buy")}); err != nil || len(discovered) != 1 {
		t.Fatalf("X402.DiscoverAgents: len=%d err=%v", len(discovered), err)
	}
	if suspended, err := c.X402().SuspendAgent(card.ID, "Routine audit"); err != nil || suspended.Active {
		t.Fatalf("X402.SuspendAgent: %+v err=%v", suspended, err)
	}
	if reactivated, err := c.X402().ReactivateAgent(card.ID); err != nil || !reactivated.Active {
		t.Fatalf("X402.ReactivateAgent: %+v err=%v", reactivated, err)
	}
	if list, err := c.X402().ListAgents(nil); err != nil || len(list) != 1 {
		t.Fatalf("X402.ListAgents: len=%d err=%v", len(list), err)
	}
	if cnt, err := c.X402().CountAgents(nil); err != nil || cnt != 1 {
		t.Fatalf("X402.CountAgents: %d err=%v", cnt, err)
	}
	if err := c.X402().DeleteAgent(card.ID); err != nil {
		t.Fatalf("X402.DeleteAgent: %v", err)
	}

	// 4. Vector Search offline surface (Stats, IsIndexed, SearchProductsByEmbedding, Clear, ClearAll)
	vec := c.Vector("sk-offline-test-key")
	stats, err := vec.Stats()
	if err != nil || stats.ProductCount != 0 {
		t.Fatalf("Vector.Stats: %+v err=%v", stats, err)
	}
	if indexed, err := vec.IsIndexed("product", "00000000-0000-0000-0000-000000000000"); err != nil || indexed {
		t.Fatalf("Vector.IsIndexed: indexed=%v err=%v", indexed, err)
	}
	if res, err := vec.SearchProductsByEmbedding([]float32{0.1, 0.2, 0.3, 0.4}, 5); err != nil || len(res) != 0 {
		t.Fatalf("Vector.SearchProductsByEmbedding: len=%d err=%v", len(res), err)
	}
	if cleared, err := vec.Clear("product"); err != nil || cleared != 0 {
		t.Fatalf("Vector.Clear: %d err=%v", cleared, err)
	}
	if clearedAll, err := vec.ClearAll(); err != nil || clearedAll != 0 {
		t.Fatalf("Vector.ClearAll: %d err=%v", clearedAll, err)
	}
}
