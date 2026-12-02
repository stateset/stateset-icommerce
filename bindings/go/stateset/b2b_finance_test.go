package stateset

import (
	"testing"
)

func TestAccountsPayableAndReceivableExactDecimal(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("New failed: %v", err)
	}
	defer commerce.Close()

	// Create supplier and bill with exact decimal line items
	supplier, err := commerce.Suppliers().Create("Acme Supply Co", "ap@acme.example", "+1-555-0100")
	if err != nil {
		t.Fatalf("Suppliers.Create failed: %v", err)
	}

	bill, err := commerce.AccountsPayable().CreateBill(CreateApBillInput{
		SupplierID:   supplier.ID,
		DueDate:      "2026-12-31T00:00:00Z",
		PaymentTerms: "Net 30",
		Currency:     "USD",
		CreatedBy:    "ap_clerk",
		Items: []CreateApBillItemInput{
			{Description: "Raw stock", Quantity: "1", UnitPrice: "100.10"},
			{Description: "Freight", Quantity: "1", UnitPrice: "49.90"},
		},
	})
	if err != nil {
		t.Fatalf("AccountsPayable.CreateBill failed: %v", err)
	}
	if bill.TotalAmount != "150.00" && bill.TotalAmount != "150" {
		t.Fatalf("expected exact bill total 150.00, got %s", bill.TotalAmount)
	}

	fetched, err := commerce.AccountsPayable().GetBill(bill.ID)
	if err != nil || fetched == nil || fetched.ID != bill.ID {
		t.Fatalf("GetBill failed: bill=%+v err=%v", fetched, err)
	}
	byNum, err := commerce.AccountsPayable().GetBillByNumber(bill.BillNumber)
	if err != nil || byNum == nil || byNum.ID != bill.ID {
		t.Fatalf("GetBillByNumber failed: bill=%+v err=%v", byNum, err)
	}

	// Add then remove an extra line while draft
	extra, err := commerce.AccountsPayable().AddBillItem(bill.ID, CreateApBillItemInput{
		Description: "Handling",
		Quantity:    "1",
		UnitPrice:   "10.00",
	})
	if err != nil {
		t.Fatalf("AddBillItem failed: %v", err)
	}
	items, err := commerce.AccountsPayable().GetBillItems(bill.ID)
	if err != nil || len(items) != 3 {
		t.Fatalf("expected 3 bill items, got %d err=%v", len(items), err)
	}
	if err := commerce.AccountsPayable().RemoveBillItem(extra.ID); err != nil {
		t.Fatalf("RemoveBillItem failed: %v", err)
	}

	terms := "Net 45"
	updated, err := commerce.AccountsPayable().UpdateBill(bill.ID, UpdateApBillInput{PaymentTerms: &terms})
	if err != nil || updated.PaymentTerms == nil || *updated.PaymentTerms != "Net 45" {
		t.Fatalf("UpdateBill failed: bill=%+v err=%v", updated, err)
	}

	count, err := commerce.AccountsPayable().CountBills(map[string]any{"supplier_id": supplier.ID})
	if err != nil || count != 1 {
		t.Fatalf("expected 1 bill count, got %d err=%v", count, err)
	}
	listed, err := commerce.AccountsPayable().ListBills(map[string]any{"supplier_id": supplier.ID})
	if err != nil || len(listed) != 1 {
		t.Fatalf("expected 1 listed bill, got %d err=%v", len(listed), err)
	}

	// Approve by a distinct approver (SoD), run three-way match, partial pay, then batch payment run
	approved, err := commerce.AccountsPayable().ApproveBillAs(bill.ID, "ap_manager", "")
	if err != nil || approved.Status != "approved" {
		t.Fatalf("ApproveBillAs failed: bill=%+v err=%v", approved, err)
	}
	matchRes, err := commerce.AccountsPayable().ThreeWayMatch(bill.ID, "5")
	if err != nil || matchRes == nil {
		t.Fatalf("ThreeWayMatch failed: res=%+v err=%v", matchRes, err)
	}
	partialPaid, err := commerce.AccountsPayable().PayBill(bill.ID, PayApBillInput{
		Amount:        "50.00",
		PaymentMethod: "ach",
	})
	if err != nil || partialPaid.Status != "partially_paid" {
		t.Fatalf("PayBill failed: bill=%+v err=%v", partialPaid, err)
	}

	run, err := commerce.AccountsPayable().CreatePaymentRun(CreateApPaymentRunInput{
		PaymentDate:   "2026-12-20T00:00:00Z",
		PaymentMethod: "ach",
		BillIDs:       []string{bill.ID},
		CreatedBy:     "ap_clerk",
	})
	if err != nil {
		t.Fatalf("CreatePaymentRun failed: %v", err)
	}
	runBills, err := commerce.AccountsPayable().GetPaymentRunBills(run.ID)
	if err != nil || len(runBills) != 1 {
		t.Fatalf("GetPaymentRunBills failed: count=%d err=%v", len(runBills), err)
	}
	if _, err := commerce.AccountsPayable().ApprovePaymentRun(run.ID, "cfo"); err != nil {
		t.Fatalf("ApprovePaymentRun failed: %v", err)
	}
	processed, err := commerce.AccountsPayable().ProcessPaymentRun(run.ID)
	if err != nil || processed.Status != "completed" {
		t.Fatalf("ProcessPaymentRun failed: run=%+v err=%v", processed, err)
	}

	if _, err := commerce.AccountsPayable().GetAgingSummary(); err != nil {
		t.Fatalf("AP GetAgingSummary failed: %v", err)
	}
	if _, err := commerce.AccountsPayable().GetTotalOutstanding(); err != nil {
		t.Fatalf("AP GetTotalOutstanding failed: %v", err)
	}

	// Accounts Receivable lifecycle
	customer, err := commerce.Customers().Create("ar-buyer@example.com", "Ada", "Lovelace", "")
	if err != nil {
		t.Fatalf("Customers.Create failed: %v", err)
	}
	inv, err := commerce.Invoices().Create(customer.ID, []InvoiceItem{
		{Description: "Annual License", Quantity: "1", UnitPrice: "500.00"},
	}, "ar-buyer@example.com")
	if err != nil {
		t.Fatalf("Invoices.Create failed: %v", err)
	}
	if _, err := commerce.Invoices().Send(inv.ID); err != nil {
		t.Fatalf("Invoices.Send failed: %v", err)
	}

	arAging, err := commerce.AccountsReceivable().GetAgingSummary()
	if err != nil || arAging == nil {
		t.Fatalf("AR GetAgingSummary failed: %v", err)
	}
	custAging, err := commerce.AccountsReceivable().GetCustomerAging(customer.ID)
	if err != nil || custAging == nil {
		t.Fatalf("AR GetCustomerAging failed: aging=%+v err=%v", custAging, err)
	}
	if _, err := commerce.AccountsReceivable().GetAgingReport(nil); err != nil {
		t.Fatalf("AR GetAgingReport failed: %v", err)
	}

	activity, err := commerce.AccountsReceivable().LogCollectionActivity(CreateCollectionActivityInput{
		InvoiceID:    inv.ID,
		ActivityType: "phone_call",
		Notes:        "Confirmed receipt of invoice",
		PerformedBy:  "ar_specialist",
	})
	if err != nil || activity.InvoiceID != inv.ID {
		t.Fatalf("LogCollectionActivity failed: %+v err=%v", activity, err)
	}
	activities, err := commerce.AccountsReceivable().ListCollectionActivities(map[string]any{"invoice_id": inv.ID})
	if err != nil || len(activities) != 1 {
		t.Fatalf("ListCollectionActivities failed: count=%d err=%v", len(activities), err)
	}
	if err := commerce.AccountsReceivable().UpdateCollectionStatus(inv.ID, "reminder_1_sent"); err != nil {
		t.Fatalf("UpdateCollectionStatus failed: %v", err)
	}
	if _, err := commerce.AccountsReceivable().SendDunningLetter(inv.ID, "reminder_1", "ar_bot"); err != nil {
		t.Fatalf("SendDunningLetter failed: %v", err)
	}

	cm, err := commerce.AccountsReceivable().CreateCreditMemo(CreateCreditMemoInput{
		CustomerID:        customer.ID,
		OriginalInvoiceID: inv.ID,
		Reason:            "pricing_error",
		Amount:            "25.00",
	})
	if err != nil {
		t.Fatalf("CreateCreditMemo failed: %v", err)
	}
	if _, err := commerce.AccountsReceivable().GetCreditMemoByNumber(cm.CreditMemoNumber); err != nil {
		t.Fatalf("GetCreditMemoByNumber failed: %v", err)
	}
	unapplied, err := commerce.AccountsReceivable().GetUnappliedCredits(customer.ID)
	if err != nil || len(unapplied) != 1 {
		t.Fatalf("GetUnappliedCredits failed: count=%d err=%v", len(unapplied), err)
	}
	appliedCm, err := commerce.AccountsReceivable().ApplyCreditMemo(ApplyCreditMemoInput{
		CreditMemoID: cm.ID,
		InvoiceID:    inv.ID,
		Amount:       "25.00",
	})
	if err != nil || appliedCm.Status != "fully_applied" {
		t.Fatalf("ApplyCreditMemo failed: cm=%+v err=%v", appliedCm, err)
	}

	wo, err := commerce.AccountsReceivable().CreateWriteOff(CreateWriteOffInput{
		InvoiceID:  inv.ID,
		Amount:     "10.00",
		Reason:     "small_balance",
		ApprovedBy: "controller",
	})
	if err != nil {
		t.Fatalf("CreateWriteOff failed: %v", err)
	}
	reversed, err := commerce.AccountsReceivable().ReverseWriteOff(wo.ID)
	if err != nil || reversed.ReversedAt == nil {
		t.Fatalf("ReverseWriteOff failed: wo=%+v err=%v", reversed, err)
	}

	stmt, err := commerce.AccountsReceivable().GenerateStatement(GenerateStatementInput{
		CustomerID: customer.ID,
	})
	if err != nil || stmt.CustomerID != customer.ID {
		t.Fatalf("GenerateStatement failed: stmt=%+v err=%v", stmt, err)
	}
	if _, err := commerce.AccountsReceivable().GetTotalOutstanding(); err != nil {
		t.Fatalf("AR GetTotalOutstanding failed: %v", err)
	}
	if _, err := commerce.AccountsReceivable().GetDso(30); err != nil {
		t.Fatalf("AR GetDso failed: %v", err)
	}
}

func TestCompaniesAndFraudLifecycle(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("New failed: %v", err)
	}
	defer commerce.Close()

	// B2B Companies & Contacts
	supported, err := commerce.Companies().IsSupported()
	if err != nil || !supported {
		t.Fatalf("Companies.IsSupported expected true, got %v err=%v", supported, err)
	}
	terms := int32(30)
	company, err := commerce.Companies().Create(CreateCompanyInput{
		Name:             "Northwind Industrial",
		Reference:        "NW-001",
		Email:            "purchasing@northwind.example",
		Currency:         "USD",
		PaymentTermsDays: &terms,
		Tags:             []string{"enterprise", "net30"},
	})
	if err != nil || company.Name != "Northwind Industrial" {
		t.Fatalf("Companies.Create failed: company=%+v err=%v", company, err)
	}
	newName := "Northwind Global"
	updated, err := commerce.Companies().Update(company.ID, UpdateCompanyInput{Name: &newName})
	if err != nil || updated.Name != newName {
		t.Fatalf("Companies.Update failed: company=%+v err=%v", updated, err)
	}
	companies, err := commerce.Companies().List(map[string]any{"search": "Northwind"})
	if err != nil || len(companies) != 1 {
		t.Fatalf("Companies.List failed: count=%d err=%v", len(companies), err)
	}
	if _, err := commerce.Companies().ListAddresses(company.ID); err != nil {
		t.Fatalf("Companies.ListAddresses failed: %v", err)
	}
	if _, err := commerce.Companies().ListPriceOverrides(company.ID); err != nil {
		t.Fatalf("Companies.ListPriceOverrides failed: %v", err)
	}

	contact, err := commerce.Companies().CreateContact(CreateContactInput{
		FirstName:  "Grace",
		LastName:   "Hopper",
		Email:      "grace@northwind.example",
		Title:      "VP Procurement",
		CompanyIDs: []string{company.ID},
	})
	if err != nil || contact.FirstName != "Grace" {
		t.Fatalf("Companies.CreateContact failed: contact=%+v err=%v", contact, err)
	}
	gotContact, err := commerce.Companies().GetContact(contact.ID)
	if err != nil || gotContact == nil || gotContact.ID != contact.ID {
		t.Fatalf("Companies.GetContact failed: contact=%+v err=%v", gotContact, err)
	}
	contacts, err := commerce.Companies().ListContacts(company.ID)
	if err != nil || len(contacts) != 1 {
		t.Fatalf("Companies.ListContacts failed: count=%d err=%v", len(contacts), err)
	}
	if err := commerce.Companies().Delete(company.ID); err != nil {
		t.Fatalf("Companies.Delete failed: %v", err)
	}
	deletedCompany, err := commerce.Companies().Get(company.ID)
	if err != nil || deletedCompany != nil {
		t.Fatalf("expected nil after company delete, got %+v err=%v", deletedCompany, err)
	}

	// Fraud Detection & Risk Rules
	fraudSupported, err := commerce.Fraud().IsSupported()
	if err != nil || !fraudSupported {
		t.Fatalf("Fraud.IsSupported expected true, got %v err=%v", fraudSupported, err)
	}
	rule, err := commerce.Fraud().CreateRule(CreateFraudRuleInput{
		Name:        "High velocity spike",
		Description: "Flag suspicious rapid ordering",
		SignalType:  "velocity_spike",
		Threshold:   0.70,
		Action:      "review",
	})
	if err != nil {
		t.Fatalf("Fraud.CreateRule failed: %v", err)
	}
	activeRules, err := commerce.Fraud().GetActiveRules()
	if err != nil || len(activeRules) == 0 {
		t.Fatalf("Fraud.GetActiveRules failed: count=%d err=%v", len(activeRules), err)
	}
	newThreshold := 0.75
	updatedRule, err := commerce.Fraud().UpdateRule(rule.ID, UpdateFraudRuleInput{Threshold: &newThreshold})
	if err != nil || updatedRule.Threshold != 0.75 {
		t.Fatalf("Fraud.UpdateRule failed: rule=%+v err=%v", updatedRule, err)
	}

	customer, err := commerce.Customers().Create("risk@example.com", "Alan", "Turing", "")
	if err != nil {
		t.Fatalf("Customers.Create failed: %v", err)
	}
	prod, err := commerce.Products().Create("High Value Item", "RISK-SKU-1", 999.99, "Risk test item")
	if err != nil {
		t.Fatalf("Products.Create failed: %v", err)
	}
	if _, err := commerce.Products().Publish(prod.ID); err != nil {
		t.Fatalf("Products.Publish failed: %v", err)
	}
	if _, err := commerce.Inventory().CreateItem("RISK-SKU-1", "High Value Item", 10); err != nil {
		t.Fatalf("Inventory.CreateItem failed: %v", err)
	}
	cart, err := commerce.Carts().Create(customer.ID, "USD")
	if err != nil {
		t.Fatalf("Carts.Create failed: %v", err)
	}
	if _, err := commerce.Carts().AddLineItem(cart.ID, AddCartItemInput{
		ProductID: prod.ID,
		SKU:       "RISK-SKU-1",
		Name:      "High Value Item",
		Quantity:  1,
		UnitPrice: "999.99",
	}); err != nil {
		t.Fatalf("Carts.AddLineItem failed: %v", err)
	}
	if _, err := commerce.Carts().SetShippingAddress(cart.ID, CartAddress{
		FirstName:  "Alan",
		LastName:   "Turing",
		Line1:      "10 Enigma Way",
		City:       "Austin",
		State:      strPtr("TX"),
		PostalCode: "78701",
		Country:    "US",
	}); err != nil {
		t.Fatalf("Carts.SetShippingAddress failed: %v", err)
	}
	checkout, err := commerce.Carts().Complete(cart.ID)
	if err != nil {
		t.Fatalf("Carts.Complete failed: %v", err)
	}

	assessment, err := commerce.Fraud().CreateAssessment(CreateFraudAssessmentInput{
		OrderID: checkout.OrderID,
		Signals: []CreateFraudSignalInput{
			{SignalType: "velocity_spike", Score: 0.85, Details: "5 orders in 60 seconds"},
		},
	})
	if err != nil || assessment.Decision != "review" {
		t.Fatalf("expected fraud decision review, got %+v err=%v", assessment, err)
	}
	fetchedAssessment, err := commerce.Fraud().GetAssessment(checkout.OrderID)
	if err != nil || fetchedAssessment == nil || fetchedAssessment.OrderID != checkout.OrderID {
		t.Fatalf("Fraud.GetAssessment failed: %+v err=%v", fetchedAssessment, err)
	}
	listedAssessments, err := commerce.Fraud().ListAssessments(map[string]any{"decision": "review"})
	if err != nil || len(listedAssessments) == 0 {
		t.Fatalf("Fraud.ListAssessments failed: count=%d err=%v", len(listedAssessments), err)
	}
	reviewed, err := commerce.Fraud().ReviewAssessment(checkout.OrderID, "accept", "risk_analyst", "Verified via phone")
	if err != nil || reviewed.Decision != "accept" {
		t.Fatalf("Fraud.ReviewAssessment failed: %+v err=%v", reviewed, err)
	}
	if err := commerce.Fraud().DeleteRule(rule.ID); err != nil {
		t.Fatalf("Fraud.DeleteRule failed: %v", err)
	}
}

func TestRevenueRecognitionASC606Lifecycle(t *testing.T) {
	commerce, err := New(":memory:")
	if err != nil {
		t.Fatalf("New failed: %v", err)
	}
	defer commerce.Close()

	supported, err := commerce.RevenueRecognition().IsSupported()
	if err != nil || !supported {
		t.Fatalf("RevenueRecognition.IsSupported expected true, got %v err=%v", supported, err)
	}

	customer, err := commerce.Customers().Create("revrec@example.com", "Katherine", "Johnson", "")
	if err != nil {
		t.Fatalf("Customers.Create failed: %v", err)
	}

	contract, err := commerce.RevenueRecognition().CreateContract(CreateRevenueContractInput{
		CustomerID:       customer.ID,
		TransactionPrice: "1000.00",
		Currency:         "USD",
		EffectiveDate:    "2026-01-01",
		Obligations: []CreatePerformanceObligationInput{
			{
				Description:     "12-month SaaS subscription",
				AllocatedAmount: "1000.00",
				RecognitionMethod: RecognitionMethodSpec{
					Method: "ratable_over_time",
					Start:  "2026-01-01",
					End:    "2026-12-31",
				},
			},
		},
	})
	if err != nil {
		t.Fatalf("CreateContract failed: %v", err)
	}
	if len(contract.Obligations) != 1 {
		t.Fatalf("expected 1 obligation, got %d", len(contract.Obligations))
	}

	activeStatus := "active"
	activated, err := commerce.RevenueRecognition().UpdateContract(contract.ID, UpdateRevenueContractInput{
		Status: &activeStatus,
	})
	if err != nil || activated.Status != "active" {
		t.Fatalf("UpdateContract failed: contract=%+v err=%v", activated, err)
	}

	obligationID := contract.Obligations[0].ID
	schedule, err := commerce.RevenueRecognition().GenerateSchedule(obligationID)
	if err != nil {
		t.Fatalf("GenerateSchedule failed: %v", err)
	}
	if len(schedule.Entries) != 12 {
		t.Fatalf("expected 12 monthly periods, got %d", len(schedule.Entries))
	}
	// Exact penny plug check: 1000.00 / 12 = 83.33 * 11 + 83.37 = 1000.00
	if schedule.Entries[0].Amount != "83.33" || schedule.Entries[11].Amount != "83.37" {
		t.Fatalf("unexpected exact ratable amounts: first=%s last=%s", schedule.Entries[0].Amount, schedule.Entries[11].Amount)
	}

	fetchedSchedule, err := commerce.RevenueRecognition().GetSchedule(obligationID)
	if err != nil || fetchedSchedule == nil || len(fetchedSchedule.Entries) != 12 {
		t.Fatalf("GetSchedule failed: sched=%+v err=%v", fetchedSchedule, err)
	}

	recognized, err := commerce.RevenueRecognition().RecognizePeriod(obligationID, "2026-03-31")
	if err != nil {
		t.Fatalf("RecognizePeriod failed: %v", err)
	}
	recognizedCount := 0
	for _, entry := range recognized.Entries {
		if entry.Status == "recognized" {
			recognizedCount++
		}
	}
	if recognizedCount != 3 {
		t.Fatalf("expected 3 recognized periods through 2026-03-31, got %d", recognizedCount)
	}

	listed, err := commerce.RevenueRecognition().ListContracts(map[string]any{"customer_id": customer.ID})
	if err != nil || len(listed) != 1 {
		t.Fatalf("ListContracts failed: count=%d err=%v", len(listed), err)
	}
}
