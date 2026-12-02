package stateset

import (
	"testing"
)

func strPtr(s string) *string { return &s }
func int32Ptr(v int32) *int32 { return &v }
func boolPtr(v bool) *bool    { return &v }

func TestStorefrontCartCheckoutWithCouponAndExactTax(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("open commerce: %v", err)
	}
	defer c.Close()

	customer, err := c.Customers().Create("buyer@example.com", "Ada", "Lovelace", "")
	if err != nil {
		t.Fatalf("create customer: %v", err)
	}

	product, err := c.Products().Create("Telemetry Sensor", "GO-SENS-001", 40.00, "Exact-decimal test SKU")
	if err != nil {
		t.Fatalf("create product: %v", err)
	}
	if _, err := c.Products().Publish(product.ID); err != nil {
		t.Fatalf("publish product: %v", err)
	}
	if _, err := c.Inventory().CreateItem("GO-SENS-001", "Telemetry Sensor", 25); err != nil {
		t.Fatalf("create inventory: %v", err)
	}

	// Create and activate a 10% coupon promotion
	promo, err := c.Promotions().Create(CreatePromotionInput{
		Code:          "GO-SAVE10",
		Name:          "Go Storefront 10% Off",
		PromotionType: "percentage_off",
		Trigger:       "coupon_code",
		PercentageOff: "0.10",
		Currency:      "USD",
	})
	if err != nil {
		t.Fatalf("create promotion: %v", err)
	}
	if promo.Status != "draft" {
		t.Fatalf("expected draft promotion, got %s", promo.Status)
	}
	promo, err = c.Promotions().Activate(promo.ID)
	if err != nil {
		t.Fatalf("activate promotion: %v", err)
	}
	if promo.Status != "active" {
		t.Fatalf("expected active promotion, got %s", promo.Status)
	}
	coupon, err := c.Promotions().CreateCoupon(CreateCouponCodeInput{
		PromotionID:      promo.ID,
		Code:             "SAVE10GO",
		UsageLimit:       int32Ptr(50),
		PerCustomerLimit: int32Ptr(2),
	})
	if err != nil {
		t.Fatalf("create coupon: %v", err)
	}
	fetchedCoupon, err := c.Promotions().GetCouponByCode("SAVE10GO")
	if err != nil || fetchedCoupon == nil || fetchedCoupon.ID != coupon.ID {
		t.Fatalf("get coupon by code: got %+v err=%v", fetchedCoupon, err)
	}

	// Cart lifecycle: create -> add line item -> shipping address -> coupon -> remove/reapply -> exact tax -> complete
	cart, err := c.Carts().Create(customer.ID, "USD")
	if err != nil {
		t.Fatalf("create cart: %v", err)
	}
	item, err := c.Carts().AddLineItem(cart.ID, AddCartItemInput{
		ProductID: product.ID,
		SKU:       "GO-SENS-001",
		Name:      "Telemetry Sensor",
		Quantity:  2,
		UnitPrice: "40.00",
	})
	if err != nil {
		t.Fatalf("add cart line item: %v", err)
	}
	if item.Quantity != 2 {
		t.Fatalf("expected quantity 2, got %d", item.Quantity)
	}

	items, err := c.Carts().GetItems(cart.ID)
	if err != nil || len(items) != 1 {
		t.Fatalf("get cart items: len=%d err=%v", len(items), err)
	}

	carts, err := c.Carts().List(nil)
	if err != nil || len(carts) != 1 {
		t.Fatalf("list carts: len=%d err=%v", len(carts), err)
	}

	cart, err = c.Carts().SetShippingAddress(cart.ID, CartAddress{
		FirstName:  "Ada",
		LastName:   "Lovelace",
		Line1:      "10 Analytical Way",
		City:       "San Francisco",
		State:      strPtr("CA"),
		PostalCode: "94107",
		Country:    "US",
		Email:      strPtr("buyer@example.com"),
	})
	if err != nil {
		t.Fatalf("set shipping address: %v", err)
	}
	if cart.ShippingAddress == nil || cart.ShippingAddress.City != "San Francisco" {
		t.Fatalf("expected persisted shipping address, got %+v", cart.ShippingAddress)
	}

	cart, err = c.Carts().ApplyDiscount(cart.ID, "SAVE10GO")
	if err != nil {
		t.Fatalf("apply discount: %v", err)
	}
	if cart.DiscountAmount != "8.00" {
		t.Fatalf("expected 10%% discount 8.00 on 80.00 subtotal, got %s", cart.DiscountAmount)
	}

	cart, err = c.Carts().RemoveDiscount(cart.ID)
	if err != nil {
		t.Fatalf("remove discount: %v", err)
	}
	if cart.DiscountAmount != "0" && cart.DiscountAmount != "0.00" {
		t.Fatalf("expected zero discount after removal, got %s", cart.DiscountAmount)
	}

	cart, err = c.Carts().ApplyDiscount(cart.ID, "SAVE10GO")
	if err != nil {
		t.Fatalf("reapply discount: %v", err)
	}

	cart, err = c.Carts().SetTax(cart.ID, "6.48")
	if err != nil {
		t.Fatalf("set tax: %v", err)
	}
	if cart.TaxAmount != "6.48" {
		t.Fatalf("expected exact tax 6.48, got %s", cart.TaxAmount)
	}

	if _, err := c.Carts().Recalculate(cart.ID); err != nil {
		t.Fatalf("recalculate cart: %v", err)
	}
	if _, err := c.Carts().ReserveInventory(cart.ID); err != nil {
		t.Fatalf("reserve inventory: %v", err)
	}
	if _, err := c.Carts().ReleaseInventory(cart.ID); err != nil {
		t.Fatalf("release inventory: %v", err)
	}

	checkout, err := c.Carts().Complete(cart.ID)
	if err != nil {
		t.Fatalf("complete cart checkout: %v", err)
	}
	if checkout.OrderNumber == "" || checkout.TotalCharged != "78.48" {
		t.Fatalf("expected order total 78.48 (80.00 - 8.00 + 6.48), got %+v", checkout)
	}

	// Verify secondary cart lifecycle transitions: ClearItems, Cancel, Abandon, Expire
	c2, err := c.Carts().Create(customer.ID, "USD")
	if err != nil {
		t.Fatalf("create cart 2: %v", err)
	}
	if _, err := c.Carts().AddLineItem(c2.ID, AddCartItemInput{
		ProductID: product.ID,
		SKU:       "GO-SENS-001",
		Name:      "Telemetry Sensor",
		Quantity:  1,
		UnitPrice: "40.00",
	}); err != nil {
		t.Fatalf("add item to cart 2: %v", err)
	}
	if err := c.Carts().ClearItems(c2.ID); err != nil {
		t.Fatalf("clear items: %v", err)
	}
	if cancelled, err := c.Carts().Cancel(c2.ID); err != nil || cancelled.Status != "cancelled" {
		t.Fatalf("cancel cart 2: %+v err=%v", cancelled, err)
	}

	c3, err := c.Carts().Create(customer.ID, "USD")
	if err != nil {
		t.Fatalf("create cart 3: %v", err)
	}
	if abandoned, err := c.Carts().Abandon(c3.ID); err != nil || abandoned.Status != "abandoned" {
		t.Fatalf("abandon cart 3: %+v err=%v", abandoned, err)
	}

	c4, err := c.Carts().Create(customer.ID, "USD")
	if err != nil {
		t.Fatalf("create cart 4: %v", err)
	}
	if expired, err := c.Carts().Expire(c4.ID); err != nil || expired.Status != "expired" {
		t.Fatalf("expire cart 4: %+v err=%v", expired, err)
	}
}

func TestGiftCardsStoreCreditsPromotionsAndSubscriptions(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("open commerce: %v", err)
	}
	defer c.Close()

	customer, err := c.Customers().Create("member@example.com", "Alan", "Turing", "")
	if err != nil {
		t.Fatalf("create customer: %v", err)
	}

	// 1. Gift Cards (exact-decimal balance tracking)
	gc, err := c.GiftCards().Create(CreateGiftCardInput{
		Code:           "GIFT-GO-100",
		InitialBalance: "100.00",
		Currency:       "USD",
		RecipientEmail: "member@example.com",
		SenderName:     "Storefront",
	})
	if err != nil {
		t.Fatalf("create gift card: %v", err)
	}
	if gc.CurrentBalance != "100.00" || gc.Status != "active" {
		t.Fatalf("unexpected gift card: %+v", gc)
	}
	byCode, err := c.GiftCards().GetByCode("GIFT-GO-100")
	if err != nil || byCode == nil || byCode.ID != gc.ID {
		t.Fatalf("get gift card by code: %+v err=%v", byCode, err)
	}
	if list, err := c.GiftCards().List(nil); err != nil || len(list) != 1 {
		t.Fatalf("list gift cards: len=%d err=%v", len(list), err)
	}
	chargeTx, err := c.GiftCards().Charge(gc.ID, "27.50", "order:go-1")
	if err != nil || chargeTx.BalanceAfter != "72.50" {
		t.Fatalf("charge gift card: %+v err=%v", chargeTx, err)
	}
	refundTx, err := c.GiftCards().Refund(gc.ID, "7.50", "refund:go-1")
	if err != nil || refundTx.BalanceAfter != "80.00" {
		t.Fatalf("refund gift card: %+v err=%v", refundTx, err)
	}
	gcTxns, err := c.GiftCards().GetTransactions(gc.ID)
	if err != nil || len(gcTxns) != 2 {
		t.Fatalf("gift card txns: len=%d err=%v", len(gcTxns), err)
	}
	disabledGC, err := c.GiftCards().Disable(gc.ID)
	if err != nil || disabledGC.Status != "disabled" {
		t.Fatalf("disable gift card: %+v err=%v", disabledGC, err)
	}
	if _, err := c.GiftCards().Charge(gc.ID, "1.00", "should-fail"); err == nil {
		t.Fatal("expected error charging disabled gift card")
	}

	// 2. Store Credits (exact-decimal adjust + apply + transactions)
	sc, err := c.StoreCredits().Create(CreateStoreCreditInput{
		CustomerID: customer.ID,
		Amount:     "50.00",
		Currency:   "USD",
		Reason:     "return",
		Note:       "Returned order credit",
	})
	if err != nil {
		t.Fatalf("create store credit: %v", err)
	}
	if fetched, err := c.StoreCredits().Get(sc.ID); err != nil || fetched == nil || fetched.CurrentBalance != "50.00" {
		t.Fatalf("get store credit: %+v err=%v", fetched, err)
	}
	if list, err := c.StoreCredits().List(map[string]any{"customer_id": customer.ID}); err != nil || len(list) != 1 {
		t.Fatalf("list store credits: len=%d err=%v", len(list), err)
	}
	adjustedSC, err := c.StoreCredits().Adjust(sc.ID, "15.25", "Goodwill bonus", "adj:1")
	if err != nil || adjustedSC.CurrentBalance != "65.25" {
		t.Fatalf("adjust store credit: %+v err=%v", adjustedSC, err)
	}
	appliedTx, err := c.StoreCredits().Apply(sc.ID, "20.00", "order:go-2")
	if err != nil || appliedTx.BalanceAfter != "45.25" {
		t.Fatalf("apply store credit: %+v err=%v", appliedTx, err)
	}
	scTxns, err := c.StoreCredits().GetTransactions(sc.ID)
	if err != nil || len(scTxns) < 2 {
		t.Fatalf("store credit txns: len=%d err=%v", len(scTxns), err)
	}

	// 3. Promotions full lifecycle (create, get, list, deactivate, delete)
	promo, err := c.Promotions().Create(CreatePromotionInput{
		Code:           "GO-FIXED-5",
		Name:           "$5 Off",
		PromotionType:  "fixed_amount_off",
		FixedAmountOff: "5.00",
		Currency:       "USD",
	})
	if err != nil {
		t.Fatalf("create promo: %v", err)
	}
	if byPromoCode, err := c.Promotions().GetByCode("GO-FIXED-5"); err != nil || byPromoCode == nil || byPromoCode.ID != promo.ID {
		t.Fatalf("get promo by code: %+v err=%v", byPromoCode, err)
	}
	if _, err := c.Promotions().Activate(promo.ID); err != nil {
		t.Fatalf("activate promo: %v", err)
	}
	if paused, err := c.Promotions().Deactivate(promo.ID); err != nil || paused.Status != "paused" {
		t.Fatalf("deactivate promo: %+v err=%v", paused, err)
	}
	if promos, err := c.Promotions().List(nil); err != nil || len(promos) != 1 {
		t.Fatalf("list promos: len=%d err=%v", len(promos), err)
	}
	if err := c.Promotions().Delete(promo.ID); err != nil {
		t.Fatalf("delete promo: %v", err)
	}

	// 4. Subscriptions & Plans full lifecycle
	plan, err := c.Subscriptions().CreatePlan(CreateSubscriptionPlanInput{
		Code:            "PRO-MONTHLY",
		Name:            "Pro Monthly Membership",
		BillingInterval: "monthly",
		Price:           "29.99",
		Currency:        "USD",
	})
	if err != nil {
		t.Fatalf("create plan: %v", err)
	}
	if byPlanCode, err := c.Subscriptions().GetPlanByCode("PRO-MONTHLY"); err != nil || byPlanCode == nil || byPlanCode.ID != plan.ID {
		t.Fatalf("get plan by code: %+v err=%v", byPlanCode, err)
	}
	plan, err = c.Subscriptions().ActivatePlan(plan.ID)
	if err != nil || plan.Status != "active" {
		t.Fatalf("activate plan: %+v err=%v", plan, err)
	}
	plans, err := c.Subscriptions().ListPlans(nil)
	if err != nil || len(plans) < 1 {
		t.Fatalf("list plans: len=%d err=%v", len(plans), err)
	}
	foundPlan := false
	for _, p := range plans {
		if p.ID == plan.ID {
			foundPlan = true
			break
		}
	}
	if !foundPlan {
		t.Fatalf("expected created plan %s in ListPlans(%d items)", plan.ID, len(plans))
	}

	sub, err := c.Subscriptions().Subscribe(CreateSubscriptionInput{
		CustomerID:      customer.ID,
		PlanID:          plan.ID,
		PaymentMethodID: "pm_go_test",
	})
	if err != nil {
		t.Fatalf("subscribe: %v", err)
	}
	if sub.Price != "29.99" || sub.Status != "active" {
		t.Fatalf("unexpected subscription: %+v", sub)
	}
	if byNum, err := c.Subscriptions().GetByNumber(sub.SubscriptionNumber); err != nil || byNum == nil || byNum.ID != sub.ID {
		t.Fatalf("get subscription by number: %+v err=%v", byNum, err)
	}
	if subs, err := c.Subscriptions().List(map[string]any{"customer_id": customer.ID}); err != nil || len(subs) != 1 {
		t.Fatalf("list subscriptions: len=%d err=%v", len(subs), err)
	}

	pausedSub, err := c.Subscriptions().Pause(sub.ID, PauseSubscriptionInput{Reason: "Vacation hold"})
	if err != nil || pausedSub.Status != "paused" {
		t.Fatalf("pause subscription: %+v err=%v", pausedSub, err)
	}
	resumedSub, err := c.Subscriptions().Resume(sub.ID)
	if err != nil || resumedSub.Status != "active" {
		t.Fatalf("resume subscription: %+v err=%v", resumedSub, err)
	}
	if _, err := c.Subscriptions().SkipNextCycle(sub.ID, "Travel"); err != nil {
		t.Fatalf("skip next cycle: %v", err)
	}
	cancelledSub, err := c.Subscriptions().Cancel(sub.ID, CancelSubscriptionInput{
		Immediate: boolPtr(true),
		Reason:    "Test complete",
	})
	if err != nil || cancelledSub.Status != "expired" || cancelledSub.CancelledAt == nil {
		t.Fatalf("cancel subscription: %+v err=%v", cancelledSub, err)
	}
	archivedPlan, err := c.Subscriptions().ArchivePlan(plan.ID)
	if err != nil || archivedPlan.Status != "archived" {
		t.Fatalf("archive plan: %+v err=%v", archivedPlan, err)
	}
}
