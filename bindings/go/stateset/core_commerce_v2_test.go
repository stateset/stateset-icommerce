package stateset

import (
	"testing"
)

func int64Ptr(v int64) *int64 {
	return &v
}

func TestCoreCommerceV2CustomersProductsAndInventory(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer c.Close()

	// Customers v2: FindOrCreate, GetByEmail, Update, Addresses, Count, Anonymize
	cust, err := c.Customers().FindOrCreate(CreateCustomerInput{
		Email:            "corev2@example.com",
		FirstName:        "Ada",
		LastName:         "Lovelace",
		AcceptsMarketing: boolPtr(true),
	})
	if err != nil {
		t.Fatalf("Customers.FindOrCreate failed: %v", err)
	}
	sameCust, err := c.Customers().FindOrCreate(CreateCustomerInput{
		Email:     "corev2@example.com",
		FirstName: "Ada",
		LastName:  "Lovelace",
	})
	if err != nil || sameCust.ID != cust.ID {
		t.Fatalf("FindOrCreate should return existing customer, got %+v, err=%v", sameCust, err)
	}
	byEmail, err := c.Customers().GetByEmail("corev2@example.com")
	if err != nil || byEmail == nil || byEmail.ID != cust.ID {
		t.Fatalf("Customers.GetByEmail failed: %+v, err=%v", byEmail, err)
	}
	updatedCust, err := c.Customers().Update(cust.ID, UpdateCustomerInput{
		FirstName: strPtr("Augusta"),
	})
	if err != nil || updatedCust.FirstName != "Augusta" {
		t.Fatalf("Customers.Update failed: %+v, err=%v", updatedCust, err)
	}
	addr, err := c.Customers().AddAddress(CreateCustomerAddressInput{
		CustomerID:  cust.ID,
		AddressType: strPtr("both"),
		FirstName:   "Augusta",
		LastName:    "Lovelace",
		Line1:       "100 Engine Way",
		City:        "London",
		PostalCode:  "SW1A 1AA",
		Country:     "GB",
		IsDefault:   boolPtr(true),
	})
	if err != nil {
		t.Fatalf("Customers.AddAddress failed: %v", err)
	}
	addrs, err := c.Customers().GetAddresses(cust.ID)
	if err != nil || len(addrs) != 1 {
		t.Fatalf("Customers.GetAddresses failed: len=%d, err=%v", len(addrs), err)
	}
	updatedAddr, err := c.Customers().UpdateAddress(addr.ID, CreateCustomerAddressInput{
		CustomerID:  cust.ID,
		AddressType: strPtr("both"),
		FirstName:   "Augusta",
		LastName:    "Lovelace",
		Line1:       "200 Engine Way",
		City:        "London",
		PostalCode:  "SW1A 2AA",
		Country:     "GB",
	})
	if err != nil || updatedAddr.Line1 != "200 Engine Way" {
		t.Fatalf("Customers.UpdateAddress failed: %+v, err=%v", updatedAddr, err)
	}
	if err := c.Customers().SetDefaultAddress(cust.ID, addr.ID, "billing"); err != nil {
		t.Fatalf("Customers.SetDefaultAddress failed: %v", err)
	}
	if err := c.Customers().DeleteAddress(addr.ID); err != nil {
		t.Fatalf("Customers.DeleteAddress failed: %v", err)
	}
	custCount, err := c.Customers().Count(nil)
	if err != nil || custCount < 1 {
		t.Fatalf("Customers.Count failed: %d, err=%v", custCount, err)
	}

	tempCust, err := c.Customers().Create("erase@example.com", "Temp", "User", "")
	if err != nil {
		t.Fatalf("Customers.Create failed: %v", err)
	}
	anon, err := c.Customers().Anonymize(tempCust.ID)
	if err != nil || anon.ID != tempCust.ID {
		t.Fatalf("Customers.Anonymize failed: %+v, err=%v", anon, err)
	}

	// Products v2: Update, Activate, GetBySlug, Variants, ListActive, Search, Count, Archive, Delete
	prod, err := c.Products().Create("Analytical Engine", "SKU-AE-1", 199.99, "Mechanical computer")
	if err != nil {
		t.Fatalf("Products.Create failed: %v", err)
	}
	updatedProd, err := c.Products().Update(prod.ID, UpdateProductInput{
		Slug:        strPtr("analytical-engine-v2"),
		Description: strPtr("Updated mechanical computer"),
	})
	if err != nil || updatedProd.Slug == nil || *updatedProd.Slug != "analytical-engine-v2" {
		t.Fatalf("Products.Update failed: %+v, err=%v", updatedProd, err)
	}
	if _, err := c.Products().Activate(prod.ID); err != nil {
		t.Fatalf("Products.Activate failed: %v", err)
	}
	bySlug, err := c.Products().GetBySlug("analytical-engine-v2")
	if err != nil || bySlug == nil || bySlug.ID != prod.ID {
		t.Fatalf("Products.GetBySlug failed: %+v, err=%v", bySlug, err)
	}
	variant, err := c.Products().AddVariant(prod.ID, CreateProductVariantInput{
		SKU:   "SKU-AE-PRO",
		Name:  strPtr("Pro Edition"),
		Price: "249.50",
	})
	if err != nil || variant.Price != "249.50" {
		t.Fatalf("Products.AddVariant failed: %+v, err=%v", variant, err)
	}
	if gotVar, err := c.Products().GetVariant(variant.ID); err != nil || gotVar == nil || gotVar.SKU != "SKU-AE-PRO" {
		t.Fatalf("Products.GetVariant failed: %+v, err=%v", gotVar, err)
	}
	if gotBySKU, err := c.Products().GetVariantBySKU("SKU-AE-PRO"); err != nil || gotBySKU == nil || gotBySKU.ID != variant.ID {
		t.Fatalf("Products.GetVariantBySKU failed: %+v, err=%v", gotBySKU, err)
	}
	if updVar, err := c.Products().UpdateVariant(variant.ID, CreateProductVariantInput{
		SKU:   "SKU-AE-PRO",
		Name:  strPtr("Pro Edition II"),
		Price: "259.75",
	}); err != nil || updVar.Price != "259.75" {
		t.Fatalf("Products.UpdateVariant failed: %+v, err=%v", updVar, err)
	}
	variants, err := c.Products().GetVariants(prod.ID)
	if err != nil || len(variants) < 2 {
		t.Fatalf("Products.GetVariants failed: len=%d, err=%v", len(variants), err)
	}
	activeProds, err := c.Products().ListActive()
	if err != nil || len(activeProds) < 1 {
		t.Fatalf("Products.ListActive failed: len=%d, err=%v", len(activeProds), err)
	}
	searched, err := c.Products().Search("Analytical")
	if err != nil || len(searched) < 1 {
		t.Fatalf("Products.Search failed: len=%d, err=%v", len(searched), err)
	}
	prodCount, err := c.Products().Count(nil)
	if err != nil || prodCount < 1 {
		t.Fatalf("Products.Count failed: %d, err=%v", prodCount, err)
	}
	if err := c.Products().DeleteVariant(variant.ID); err != nil {
		t.Fatalf("Products.DeleteVariant failed: %v", err)
	}
	tempProd, err := c.Products().Create("Temp Widget", "SKU-TMP-W", 9.99, "Temp")
	if err != nil {
		t.Fatalf("Products.Create temp failed: %v", err)
	}
	if _, err := c.Products().Archive(tempProd.ID); err != nil {
		t.Fatalf("Products.Archive failed: %v", err)
	}
	if err := c.Products().Delete(tempProd.ID); err != nil {
		t.Fatalf("Products.Delete failed: %v", err)
	}

	// Inventory v2: GetItem, GetItemBySKU, AdjustAtLocation, Reserve, GetReservation,
	// ListReservationsByReference, ConfirmReservation, ReleaseReservation, ExpireReservations,
	// List, GetReorderNeeded, GetTransactions, HasStock
	invItem, err := c.Inventory().CreateItem("SKU-AE-1", "Analytical Engine", 50)
	if err != nil {
		t.Fatalf("Inventory.CreateItem failed: %v", err)
	}
	if got, err := c.Inventory().GetItem(invItem.ID); err != nil || got == nil || got.SKU != "SKU-AE-1" {
		t.Fatalf("Inventory.GetItem failed: %+v, err=%v", got, err)
	}
	if got, err := c.Inventory().GetItemBySKU("SKU-AE-1"); err != nil || got == nil || got.ID != invItem.ID {
		t.Fatalf("Inventory.GetItemBySKU failed: %+v, err=%v", got, err)
	}
	if tx, err := c.Inventory().AdjustAtLocation("SKU-AE-1", 1, "10.50", "restock"); err != nil || tx.Quantity != "10.50" {
		t.Fatalf("Inventory.AdjustAtLocation failed: %+v, err=%v", tx, err)
	}
	has, err := c.Inventory().HasStock("SKU-AE-1", "60.50")
	if err != nil || !has {
		t.Fatalf("Inventory.HasStock expected true, got %v, err=%v", has, err)
	}
	res1, err := c.Inventory().Reserve("SKU-AE-1", "5", "order", "ref-ord-1", int64Ptr(3600))
	if err != nil {
		t.Fatalf("Inventory.Reserve failed: %v", err)
	}
	if gotRes, err := c.Inventory().GetReservation(res1.ID); err != nil || gotRes == nil {
		t.Fatalf("Inventory.GetReservation failed: %+v, err=%v", gotRes, err)
	}
	if refs, err := c.Inventory().ListReservationsByReference("order", "ref-ord-1"); err != nil || len(refs) != 1 {
		t.Fatalf("Inventory.ListReservationsByReference failed: len=%d, err=%v", len(refs), err)
	}
	if err := c.Inventory().ConfirmReservation(res1.ID); err != nil {
		t.Fatalf("Inventory.ConfirmReservation failed: %v", err)
	}
	res2, err := c.Inventory().Reserve("SKU-AE-1", "2", "cart", "ref-cart-1", int64Ptr(60))
	if err != nil {
		t.Fatalf("Inventory.Reserve #2 failed: %v", err)
	}
	if err := c.Inventory().ReleaseReservation(res2.ID); err != nil {
		t.Fatalf("Inventory.ReleaseReservation failed: %v", err)
	}
	if _, err := c.Inventory().ExpireReservations("", 50); err != nil {
		t.Fatalf("Inventory.ExpireReservations failed: %v", err)
	}
	if items, err := c.Inventory().List(nil); err != nil || len(items) < 1 {
		t.Fatalf("Inventory.List failed: len=%d, err=%v", len(items), err)
	}
	if _, err := c.Inventory().GetReorderNeeded(); err != nil {
		t.Fatalf("Inventory.GetReorderNeeded failed: %v", err)
	}
	if txs, err := c.Inventory().GetTransactions(invItem.ID, 20); err != nil || len(txs) < 1 {
		t.Fatalf("Inventory.GetTransactions failed: len=%d, err=%v", len(txs), err)
	}
}

func TestCoreCommerceV2CartsOrdersPaymentsShipmentsReturnsInvoices(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer c.Close()

	cust, err := c.Customers().Create("buyer-v2@example.com", "Grace", "Hopper", "")
	if err != nil {
		t.Fatalf("Customers.Create failed: %v", err)
	}
	prod, err := c.Products().Create("Compiler Kit", "SKU-COMP-1", 100.00, "Compiler")
	if err != nil {
		t.Fatalf("Products.Create failed: %v", err)
	}
	if _, err := c.Products().Activate(prod.ID); err != nil {
		t.Fatalf("Products.Activate failed: %v", err)
	}
	if _, err := c.Inventory().CreateItem("SKU-COMP-1", "Compiler Kit", 100); err != nil {
		t.Fatalf("Inventory.CreateItem failed: %v", err)
	}

	// Carts v2: GetByNumber, Update, ForCustomer, UpdateItem, RemoveItem, SetBillingAddress,
	// SetShipping, GetShippingRates, SetPayment, CompleteSettledExternally, GetAbandoned, GetExpired, Count, Delete
	cart, err := c.Carts().Create(cust.ID, "USD")
	if err != nil {
		t.Fatalf("Carts.Create failed: %v", err)
	}
	if byNum, err := c.Carts().GetByNumber(cart.CartNumber); err != nil || byNum == nil || byNum.ID != cart.ID {
		t.Fatalf("Carts.GetByNumber failed: %+v, err=%v", byNum, err)
	}
	if _, err := c.Carts().Update(cart.ID, UpdateCartInput{Notes: strPtr("VIP order")}); err != nil {
		t.Fatalf("Carts.Update failed: %v", err)
	}
	if forCust, err := c.Carts().ForCustomer(cust.ID); err != nil || len(forCust) != 1 {
		t.Fatalf("Carts.ForCustomer failed: len=%d, err=%v", len(forCust), err)
	}
	item1, err := c.Carts().AddLineItem(cart.ID, AddCartItemInput{
		ProductID: prod.ID,
		SKU:       "SKU-COMP-1",
		Name:      "Compiler Kit",
		Quantity:  1,
		UnitPrice: "100.00",
	})
	if err != nil {
		t.Fatalf("Carts.AddLineItem failed: %v", err)
	}
	if updItem, err := c.Carts().UpdateItem(item1.ID, UpdateCartItemInput{Quantity: int32Ptr(2)}); err != nil || updItem.Quantity != 2 {
		t.Fatalf("Carts.UpdateItem failed: %+v, err=%v", updItem, err)
	}
	item2, err := c.Carts().AddLineItem(cart.ID, AddCartItemInput{
		ProductID: prod.ID,
		SKU:       "SKU-COMP-1",
		Name:      "Compiler Kit Extra",
		Quantity:  1,
		UnitPrice: "100.00",
	})
	if err != nil {
		t.Fatalf("Carts.AddLineItem #2 failed: %v", err)
	}
	if err := c.Carts().RemoveItem(item2.ID); err != nil {
		t.Fatalf("Carts.RemoveItem failed: %v", err)
	}
	addr := CartAddress{
		FirstName:  "Grace",
		LastName:   "Hopper",
		Line1:      "1 Cobol Ln",
		City:       "Arlington",
		State:      strPtr("VA"),
		PostalCode: "22201",
		Country:    "US",
	}
	if _, err := c.Carts().SetBillingAddress(cart.ID, addr); err != nil {
		t.Fatalf("Carts.SetBillingAddress failed: %v", err)
	}
	if _, err := c.Carts().SetShipping(cart.ID, SetCartShippingInput{
		ShippingAddress: addr,
		ShippingMethod:  strPtr("standard"),
		ShippingCarrier: strPtr("ups"),
		ShippingAmount:  strPtr("10.00"),
	}); err != nil {
		t.Fatalf("Carts.SetShipping failed: %v", err)
	}
	if _, err := c.Carts().GetShippingRates(cart.ID); err != nil {
		t.Fatalf("Carts.GetShippingRates failed: %v", err)
	}
	if _, err := c.Carts().SetPayment(cart.ID, SetCartPaymentInput{
		PaymentMethod: "credit_card",
		PaymentToken:  strPtr("tok_test_123"),
	}); err != nil {
		t.Fatalf("Carts.SetPayment failed: %v", err)
	}
	checkoutRes, err := c.Carts().CompleteSettledExternally(cart.ID)
	if err != nil || checkoutRes.OrderID == "" {
		t.Fatalf("Carts.CompleteSettledExternally failed: %+v, err=%v", checkoutRes, err)
	}
	if _, err := c.Carts().GetAbandoned(); err != nil {
		t.Fatalf("Carts.GetAbandoned failed: %v", err)
	}
	if _, err := c.Carts().GetExpired(); err != nil {
		t.Fatalf("Carts.GetExpired failed: %v", err)
	}
	if cnt, err := c.Carts().Count(nil); err != nil || cnt < 1 {
		t.Fatalf("Carts.Count failed: %d, err=%v", cnt, err)
	}
	delCart, err := c.Carts().Create(cust.ID, "USD")
	if err != nil {
		t.Fatalf("Carts.Create for delete failed: %v", err)
	}
	if err := c.Carts().Delete(delCart.ID); err != nil {
		t.Fatalf("Carts.Delete failed: %v", err)
	}

	// Orders v2: CreateFromCart, GetByNumber, Update, ListForCustomer, AddItem, RemoveItem,
	// RemoveItemWith, Count, ShipWithTracking, ShipLines, Deliver, CancelWith, Delete
	order, err := c.Orders().Create(cust.ID, []OrderItem{
		{ProductID: prod.ID, SKU: "SKU-COMP-1", Name: "Compiler Kit", Quantity: 2, UnitPrice: "100.00"},
	}, "USD")
	if err != nil {
		t.Fatalf("Orders.Create failed: %v", err)
	}
	if byNum, err := c.Orders().GetByNumber(order.OrderNumber); err != nil || byNum == nil || byNum.ID != order.ID {
		t.Fatalf("Orders.GetByNumber failed: %+v, err=%v", byNum, err)
	}
	if _, err := c.Orders().Update(order.ID, UpdateOrderInput{Notes: strPtr("Rush")}); err != nil {
		t.Fatalf("Orders.Update failed: %v", err)
	}
	if listForCust, err := c.Orders().ListForCustomer(cust.ID); err != nil || len(listForCust) < 2 {
		t.Fatalf("Orders.ListForCustomer failed: len=%d, err=%v", len(listForCust), err)
	}
	addedLine, err := c.Orders().AddItem(order.ID, OrderItem{
		ProductID: prod.ID,
		SKU:       "SKU-COMP-1",
		Name:      "Extra Compiler Kit",
		Quantity:  1,
		UnitPrice: "100.00",
	})
	if err != nil {
		t.Fatalf("Orders.AddItem failed: %v", err)
	}
	if err := c.Orders().RemoveItemWith(order.ID, addedLine.ID, RemoveOrderItemInput{AllowOverpayment: false}); err != nil {
		t.Fatalf("Orders.RemoveItemWith failed: %v", err)
	}
	addedLine2, err := c.Orders().AddItem(order.ID, OrderItem{
		ProductID: prod.ID,
		SKU:       "SKU-COMP-1",
		Name:      "Extra 2",
		Quantity:  1,
		UnitPrice: "100.00",
	})
	if err != nil {
		t.Fatalf("Orders.AddItem #2 failed: %v", err)
	}
	if err := c.Orders().RemoveItem(order.ID, addedLine2.ID); err != nil {
		t.Fatalf("Orders.RemoveItem failed: %v", err)
	}
	if cnt, err := c.Orders().Count(nil); err != nil || cnt < 2 {
		t.Fatalf("Orders.Count failed: %d, err=%v", cnt, err)
	}
	if _, err := c.Orders().ShipWithTracking(order.ID, strPtr("1ZTRACKV2")); err != nil {
		t.Fatalf("Orders.ShipWithTracking failed: %v", err)
	}
	if err := c.Inventory().FulfillOrderStock(order.ID); err != nil {
		t.Fatalf("Inventory.FulfillOrderStock failed: %v", err)
	}
	if delivered, err := c.Orders().Deliver(order.ID); err != nil || delivered.Status != "delivered" {
		t.Fatalf("Orders.Deliver failed: %+v, err=%v", delivered, err)
	}

	// CancelWith & Delete on a fresh order
	cancelOrder, err := c.Orders().Create(cust.ID, []OrderItem{
		{ProductID: prod.ID, SKU: "SKU-COMP-1", Name: "Compiler Kit", Quantity: 1, UnitPrice: "100.00"},
	}, "USD")
	if err != nil {
		t.Fatalf("Orders.Create cancelOrder failed: %v", err)
	}
	if cancelled, err := c.Orders().CancelWith(cancelOrder.ID, CancelOrderInput{VoidPayments: true}); err != nil || cancelled.Status != "cancelled" {
		t.Fatalf("Orders.CancelWith failed: %+v, err=%v", cancelled, err)
	}
	if err := c.Orders().Delete(cancelOrder.ID); err != nil {
		t.Fatalf("Orders.Delete failed: %v", err)
	}

	// CreateFromCart + ShipLines
	cartForOrder, err := c.Carts().Create(cust.ID, "USD")
	if err != nil {
		t.Fatalf("Carts.Create for order failed: %v", err)
	}
	fromCart, err := c.Orders().CreateFromCart(cartForOrder.ID, CreateOrderInput{
		CustomerID: cust.ID,
		Items: []OrderItem{
			{ProductID: prod.ID, SKU: "SKU-COMP-1", Name: "Compiler Kit", Quantity: 2, UnitPrice: "100.00"},
		},
	})
	if err != nil {
		t.Fatalf("Orders.CreateFromCart failed: %v", err)
	}
	if _, err := c.Orders().ShipLines(fromCart.ID, strPtr("1ZPARTIAL"), nil); err != nil {
		t.Fatalf("Orders.ShipLines failed: %v", err)
	}

	// Payments v2
	pay, err := c.Payments().Create(order.ID, 200.00, "USD", PaymentMethodCreditCard)
	if err != nil {
		t.Fatalf("Payments.Create failed: %v", err)
	}
	if byNum, err := c.Payments().GetByNumber(pay.PaymentNumber); err != nil || byNum == nil || byNum.ID != pay.ID {
		t.Fatalf("Payments.GetByNumber failed: %+v, err=%v", byNum, err)
	}
	if _, err := c.Payments().Update(pay.ID, UpdatePaymentInput{ExternalID: strPtr("pi_ext_v2_1")}); err != nil {
		t.Fatalf("Payments.Update failed: %v", err)
	}
	if byExt, err := c.Payments().GetByExternalID("pi_ext_v2_1"); err != nil || byExt == nil || byExt.ID != pay.ID {
		t.Fatalf("Payments.GetByExternalID failed: %+v, err=%v", byExt, err)
	}
	if _, err := c.Payments().MarkProcessing(pay.ID); err != nil {
		t.Fatalf("Payments.MarkProcessing failed: %v", err)
	}
	if _, err := c.Payments().Complete(pay.ID); err != nil {
		t.Fatalf("Payments.Complete failed: %v", err)
	}
	if forOrd, err := c.Payments().ForOrder(order.ID); err != nil || len(forOrd) != 1 {
		t.Fatalf("Payments.ForOrder failed: len=%d, err=%v", len(forOrd), err)
	}
	if openCaps, err := c.Payments().OpenCapturesForOrder(order.ID); err != nil || len(openCaps) != 1 {
		t.Fatalf("Payments.OpenCapturesForOrder failed: len=%d, err=%v", len(openCaps), err)
	}
	refund1, err := c.Payments().Refund(pay.ID, 25.00, "partial")
	if err != nil {
		t.Fatalf("Payments.Refund failed: %v", err)
	}
	if gotRef, err := c.Payments().GetRefund(refund1.ID); err != nil || gotRef == nil {
		t.Fatalf("Payments.GetRefund failed: %+v, err=%v", gotRef, err)
	}
	if refs, err := c.Payments().GetRefunds(pay.ID); err != nil || len(refs) != 1 {
		t.Fatalf("Payments.GetRefunds failed: len=%d, err=%v", len(refs), err)
	}
	if completedRef, err := c.Payments().CompleteRefund(refund1.ID); err != nil || completedRef.Status != "completed" {
		t.Fatalf("Payments.CompleteRefund failed: %+v, err=%v", completedRef, err)
	}
	refund2, err := c.Payments().Refund(pay.ID, 10.00, "fail-test")
	if err != nil {
		t.Fatalf("Payments.Refund #2 failed: %v", err)
	}
	if failedRef, err := c.Payments().FailRefund(refund2.ID, "bank_declined"); err != nil || failedRef.Status != "failed" {
		t.Fatalf("Payments.FailRefund failed: %+v, err=%v", failedRef, err)
	}
	pm, err := c.Payments().CreatePaymentMethod(CreatePaymentMethodInput{
		CustomerID: cust.ID,
		MethodType: "credit_card",
		CardBrand:  strPtr("visa"),
		CardLast4:  strPtr("4242"),
		IsDefault:  boolPtr(true),
	})
	if err != nil {
		t.Fatalf("Payments.CreatePaymentMethod failed: %v", err)
	}
	if pms, err := c.Payments().GetPaymentMethods(cust.ID); err != nil || len(pms) != 1 {
		t.Fatalf("Payments.GetPaymentMethods failed: len=%d, err=%v", len(pms), err)
	}
	if err := c.Payments().SetDefaultPaymentMethod(cust.ID, pm.ID); err != nil {
		t.Fatalf("Payments.SetDefaultPaymentMethod failed: %v", err)
	}
	if err := c.Payments().DeletePaymentMethod(pm.ID); err != nil {
		t.Fatalf("Payments.DeletePaymentMethod failed: %v", err)
	}
	if cnt, err := c.Payments().Count(nil); err != nil || cnt < 1 {
		t.Fatalf("Payments.Count failed: %d, err=%v", cnt, err)
	}
	if expired, err := c.Payments().ExpireUnstartedAuthorization(pay.ID); err != nil || expired {
		t.Fatalf("Payments.ExpireUnstartedAuthorization expected false, got %v, err=%v", expired, err)
	}
	if proc, err := c.Payments().SelectedProcessor(pay.ID); err != nil || proc != nil {
		t.Fatalf("Payments.SelectedProcessor expected nil, got %+v, err=%v", proc, err)
	}
	cancelPay, err := c.Payments().Create(fromCart.ID, 50.00, "USD", PaymentMethodCreditCard)
	if err != nil {
		t.Fatalf("Payments.Create cancelPay failed: %v", err)
	}
	if cancelledPay, err := c.Payments().Cancel(cancelPay.ID); err != nil || cancelledPay.Status != "cancelled" {
		t.Fatalf("Payments.Cancel failed: %+v, err=%v", cancelledPay, err)
	}

	// Shipments v2
	shipOrder, err := c.Orders().Create(cust.ID, []OrderItem{
		{ProductID: prod.ID, SKU: "SKU-COMP-1", Name: "Compiler Kit", Quantity: 2, UnitPrice: "100.00"},
	}, "USD")
	if err != nil {
		t.Fatalf("Orders.Create shipOrder failed: %v", err)
	}
	ship, err := c.Shipments().Create(shipOrder.ID, "Grace Hopper", "1 Cobol Ln, Arlington, VA 22201", "ups")
	if err != nil {
		t.Fatalf("Shipments.Create failed: %v", err)
	}
	if byNum, err := c.Shipments().GetByNumber(ship.ShipmentNumber); err != nil || byNum == nil || byNum.ID != ship.ID {
		t.Fatalf("Shipments.GetByNumber failed: %+v, err=%v", byNum, err)
	}
	if _, err := c.Shipments().Update(ship.ID, UpdateShipmentInput{Notes: strPtr("Fragile")}); err != nil {
		t.Fatalf("Shipments.Update failed: %v", err)
	}
	shipItem, err := c.Shipments().AddItem(ship.ID, CreateShipmentItemInput{
		SKU:      "SKU-COMP-1",
		Name:     "Compiler Kit",
		Quantity: 1,
	})
	if err != nil {
		t.Fatalf("Shipments.AddItem failed: %v", err)
	}
	if items, err := c.Shipments().GetItems(ship.ID); err != nil || len(items) < 1 {
		t.Fatalf("Shipments.GetItems failed: len=%d, err=%v", len(items), err)
	}
	if err := c.Shipments().RemoveItem(shipItem.ID); err != nil {
		t.Fatalf("Shipments.RemoveItem failed: %v", err)
	}
	shipItem2, err := c.Shipments().AddItemWithVersion(ship.ID, CreateShipmentItemInput{
		SKU:      "SKU-COMP-1",
		Name:     "Compiler Kit",
		Quantity: 1,
	}, nil)
	if err != nil {
		t.Fatalf("Shipments.AddItemWithVersion failed: %v", err)
	}
	if err := c.Shipments().RemoveItemWithVersion(shipItem2.ID, nil); err != nil {
		t.Fatalf("Shipments.RemoveItemWithVersion failed: %v", err)
	}
	if _, err := c.Shipments().Hold(ship.ID); err != nil {
		t.Fatalf("Shipments.Hold failed: %v", err)
	}
	if _, err := c.Shipments().MarkProcessing(ship.ID); err != nil {
		t.Fatalf("Shipments.MarkProcessing failed: %v", err)
	}
	if _, err := c.Shipments().MarkReady(ship.ID); err != nil {
		t.Fatalf("Shipments.MarkReady failed: %v", err)
	}
	if _, err := c.Shipments().Ship(ship.ID, "1ZSHIPV2999"); err != nil {
		t.Fatalf("Shipments.Ship failed: %v", err)
	}
	if byTrack, err := c.Shipments().GetByTracking("1ZSHIPV2999"); err != nil || byTrack == nil || byTrack.ID != ship.ID {
		t.Fatalf("Shipments.GetByTracking failed: %+v, err=%v", byTrack, err)
	}
	if _, err := c.Shipments().MarkInTransit(ship.ID); err != nil {
		t.Fatalf("Shipments.MarkInTransit failed: %v", err)
	}
	if _, err := c.Shipments().AddEvent(ship.ID, AddShipmentEventInput{
		EventType:   "arrived_hub",
		Location:    strPtr("Louisville, KY"),
		Description: strPtr("Arrived at carrier hub"),
	}); err != nil {
		t.Fatalf("Shipments.AddEvent failed: %v", err)
	}
	if evs, err := c.Shipments().GetEvents(ship.ID); err != nil || len(evs) < 1 {
		t.Fatalf("Shipments.GetEvents failed: len=%d, err=%v", len(evs), err)
	}
	if _, err := c.Shipments().MarkOutForDelivery(ship.ID); err != nil {
		t.Fatalf("Shipments.MarkOutForDelivery failed: %v", err)
	}
	if _, err := c.Shipments().MarkFailed(ship.ID); err != nil {
		t.Fatalf("Shipments.MarkFailed failed: %v", err)
	}
	if forOrd, err := c.Shipments().ForOrder(shipOrder.ID); err != nil || len(forOrd) != 1 {
		t.Fatalf("Shipments.ForOrder failed: len=%d, err=%v", len(forOrd), err)
	}
	if cnt, err := c.Shipments().Count(nil); err != nil || cnt < 1 {
		t.Fatalf("Shipments.Count failed: %d, err=%v", cnt, err)
	}

	// Returns v2
	ret, err := c.Returns().Create(order.ID, ReturnReasonDefective, "cracked case")
	if err != nil {
		t.Fatalf("Returns.Create failed: %v", err)
	}
	if pending, err := c.Returns().ListPending(); err != nil || len(pending) < 1 {
		t.Fatalf("Returns.ListPending failed: len=%d, err=%v", len(pending), err)
	}
	if forOrd, err := c.Returns().ListForOrder(order.ID); err != nil || len(forOrd) != 1 {
		t.Fatalf("Returns.ListForOrder failed: len=%d, err=%v", len(forOrd), err)
	}
	if forCust, err := c.Returns().ListForCustomer(cust.ID); err != nil || len(forCust) < 1 {
		t.Fatalf("Returns.ListForCustomer failed: len=%d, err=%v", len(forCust), err)
	}
	if _, err := c.Returns().Update(ret.ID, UpdateReturnInput{Notes: strPtr("verified photo")}); err != nil {
		t.Fatalf("Returns.Update failed: %v", err)
	}
	if _, err := c.Returns().Approve(ret.ID); err != nil {
		t.Fatalf("Returns.Approve failed: %v", err)
	}
	if _, err := c.Returns().AddTracking(ret.ID, "1ZRETV2"); err != nil {
		t.Fatalf("Returns.AddTracking failed: %v", err)
	}
	if recRet, err := c.Returns().MarkReceived(ret.ID); err != nil || recRet.Status != "received" {
		t.Fatalf("Returns.MarkReceived failed: %+v, err=%v", recRet, err)
	}
	if cnt, err := c.Returns().Count(nil); err != nil || cnt < 1 {
		t.Fatalf("Returns.Count failed: %d, err=%v", cnt, err)
	}
	retCancel, err := c.Returns().Create(fromCart.ID, ReturnReasonChangedMind, "cancel me")
	if err != nil {
		t.Fatalf("Returns.Create cancel failed: %v", err)
	}
	if cancelledRet, err := c.Returns().Cancel(retCancel.ID); err != nil || cancelledRet.Status != "cancelled" {
		t.Fatalf("Returns.Cancel failed: %+v, err=%v", cancelledRet, err)
	}

	// Invoices v2
	inv, err := c.Invoices().Create(cust.ID, []InvoiceItem{
		{Description: "Consulting", Quantity: "2", UnitPrice: "150.00"},
	}, "buyer-v2@example.com")
	if err != nil {
		t.Fatalf("Invoices.Create failed: %v", err)
	}
	if byNum, err := c.Invoices().GetByNumber(inv.InvoiceNumber); err != nil || byNum == nil || byNum.ID != inv.ID {
		t.Fatalf("Invoices.GetByNumber failed: %+v, err=%v", byNum, err)
	}
	if _, err := c.Invoices().Update(inv.ID, UpdateInvoiceInput{Notes: strPtr("Net 30")}); err != nil {
		t.Fatalf("Invoices.Update failed: %v", err)
	}
	invLine, err := c.Invoices().AddItem(inv.ID, CreateInvoiceItemInput{
		Description: "Support Add-on",
		Quantity:    "1",
		UnitPrice:   "50.00",
	})
	if err != nil {
		t.Fatalf("Invoices.AddItem failed: %v", err)
	}
	if _, err := c.Invoices().UpdateItem(invLine.ID, CreateInvoiceItemInput{
		Description: "Support Add-on Pro",
		Quantity:    "1",
		UnitPrice:   "75.00",
	}); err != nil {
		t.Fatalf("Invoices.UpdateItem failed: %v", err)
	}
	if items, err := c.Invoices().GetItems(inv.ID); err != nil || len(items) != 2 {
		t.Fatalf("Invoices.GetItems failed: len=%d, err=%v", len(items), err)
	}
	if err := c.Invoices().RemoveItem(invLine.ID); err != nil {
		t.Fatalf("Invoices.RemoveItem failed: %v", err)
	}
	if _, err := c.Invoices().Recalculate(inv.ID); err != nil {
		t.Fatalf("Invoices.Recalculate failed: %v", err)
	}
	if _, err := c.Invoices().Send(inv.ID); err != nil {
		t.Fatalf("Invoices.Send failed: %v", err)
	}
	if viewed, err := c.Invoices().MarkViewed(inv.ID); err != nil || viewed.Status != "viewed" {
		t.Fatalf("Invoices.MarkViewed failed: %+v, err=%v", viewed, err)
	}
	if disputed, err := c.Invoices().Dispute(inv.ID); err != nil || disputed.Status != "disputed" {
		t.Fatalf("Invoices.Dispute failed: %+v, err=%v", disputed, err)
	}
	if writtenOff, err := c.Invoices().WriteOff(inv.ID); err != nil || writtenOff.Status != "written_off" {
		t.Fatalf("Invoices.WriteOff failed: %+v, err=%v", writtenOff, err)
	}
	if forCust, err := c.Invoices().ForCustomer(cust.ID); err != nil || len(forCust) != 1 {
		t.Fatalf("Invoices.ForCustomer failed: len=%d, err=%v", len(forCust), err)
	}
	if _, err := c.Invoices().ForOrder(order.ID); err != nil {
		t.Fatalf("Invoices.ForOrder failed: %v", err)
	}
	if _, err := c.Payments().ForInvoice(inv.ID); err != nil {
		t.Fatalf("Payments.ForInvoice failed: %v", err)
	}
	if cnt, err := c.Invoices().Count(nil); err != nil || cnt < 1 {
		t.Fatalf("Invoices.Count failed: %d, err=%v", cnt, err)
	}
	if bal, err := c.Invoices().CustomerBalance(cust.ID); err != nil || bal == "" {
		t.Fatalf("Invoices.CustomerBalance failed: %q, err=%v", bal, err)
	}
}
