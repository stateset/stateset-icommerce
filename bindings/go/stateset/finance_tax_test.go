package stateset

import (
	"testing"
)

func TestGeneralLedgerLifecycleExactDecimal(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer c.Close()

	gl := c.GeneralLedger()

	// Create Cash & Sales Revenue accounts and a throwaway account to update/delete
	isPosting := true
	cash, err := gl.CreateAccount(CreateGlAccountInput{
		AccountNumber:  "1000",
		Name:           "Operating Cash",
		AccountType:    "asset",
		AccountSubType: "cash",
		IsPosting:      &isPosting,
		Currency:       "USD",
	})
	if err != nil {
		t.Fatalf("CreateAccount(cash) failed: %v", err)
	}
	rev, err := gl.CreateAccount(CreateGlAccountInput{
		AccountNumber:  "4000",
		Name:           "Product Sales Revenue",
		AccountType:    "revenue",
		AccountSubType: "sales_revenue",
		IsPosting:      &isPosting,
		Currency:       "USD",
	})
	if err != nil {
		t.Fatalf("CreateAccount(rev) failed: %v", err)
	}
	temp, err := gl.CreateAccount(CreateGlAccountInput{
		AccountNumber: "9990",
		Name:          "Temp Expense",
		AccountType:   "expense",
		IsPosting:     &isPosting,
		Currency:      "USD",
	})
	if err != nil {
		t.Fatalf("CreateAccount(temp) failed: %v", err)
	}

	renamed := "Temp Renamed"
	updatedTemp, err := gl.UpdateAccount(temp.ID, UpdateGlAccountInput{Name: &renamed})
	if err != nil || updatedTemp.Name != renamed {
		t.Fatalf("UpdateAccount failed: %+v, err=%v", updatedTemp, err)
	}
	if err := gl.DeleteAccount(temp.ID); err != nil {
		t.Fatalf("DeleteAccount failed: %v", err)
	}

	byNum, err := gl.GetAccountByNumber("1000")
	if err != nil || byNum == nil || byNum.ID != cash.ID {
		t.Fatalf("GetAccountByNumber failed: %+v, err=%v", byNum, err)
	}

	accounts, err := gl.ListAccounts(nil)
	if err != nil || len(accounts) < 2 {
		t.Fatalf("ListAccounts failed: len=%d err=%v", len(accounts), err)
	}

	// Create and open an accounting period
	period, err := gl.CreatePeriod(CreateGlPeriodInput{
		PeriodName:   "2026-06",
		FiscalYear:   2026,
		PeriodNumber: 6,
		StartDate:    "2026-06-01",
		EndDate:      "2026-06-30",
	})
	if err != nil {
		t.Fatalf("CreatePeriod failed: %v", err)
	}
	period, err = gl.OpenPeriod(period.ID)
	if err != nil || period.Status != "open" {
		t.Fatalf("OpenPeriod failed: %+v, err=%v", period, err)
	}

	// Create and post a balanced exact-decimal journal entry ($123.45)
	entry, err := gl.CreateJournalEntry(CreateJournalEntryInput{
		EntryDate:   "2026-06-15",
		EntryType:   "standard",
		Description: "Exact-decimal cash sale",
		Lines: []CreateJournalEntryLineInput{
			{AccountID: cash.ID, DebitAmount: "123.45", Description: "Cash in"},
			{AccountID: rev.ID, CreditAmount: "123.45", Description: "Sales revenue"},
		},
	})
	if err != nil {
		t.Fatalf("CreateJournalEntry failed: %v", err)
	}
	if !entry.IsBalanced {
		t.Fatalf("expected balanced journal entry")
	}

	posted, err := gl.PostJournalEntry(entry.ID, "cfo@company.com")
	if err != nil || posted.Status != "posted" {
		t.Fatalf("PostJournalEntry failed: %+v, err=%v", posted, err)
	}

	lines, err := gl.GetJournalEntryLines(posted.ID)
	if err != nil || len(lines) != 2 {
		t.Fatalf("GetJournalEntryLines failed: len=%d err=%v", len(lines), err)
	}

	tb, err := gl.GetTrialBalance("2026-06-30")
	if err != nil {
		t.Fatalf("GetTrialBalance failed: %v", err)
	}
	if !tb.IsBalanced || tb.TotalDebits != "123.45" || tb.TotalCredits != "123.45" {
		t.Fatalf("unexpected trial balance: %+v", tb)
	}

	is, err := gl.GetIncomeStatement("2026-06-01", "2026-06-30")
	if err != nil {
		t.Fatalf("GetIncomeStatement failed: %v", err)
	}
	if is.TotalRevenue != "123.45" || is.NetIncome != "123.45" {
		t.Fatalf("unexpected income statement: %+v", is)
	}

	// Reverse the posted entry and verify period close/reopen/close/lock lifecycle
	revEntry, err := gl.ReverseJournalEntry(posted.ID, "2026-06-20")
	if err != nil || revEntry.ID == "" {
		t.Fatalf("ReverseJournalEntry failed: %+v, err=%v", revEntry, err)
	}
	closed, err := gl.ClosePeriod(period.ID, "cfo@company.com")
	if err != nil || closed.Status != "closed" {
		t.Fatalf("ClosePeriod failed: %+v, err=%v", closed, err)
	}
	reopened, err := gl.ReopenPeriod(period.ID)
	if err != nil || reopened.Status != "open" {
		t.Fatalf("ReopenPeriod failed: %+v, err=%v", reopened, err)
	}
	if _, err := gl.ClosePeriod(period.ID, "cfo@company.com"); err != nil {
		t.Fatalf("second ClosePeriod failed: %v", err)
	}
	locked, err := gl.LockPeriod(period.ID, "cfo@company.com")
	if err != nil || locked.Status != "locked" {
		t.Fatalf("LockPeriod failed: %+v, err=%v", locked, err)
	}
}

func TestTaxEngineLifecycleExactDecimal(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer c.Close()

	tax := c.Tax()
	customer, err := c.Customers().Create("exempt-go@example.com", "Ada", "Lovelace", "")
	if err != nil {
		t.Fatalf("Customers().Create failed: %v", err)
	}

	jur, err := tax.CreateJurisdiction(CreateTaxJurisdictionInput{
		Name:        "Test State",
		Code:        "ZZ-TX",
		Level:       "state",
		CountryCode: "ZZ",
		StateCode:   "TX",
	})
	if err != nil {
		t.Fatalf("CreateJurisdiction failed: %v", err)
	}

	rate, err := tax.CreateRate(CreateTaxRateInput{
		JurisdictionID:  jur.ID,
		TaxType:         "sales_tax",
		ProductCategory: "standard",
		Rate:            "0.0825",
		Name:            "State Sales Tax",
		Priority:        1,
		EffectiveFrom:   "2026-01-01",
	})
	if err != nil {
		t.Fatalf("CreateRate failed: %v", err)
	}
	if rate.Rate != "0.0825" {
		t.Fatalf("expected exact rate 0.0825, got %s", rate.Rate)
	}

	addr := TaxAddress{Country: "ZZ", State: "TX", PostalCode: "78701"}
	calc, err := tax.Calculate(TaxCalculationRequest{
		LineItems: []TaxLineItemInput{
			{ID: "line-1", Quantity: "1", UnitPrice: "100.00", TaxCategory: "standard"},
		},
		ShippingAddress: addr,
		Currency:        "USD",
		TransactionDate: "2026-06-15",
	})
	if err != nil {
		t.Fatalf("Tax.Calculate failed: %v", err)
	}
	if calc.TotalTax != "8.25" || calc.Total != "108.25" {
		t.Fatalf("expected 8.25 tax / 108.25 total, got tax=%s total=%s", calc.TotalTax, calc.Total)
	}

	// Create & verify exemption; verified exemption must zero out tax
	ex, err := tax.CreateExemption(CreateTaxExemptionInput{
		CustomerID:        customer.ID,
		ExemptionType:     "resale",
		CertificateNumber: "RESALE-GO-1",
		JurisdictionIDs:   []string{jur.ID},
		ExemptCategories:  []string{"standard"},
		EffectiveFrom:     "2026-01-01",
	})
	if err != nil {
		t.Fatalf("CreateExemption failed: %v", err)
	}
	if ex.Verified {
		t.Fatalf("expected new exemption to start unverified")
	}

	verifiedEx, err := tax.VerifyExemption(ex.ID, true)
	if err != nil || !verifiedEx.Verified {
		t.Fatalf("VerifyExemption failed: %+v, err=%v", verifiedEx, err)
	}
	isExempt, err := tax.CustomerIsExempt(customer.ID)
	if err != nil || !isExempt {
		t.Fatalf("CustomerIsExempt failed: exempt=%v err=%v", isExempt, err)
	}

	exemptCalc, err := tax.Calculate(TaxCalculationRequest{
		LineItems: []TaxLineItemInput{
			{ID: "line-1", Quantity: "1", UnitPrice: "100.00", TaxCategory: "standard"},
		},
		ShippingAddress: addr,
		CustomerID:      customer.ID,
		Currency:        "USD",
		TransactionDate: "2026-06-15",
	})
	if err != nil {
		t.Fatalf("Tax.Calculate(exempt) failed: %v", err)
	}
	if !exemptCalc.ExemptionsApplied || exemptCalc.TotalTax != "0.00" && exemptCalc.TotalTax != "0" {
		t.Fatalf("expected zero tax with verified exemption, got %+v", exemptCalc)
	}

	// Settings toggle
	if _, err := tax.SetEnabled(false); err != nil {
		t.Fatalf("SetEnabled(false) failed: %v", err)
	}
	enabled, err := tax.IsEnabled()
	if err != nil || enabled {
		t.Fatalf("expected tax disabled, got enabled=%v err=%v", enabled, err)
	}
}

func TestLoyaltyAndRewardsLifecycle(t *testing.T) {
	c, err := New(":memory:")
	if err != nil {
		t.Fatalf("New(:memory:) failed: %v", err)
	}
	defer c.Close()

	loyalty := c.Loyalty()
	customer, err := c.Customers().Create("loyal-go@example.com", "Grace", "Hopper", "")
	if err != nil {
		t.Fatalf("Customers().Create failed: %v", err)
	}

	prog, err := loyalty.CreateProgram(CreateLoyaltyProgramInput{
		Name:            "VIP Rewards",
		Description:     "Earn 10 points per dollar",
		PointsPerDollar: 10,
	})
	if err != nil {
		t.Fatalf("CreateProgram failed: %v", err)
	}

	acct, err := loyalty.Enroll(customer.ID, prog.ID)
	if err != nil {
		t.Fatalf("Enroll failed: %v", err)
	}
	if acct.PointsBalance != 0 {
		t.Fatalf("expected 0 starting points, got %d", acct.PointsBalance)
	}

	if _, err := loyalty.AdjustPoints(AdjustPointsInput{
		AccountID:       acct.ID,
		Points:          1000,
		TransactionType: "earn",
		ReferenceID:     "ORD-GO-1",
	}); err != nil {
		t.Fatalf("AdjustPoints(earn) failed: %v", err)
	}
	if _, err := loyalty.AdjustPoints(AdjustPointsInput{
		AccountID:       acct.ID,
		Points:          -250,
		TransactionType: "redeem",
		ReferenceID:     "RWD-GO-1",
	}); err != nil {
		t.Fatalf("AdjustPoints(redeem) failed: %v", err)
	}

	refreshed, err := loyalty.GetAccountByCustomer(customer.ID, prog.ID)
	if err != nil || refreshed == nil || refreshed.PointsBalance != 750 || refreshed.LifetimePoints != 1000 {
		t.Fatalf("unexpected account state after adjustments: %+v, err=%v", refreshed, err)
	}

	txs, err := loyalty.GetTransactions(acct.ID, 10)
	if err != nil || len(txs) != 2 {
		t.Fatalf("expected 2 loyalty transactions, got len=%d err=%v", len(txs), err)
	}

	reward, err := loyalty.CreateReward(CreateRewardInput{
		ProgramID:  prog.ID,
		Name:       "$15 Off Voucher",
		PointsCost: 500,
		RewardType: "discount",
		Value:      "15.00",
	})
	if err != nil {
		t.Fatalf("CreateReward failed: %v", err)
	}
	if reward.Value == nil || *reward.Value != "15.00" {
		t.Fatalf("expected exact-decimal reward value 15.00, got %+v", reward.Value)
	}
	if err := loyalty.DeleteReward(reward.ID); err != nil {
		t.Fatalf("DeleteReward failed: %v", err)
	}
	deleted, err := loyalty.GetReward(reward.ID)
	if err != nil || deleted != nil {
		t.Fatalf("expected deleted reward to return nil, got %+v err=%v", deleted, err)
	}
}
