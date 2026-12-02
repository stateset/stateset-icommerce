package stateset

import (
	"testing"
)

func TestCreditManagementLifecycle(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer commerce.Close()

	customer, err := commerce.Customers().Create("credit-go@example.com", "Grace", "Hopper", "")
	if err != nil {
		t.Fatalf("Customers.Create failed: %v", err)
	}

	acct, err := commerce.Credit().CreateCreditAccount(CreateCreditAccountInput{
		CustomerID:   customer.ID,
		CreditLimit:  "10000.00",
		Currency:     "USD",
		PaymentTerms: "Net 30",
		RiskRating:   "low",
	})
	if err != nil {
		t.Fatalf("Credit.CreateCreditAccount failed: %v", err)
	}
	if acct.CreditLimit != "10000.00" || acct.AvailableCredit != "10000.00" {
		t.Fatalf("unexpected initial credit account: %+v", acct)
	}

	fetched, err := commerce.Credit().GetCreditAccount(acct.ID)
	if err != nil || fetched == nil || fetched.ID != acct.ID {
		t.Fatalf("Credit.GetCreditAccount failed: %v, %+v", err, fetched)
	}
	byCust, err := commerce.Credit().GetCreditAccountByCustomer(customer.ID)
	if err != nil || byCust == nil || byCust.ID != acct.ID {
		t.Fatalf("Credit.GetCreditAccountByCustomer failed: %v, %+v", err, byCust)
	}

	terms := "Net 45"
	updated, err := commerce.Credit().UpdateCreditAccount(acct.ID, UpdateCreditAccountInput{PaymentTerms: &terms})
	if err != nil || updated.PaymentTerms == nil || *updated.PaymentTerms != "Net 45" {
		t.Fatalf("Credit.UpdateCreditAccount failed: %v, %+v", err, updated)
	}

	accounts, err := commerce.Credit().ListCreditAccounts(nil)
	if err != nil || len(accounts) != 1 {
		t.Fatalf("Credit.ListCreditAccounts failed: %v, len=%d", err, len(accounts))
	}

	adjusted, err := commerce.Credit().AdjustCreditLimit(customer.ID, "15000.00", "Annual expansion")
	if err != nil || adjusted.CreditLimit != "15000.00" {
		t.Fatalf("Credit.AdjustCreditLimit failed: %v, %+v", err, adjusted)
	}

	check, err := commerce.Credit().CheckCredit(customer.ID, "2500.00")
	if err != nil || !check.Approved {
		t.Fatalf("Credit.CheckCredit failed: %v, %+v", err, check)
	}

	// Create a real persisted order via storefront checkout for reserve/charge/hold tests
	product, err := commerce.Products().Create("Industrial Pump", "PUMP-CR-1", 250.00, "B2B Pump")
	if err != nil {
		t.Fatalf("Products.Create failed: %v", err)
	}
	if _, err := commerce.Products().Publish(product.ID); err != nil {
		t.Fatalf("Products.Publish failed: %v", err)
	}
	if _, err := commerce.Inventory().CreateItem("PUMP-CR-1", "Industrial Pump", 25); err != nil {
		t.Fatalf("Inventory.CreateItem failed: %v", err)
	}
	cart, err := commerce.Carts().Create(customer.ID, "USD")
	if err != nil {
		t.Fatalf("Carts.Create failed: %v", err)
	}
	if _, err := commerce.Carts().AddLineItem(cart.ID, AddCartItemInput{
		ProductID: product.ID,
		SKU:       "PUMP-CR-1",
		Name:      "Industrial Pump",
		Quantity:  2,
		UnitPrice: "250.00",
	}); err != nil {
		t.Fatalf("Carts.AddLineItem failed: %v", err)
	}
	if _, err := commerce.Carts().SetShippingAddress(cart.ID, CartAddress{
		FirstName: "Grace", LastName: "Hopper", Line1: "100 Harbor Way",
		City: "Boston", State: strPtr("MA"), PostalCode: "02110", Country: "US",
	}); err != nil {
		t.Fatalf("Carts.SetShippingAddress failed: %v", err)
	}
	checkout, err := commerce.Carts().Complete(cart.ID)
	if err != nil {
		t.Fatalf("Carts.Complete failed: %v", err)
	}

	reserved, err := commerce.Credit().ReserveCredit(customer.ID, checkout.OrderID, "500.00")
	if err != nil || reserved.HoldAmount != "500.00" {
		t.Fatalf("Credit.ReserveCredit failed: %v, %+v", err, reserved)
	}
	released, err := commerce.Credit().ReleaseCreditReservation(customer.ID, checkout.OrderID)
	if err != nil || released.HoldAmount != "0.00" {
		t.Fatalf("Credit.ReleaseCreditReservation failed: %v, %+v", err, released)
	}
	charged, err := commerce.Credit().ChargeCredit(customer.ID, checkout.OrderID, "500.00")
	if err != nil || charged.CurrentBalance != "500.00" {
		t.Fatalf("Credit.ChargeCredit failed: %v, %+v", err, charged)
	}

	paid, err := commerce.Credit().ApplyPayment(customer.ID, "200.00", "")
	if err != nil || paid.CurrentBalance != "300.00" {
		t.Fatalf("Credit.ApplyPayment failed: %v, %+v", err, paid)
	}

	tx, err := commerce.Credit().RecordTransaction(RecordCreditTransactionInput{
		CustomerID:      customer.ID,
		TransactionType: "adjustment",
		Amount:          "50.00",
		Notes:           "Goodwill adjustment",
	})
	if err != nil || tx.Amount != "50.00" {
		t.Fatalf("Credit.RecordTransaction failed: %v, %+v", err, tx)
	}
	txs, err := commerce.Credit().ListTransactions(map[string]any{"customer_id": customer.ID})
	if err != nil || len(txs) == 0 {
		t.Fatalf("Credit.ListTransactions failed: %v, len=%d", err, len(txs))
	}

	hold, err := commerce.Credit().PlaceHold(PlaceCreditHoldInput{
		CustomerID: customer.ID,
		OrderID:    checkout.OrderID,
		HoldType:   "manual",
		HoldAmount: "100.00",
		Reason:     "Manual risk check",
		PlacedBy:   "risk-ops",
	})
	if err != nil || hold.Status != "active" {
		t.Fatalf("Credit.PlaceHold failed: %v, %+v", err, hold)
	}
	gotHold, err := commerce.Credit().GetHold(hold.ID)
	if err != nil || gotHold == nil || gotHold.ID != hold.ID {
		t.Fatalf("Credit.GetHold failed: %v, %+v", err, gotHold)
	}
	if active, err := commerce.Credit().GetActiveHolds(customer.ID); err != nil || len(active) != 1 {
		t.Fatalf("Credit.GetActiveHolds failed: %v, len=%d", err, len(active))
	}
	if orderHolds, err := commerce.Credit().GetHoldsForOrder(checkout.OrderID); err != nil || len(orderHolds) != 1 {
		t.Fatalf("Credit.GetHoldsForOrder failed: %v, len=%d", err, len(orderHolds))
	}
	if allHolds, err := commerce.Credit().ListHolds(nil); err != nil || len(allHolds) != 1 {
		t.Fatalf("Credit.ListHolds failed: %v, len=%d", err, len(allHolds))
	}
	if rel, err := commerce.Credit().ReleaseHold(ReleaseCreditHoldInput{
		HoldID: hold.ID, ReleasedBy: "risk-lead", ReleaseNotes: "Cleared",
	}); err != nil || rel.Status != "released" {
		t.Fatalf("Credit.ReleaseHold failed: %v, %+v", err, rel)
	}

	app, err := commerce.Credit().SubmitApplication(SubmitCreditApplicationInput{
		CustomerID:     customer.ID,
		RequestedLimit: "25000.00",
		BusinessName:   "Hopper Labs",
		AnnualRevenue:  "5000000.00",
	})
	if err != nil || app.Status != "pending" {
		t.Fatalf("Credit.SubmitApplication failed: %v, %+v", err, app)
	}
	if gotApp, err := commerce.Credit().GetApplication(app.ID); err != nil || gotApp == nil {
		t.Fatalf("Credit.GetApplication failed: %v", err)
	}
	if apps, err := commerce.Credit().ListApplications(nil); err != nil || len(apps) != 1 {
		t.Fatalf("Credit.ListApplications failed: %v, len=%d", err, len(apps))
	}
	approvedAmt := "20000.00"
	if reviewed, err := commerce.Credit().ReviewApplication(ReviewCreditApplicationInput{
		ApplicationID: app.ID,
		ApprovedLimit: &approvedAmt,
		Status:        "approved",
		ReviewedBy:    "credit-officer",
	}); err != nil || reviewed.Status != "approved" {
		t.Fatalf("Credit.ReviewApplication failed: %v, %+v", err, reviewed)
	}

	app2, err := commerce.Credit().SubmitApplication(SubmitCreditApplicationInput{
		CustomerID: customer.ID, RequestedLimit: "30000.00",
	})
	if err != nil {
		t.Fatalf("Credit.SubmitApplication(2) failed: %v", err)
	}
	if withdrawn, err := commerce.Credit().WithdrawApplication(app2.ID); err != nil || withdrawn.Status != "withdrawn" {
		t.Fatalf("Credit.WithdrawApplication failed: %v, %+v", err, withdrawn)
	}

	if suspended, err := commerce.Credit().SuspendCreditAccount(customer.ID, "Temporary hold"); err != nil || suspended.Status != "suspended" {
		t.Fatalf("Credit.SuspendCreditAccount failed: %v, %+v", err, suspended)
	}
	if reactivated, err := commerce.Credit().ReactivateCreditAccount(customer.ID); err != nil || reactivated.Status != "active" {
		t.Fatalf("Credit.ReactivateCreditAccount failed: %v, %+v", err, reactivated)
	}

	if summary, err := commerce.Credit().GetCustomerSummary(customer.ID); err != nil || summary == nil {
		t.Fatalf("Credit.GetCustomerSummary failed: %v, %+v", err, summary)
	}
	if _, err := commerce.Credit().GetAgingReport(); err != nil {
		t.Fatalf("Credit.GetAgingReport failed: %v", err)
	}
	if _, err := commerce.Credit().GetOverLimitCustomers(); err != nil {
		t.Fatalf("Credit.GetOverLimitCustomers failed: %v", err)
	}
}

func TestFixedAssetsAndShippingZonesLifecycle(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer commerce.Close()

	// Fixed Assets
	supported, err := commerce.FixedAssets().IsSupported()
	if err != nil || !supported {
		t.Fatalf("FixedAssets.IsSupported failed: %v, supported=%v", err, supported)
	}
	asset, err := commerce.FixedAssets().Create(CreateFixedAssetInput{
		Name:               "Delivery Van #1",
		Category:           "vehicle",
		AcquisitionDate:    "2026-01-15",
		AcquisitionCost:    "36000.00",
		SalvageValue:       "6000.00",
		UsefulLifeMonths:   60,
		DepreciationMethod: DepreciationMethodSpec{Method: "straight_line"},
		Currency:           "USD",
	})
	if err != nil || asset.Status != "draft" {
		t.Fatalf("FixedAssets.Create failed: %v, %+v", err, asset)
	}
	newName := "Delivery Van #1A"
	if updated, err := commerce.FixedAssets().Update(asset.ID, UpdateFixedAssetInput{Name: &newName}); err != nil || updated.Name != newName {
		t.Fatalf("FixedAssets.Update failed: %v, %+v", err, updated)
	}
	if inSvc, err := commerce.FixedAssets().PlaceInService(asset.ID, "2026-01-15"); err != nil || inSvc.Status != "in_service" {
		t.Fatalf("FixedAssets.PlaceInService failed: %v, %+v", err, inSvc)
	}
	sched, err := commerce.FixedAssets().GenerateSchedule(asset.ID)
	if err != nil || len(sched.Entries) != 60 || sched.TotalDepreciation != "30000.00" {
		t.Fatalf("FixedAssets.GenerateSchedule failed: %v, %+v", err, sched)
	}
	if gotSched, err := commerce.FixedAssets().GetSchedule(asset.ID); err != nil || gotSched == nil || len(gotSched.Entries) != 60 {
		t.Fatalf("FixedAssets.GetSchedule failed: %v, %+v", err, gotSched)
	}
	if posted, err := commerce.FixedAssets().PostDepreciation(asset.ID, 3); err != nil || posted.AccumulatedDepreciation != "1500.00" {
		t.Fatalf("FixedAssets.PostDepreciation failed: %v, %+v", err, posted)
	}
	if disposed, err := commerce.FixedAssets().Dispose(asset.ID, "2026-06-01", "35000.00", "Sold to fleet buyer"); err != nil || disposed.Status != "disposed" {
		t.Fatalf("FixedAssets.Dispose failed: %v, %+v", err, disposed)
	}
	asset2, err := commerce.FixedAssets().Create(CreateFixedAssetInput{
		Name:               "Warehouse Scanner",
		Category:           "equipment",
		AcquisitionDate:    "2026-01-15",
		AcquisitionCost:    "1200.00",
		SalvageValue:       "0.00",
		UsefulLifeMonths:   12,
		DepreciationMethod: DepreciationMethodSpec{Method: "straight_line"},
		Currency:           "USD",
	})
	if err != nil {
		t.Fatalf("FixedAssets.Create(2) failed: %v", err)
	}
	if _, err := commerce.FixedAssets().PlaceInService(asset2.ID, "2026-01-15"); err != nil {
		t.Fatalf("FixedAssets.PlaceInService(2) failed: %v", err)
	}
	if wo, err := commerce.FixedAssets().WriteOff(asset2.ID, "2026-02-01", "Damaged"); err != nil || wo.Status != "written_off" {
		t.Fatalf("FixedAssets.WriteOff failed: %v, %+v", err, wo)
	}
	if got, err := commerce.FixedAssets().Get(asset.ID); err != nil || got == nil {
		t.Fatalf("FixedAssets.Get failed: %v", err)
	}
	if list, err := commerce.FixedAssets().List(nil); err != nil || len(list) != 2 {
		t.Fatalf("FixedAssets.List failed: %v, len=%d", err, len(list))
	}

	// Shipping Zones & Methods
	if ok, err := commerce.ShippingZones().IsSupported(); err != nil || !ok {
		t.Fatalf("ShippingZones.IsSupported failed: %v", err)
	}
	zone, err := commerce.ShippingZones().Create(CreateShippingZoneInput{
		Name:      "US Domestic",
		Countries: []string{"US"},
		Regions:   []string{"CA", "NY"},
	})
	if err != nil || zone.Name != "US Domestic" {
		t.Fatalf("ShippingZones.Create failed: %v, %+v", err, zone)
	}
	if gotZone, err := commerce.ShippingZones().Get(zone.ID); err != nil || gotZone == nil {
		t.Fatalf("ShippingZones.Get failed: %v", err)
	}
	updZoneName := "US Priority"
	if updZone, err := commerce.ShippingZones().Update(zone.ID, UpdateShippingZoneInput{Name: &updZoneName}); err != nil || updZone.Name != updZoneName {
		t.Fatalf("ShippingZones.Update failed: %v, %+v", err, updZone)
	}
	if zones, err := commerce.ShippingZones().List(nil); err != nil || len(zones) != 1 {
		t.Fatalf("ShippingZones.List failed: %v, len=%d", err, len(zones))
	}
	if matched, err := commerce.ShippingZones().FindMatchingZones("US", "CA", "94107"); err != nil || len(matched) != 1 {
		t.Fatalf("ShippingZones.FindMatchingZones failed: %v, len=%d", err, len(matched))
	}
	minDays := int32(2)
	maxDays := int32(5)
	method, err := commerce.ShippingZones().CreateMethod(CreateZoneShippingMethodInput{
		ZoneID:          zone.ID,
		Name:            "Ground Flat",
		Carrier:         "UPS",
		MethodType:      "flat",
		BaseRate:        "9.95",
		Currency:        "USD",
		MinDeliveryDays: &minDays,
		MaxDeliveryDays: &maxDays,
	})
	if err != nil || method.BaseRate != "9.95" {
		t.Fatalf("ShippingZones.CreateMethod failed: %v, %+v", err, method)
	}
	if gotMethod, err := commerce.ShippingZones().GetMethod(method.ID); err != nil || gotMethod == nil {
		t.Fatalf("ShippingZones.GetMethod failed: %v", err)
	}
	if methods, err := commerce.ShippingZones().ListMethods(nil); err != nil || len(methods) != 1 {
		t.Fatalf("ShippingZones.ListMethods failed: %v, len=%d", err, len(methods))
	}
	rates, err := commerce.ShippingZones().CalculateRates(ZoneShippingRateRequest{
		Country:    "US",
		Region:     "CA",
		OrderTotal: "100.00",
		Currency:   "USD",
	})
	if err != nil || len(rates) != 1 || rates[0].Rate != "9.95" {
		t.Fatalf("ShippingZones.CalculateRates failed: %v, %+v", err, rates)
	}
	if err := commerce.ShippingZones().DeleteMethod(method.ID); err != nil {
		t.Fatalf("ShippingZones.DeleteMethod failed: %v", err)
	}
	if err := commerce.ShippingZones().Delete(zone.ID); err != nil {
		t.Fatalf("ShippingZones.Delete failed: %v", err)
	}
}

func TestReviewsWishlistsSegmentsCurrencyAndAnalytics(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer commerce.Close()

	customer, err := commerce.Customers().Create("engage-go@example.com", "Alan", "Turing", "")
	if err != nil {
		t.Fatalf("Customers.Create failed: %v", err)
	}
	product, err := commerce.Products().Create("Enigma Keyboard", "KEY-001", 199.00, "Mechanical")
	if err != nil {
		t.Fatalf("Products.Create failed: %v", err)
	}

	// Reviews
	if ok, err := commerce.Reviews().IsSupported(); err != nil || !ok {
		t.Fatalf("Reviews.IsSupported failed: %v", err)
	}
	rev, err := commerce.Reviews().Create(CreateReviewInput{
		ProductID:        product.ID,
		CustomerID:       customer.ID,
		Rating:           5,
		Title:            "Superb",
		Body:             "Tactile perfection",
		VerifiedPurchase: true,
	})
	if err != nil || rev.Rating != 5 {
		t.Fatalf("Reviews.Create failed: %v, %+v", err, rev)
	}
	approvedStatus := "approved"
	if upd, err := commerce.Reviews().Update(rev.ID, UpdateReviewInput{Status: &approvedStatus}); err != nil || upd.Status != "approved" {
		t.Fatalf("Reviews.Update failed: %v, %+v", err, upd)
	}
	if err := commerce.Reviews().MarkHelpful(rev.ID); err != nil {
		t.Fatalf("Reviews.MarkHelpful failed: %v", err)
	}
	if err := commerce.Reviews().MarkReported(rev.ID); err != nil {
		t.Fatalf("Reviews.MarkReported failed: %v", err)
	}
	if gotRev, err := commerce.Reviews().Get(rev.ID); err != nil || gotRev == nil || gotRev.HelpfulCount != 1 {
		t.Fatalf("Reviews.Get failed: %v, %+v", err, gotRev)
	}
	if revs, err := commerce.Reviews().List(nil); err != nil || len(revs) != 1 {
		t.Fatalf("Reviews.List failed: %v, len=%d", err, len(revs))
	}
	if summary, err := commerce.Reviews().GetSummary(product.ID); err != nil || summary.TotalReviews != 1 {
		t.Fatalf("Reviews.GetSummary failed: %v, %+v", err, summary)
	}
	if err := commerce.Reviews().Delete(rev.ID); err != nil {
		t.Fatalf("Reviews.Delete failed: %v", err)
	}

	// Wishlists
	if ok, err := commerce.Wishlists().IsSupported(); err != nil || !ok {
		t.Fatalf("Wishlists.IsSupported failed: %v", err)
	}
	wl, err := commerce.Wishlists().Create(CreateWishlistInput{
		CustomerID: customer.ID,
		Name:       "Desk Setup",
		IsPublic:   true,
	})
	if err != nil || wl.Name != "Desk Setup" {
		t.Fatalf("Wishlists.Create failed: %v, %+v", err, wl)
	}
	newWlName := "Studio Setup"
	if upd, err := commerce.Wishlists().Update(wl.ID, UpdateWishlistInput{Name: &newWlName}); err != nil || upd.Name != newWlName {
		t.Fatalf("Wishlists.Update failed: %v, %+v", err, upd)
	}
	qty := uint32(2)
	if item, err := commerce.Wishlists().AddItem(wl.ID, AddWishlistItemInput{
		ProductID: product.ID,
		Quantity:  &qty,
		Note:      "Gift",
	}); err != nil || item.Quantity != 2 {
		t.Fatalf("Wishlists.AddItem failed: %v, %+v", err, item)
	}
	if gotWl, err := commerce.Wishlists().Get(wl.ID); err != nil || gotWl == nil || len(gotWl.Items) != 1 {
		t.Fatalf("Wishlists.Get failed: %v, %+v", err, gotWl)
	}
	if wls, err := commerce.Wishlists().List(nil); err != nil || len(wls) != 1 {
		t.Fatalf("Wishlists.List failed: %v, len=%d", err, len(wls))
	}
	if err := commerce.Wishlists().RemoveItem(wl.ID, product.ID); err != nil {
		t.Fatalf("Wishlists.RemoveItem failed: %v", err)
	}
	if err := commerce.Wishlists().Delete(wl.ID); err != nil {
		t.Fatalf("Wishlists.Delete failed: %v", err)
	}

	// Segments
	if ok, err := commerce.Segments().IsSupported(); err != nil || !ok {
		t.Fatalf("Segments.IsSupported failed: %v", err)
	}
	seg, err := commerce.Segments().Create(CreateSegmentInput{
		Name:        "VIP Buyers",
		SegmentType: "static",
	})
	if err != nil || seg.Name != "VIP Buyers" {
		t.Fatalf("Segments.Create failed: %v, %+v", err, seg)
	}
	segName := "Enterprise VIP"
	if upd, err := commerce.Segments().Update(seg.ID, UpdateSegmentInput{Name: &segName}); err != nil || upd.Name != segName {
		t.Fatalf("Segments.Update failed: %v, %+v", err, upd)
	}
	if _, err := commerce.Segments().AddMember(seg.ID, customer.ID); err != nil {
		t.Fatalf("Segments.AddMember failed: %v", err)
	}
	if isMem, err := commerce.Segments().IsMember(seg.ID, customer.ID); err != nil || !isMem {
		t.Fatalf("Segments.IsMember failed: %v, isMem=%v", err, isMem)
	}
	if cnt, err := commerce.Segments().CountMembers(seg.ID); err != nil || cnt != 1 {
		t.Fatalf("Segments.CountMembers failed: %v, cnt=%d", err, cnt)
	}
	if members, err := commerce.Segments().ListMembers(seg.ID, 10, 0); err != nil || len(members) != 1 {
		t.Fatalf("Segments.ListMembers failed: %v, len=%d", err, len(members))
	}
	if err := commerce.Segments().RemoveMember(seg.ID, customer.ID); err != nil {
		t.Fatalf("Segments.RemoveMember failed: %v", err)
	}
	if gotSeg, err := commerce.Segments().Get(seg.ID); err != nil || gotSeg == nil {
		t.Fatalf("Segments.Get failed: %v", err)
	}
	if segs, err := commerce.Segments().List(nil); err != nil || len(segs) != 1 {
		t.Fatalf("Segments.List failed: %v, len=%d", err, len(segs))
	}
	if err := commerce.Segments().Delete(seg.ID); err != nil {
		t.Fatalf("Segments.Delete failed: %v", err)
	}

	// Currency exact-decimal completion
	rateRec, err := commerce.Currency().SetRateExact(SetExchangeRateInput{
		BaseCurrency:  CurrencyUSD,
		QuoteCurrency: CurrencyEUR,
		Rate:          "0.9250",
		Source:        "ecb",
	})
	if err != nil || rateRec.Rate != "0.9250" {
		t.Fatalf("Currency.SetRateExact failed: %v, %+v", err, rateRec)
	}
	if _, err := commerce.Currency().SetRates([]SetExchangeRateInput{{
		BaseCurrency: CurrencyUSD, QuoteCurrency: CurrencyGBP, Rate: "0.7900", Source: "boe",
	}}); err != nil {
		t.Fatalf("Currency.SetRates failed: %v", err)
	}
	if ratesFor, err := commerce.Currency().GetRatesFor(CurrencyUSD); err != nil || len(ratesFor) < 2 {
		t.Fatalf("Currency.GetRatesFor failed: %v, len=%d", err, len(ratesFor))
	}
	if allRates, err := commerce.Currency().ListRates(nil); err != nil || len(allRates) < 2 {
		t.Fatalf("Currency.ListRates failed: %v, len=%d", err, len(allRates))
	}
	if conv, err := commerce.Currency().ConvertExact(ConvertCurrencyInput{
		From: CurrencyUSD, To: CurrencyEUR, Amount: "100.00",
	}); err != nil || (conv.ConvertedAmount != "92.50" && conv.ConvertedAmount != "92.500000") {
		t.Fatalf("Currency.ConvertExact failed: %v, %+v", err, conv)
	}
	if amt, err := commerce.Currency().ConvertAmount("200.00", CurrencyUSD, CurrencyEUR); err != nil || (amt != "185.00" && amt != "185.000000") {
		t.Fatalf("Currency.ConvertAmount failed: %v, amt=%s", err, amt)
	}
	if _, err := commerce.Currency().EnableCurrencies([]Currency{CurrencyUSD, CurrencyEUR, CurrencyGBP}); err != nil {
		t.Fatalf("Currency.EnableCurrencies failed: %v", err)
	}
	if enabled, err := commerce.Currency().IsEnabled(CurrencyEUR); err != nil || !enabled {
		t.Fatalf("Currency.IsEnabled failed: %v, enabled=%v", err, enabled)
	}
	if _, err := commerce.Currency().SetBaseCurrency(CurrencyEUR); err != nil {
		t.Fatalf("Currency.SetBaseCurrency failed: %v", err)
	}
	if base, err := commerce.Currency().BaseCurrency(); err != nil || base != CurrencyEUR {
		t.Fatalf("Currency.BaseCurrency failed: %v, base=%s", err, base)
	}
	if _, err := commerce.Currency().UpdateSettings(StoreCurrencySettings{
		BaseCurrency:      "USD",
		EnabledCurrencies: []string{"USD", "EUR"},
		AutoConvert:       true,
		RoundingMode:      "half_up",
	}); err != nil {
		t.Fatalf("Currency.UpdateSettings failed: %v", err)
	}
	if enabledList, err := commerce.Currency().EnabledCurrencies(); err != nil || len(enabledList) != 2 {
		t.Fatalf("Currency.EnabledCurrencies failed: %v, %+v", err, enabledList)
	}
	if formatted, err := commerce.Currency().Format("49.99", CurrencyUSD); err != nil || formatted != "$49.99" {
		t.Fatalf("Currency.Format failed: %v, formatted=%q", err, formatted)
	}
	if err := commerce.Currency().DeleteRate(rateRec.ID); err != nil {
		t.Fatalf("Currency.DeleteRate failed: %v", err)
	}

	// Analytics completion
	q := &AnalyticsQuery{Period: "last30_days", Granularity: "day"}
	if _, err := commerce.Analytics().RevenueByPeriod(q); err != nil {
		t.Fatalf("Analytics.RevenueByPeriod failed: %v", err)
	}
	if _, err := commerce.Analytics().ProductPerformance(q); err != nil {
		t.Fatalf("Analytics.ProductPerformance failed: %v", err)
	}
	if cm, err := commerce.Analytics().CustomerMetrics(q); err != nil || cm.TotalCustomers < 1 {
		t.Fatalf("Analytics.CustomerMetrics failed: %v, %+v", err, cm)
	}
	if _, err := commerce.Analytics().InventoryHealth(); err != nil {
		t.Fatalf("Analytics.InventoryHealth failed: %v", err)
	}
	thresh := "10"
	if _, err := commerce.Analytics().LowStockItems(&thresh); err != nil {
		t.Fatalf("Analytics.LowStockItems failed: %v", err)
	}
	if _, err := commerce.Analytics().InventoryMovement(q); err != nil {
		t.Fatalf("Analytics.InventoryMovement failed: %v", err)
	}
	if _, err := commerce.Analytics().OrderStatusBreakdown(q); err != nil {
		t.Fatalf("Analytics.OrderStatusBreakdown failed: %v", err)
	}
	if _, err := commerce.Analytics().FulfillmentMetrics(q); err != nil {
		t.Fatalf("Analytics.FulfillmentMetrics failed: %v", err)
	}
	if _, err := commerce.Analytics().ReturnMetrics(q); err != nil {
		t.Fatalf("Analytics.ReturnMetrics failed: %v", err)
	}
	if _, err := commerce.Analytics().DemandForecast(nil, 14); err != nil {
		t.Fatalf("Analytics.DemandForecast failed: %v", err)
	}
	if _, err := commerce.Analytics().RevenueForecast(3, "month"); err != nil {
		t.Fatalf("Analytics.RevenueForecast failed: %v", err)
	}
}
