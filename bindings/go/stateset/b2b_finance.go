package stateset

/*
#include <stdlib.h>

typedef void* StateSetHandle;

// Accounts Payable API (Exact-Decimal)
extern char* stateset_payables_create_bill(StateSetHandle handle, const char* input_json);
extern char* stateset_payables_get_bill(StateSetHandle handle, const char* id);
extern char* stateset_payables_get_bill_by_number(StateSetHandle handle, const char* number);
extern char* stateset_payables_update_bill(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_payables_list_bills(StateSetHandle handle, const char* filter_json);
extern int stateset_payables_delete_bill(StateSetHandle handle, const char* id);
extern char* stateset_payables_approve_bill(StateSetHandle handle, const char* id);
extern char* stateset_payables_approve_bill_as(StateSetHandle handle, const char* id, const char* actor, const char* override_reason);
extern char* stateset_payables_approve_bill_with_override(StateSetHandle handle, const char* id, const char* reason);
extern char* stateset_payables_cancel_bill(StateSetHandle handle, const char* id);
extern char* stateset_payables_dispute_bill(StateSetHandle handle, const char* id);
extern char* stateset_payables_resolve_bill_dispute(StateSetHandle handle, const char* id);
extern char* stateset_payables_get_bill_items(StateSetHandle handle, const char* bill_id);
extern char* stateset_payables_add_bill_item(StateSetHandle handle, const char* bill_id, const char* item_json);
extern int stateset_payables_remove_bill_item(StateSetHandle handle, const char* item_id);
extern char* stateset_payables_count_bills(StateSetHandle handle, const char* filter_json);
extern char* stateset_payables_get_overdue_bills(StateSetHandle handle);
extern char* stateset_payables_get_bills_due_soon(StateSetHandle handle, int days);
extern char* stateset_payables_three_way_match(StateSetHandle handle, const char* bill_id, const char* tolerance_percent);
extern char* stateset_payables_create_payment(StateSetHandle handle, const char* input_json);
extern char* stateset_payables_get_payment(StateSetHandle handle, const char* id);
extern char* stateset_payables_get_payment_by_number(StateSetHandle handle, const char* number);
extern char* stateset_payables_list_payments(StateSetHandle handle, const char* filter_json);
extern char* stateset_payables_void_payment(StateSetHandle handle, const char* id);
extern char* stateset_payables_clear_payment(StateSetHandle handle, const char* id);
extern char* stateset_payables_get_payment_allocations(StateSetHandle handle, const char* payment_id);
extern char* stateset_payables_get_payments_for_bill(StateSetHandle handle, const char* bill_id);
extern char* stateset_payables_count_payments(StateSetHandle handle, const char* filter_json);
extern char* stateset_payables_pay_bill(StateSetHandle handle, const char* bill_id, const char* input_json);
extern char* stateset_payables_create_payment_run(StateSetHandle handle, const char* input_json);
extern char* stateset_payables_get_payment_run(StateSetHandle handle, const char* id);
extern char* stateset_payables_list_payment_runs(StateSetHandle handle, const char* filter_json);
extern char* stateset_payables_approve_payment_run(StateSetHandle handle, const char* id, const char* approved_by);
extern char* stateset_payables_process_payment_run(StateSetHandle handle, const char* id);
extern char* stateset_payables_cancel_payment_run(StateSetHandle handle, const char* id);
extern char* stateset_payables_get_payment_run_bills(StateSetHandle handle, const char* run_id);
extern char* stateset_payables_get_aging_summary(StateSetHandle handle);
extern char* stateset_payables_get_supplier_summary(StateSetHandle handle, const char* supplier_id);
extern char* stateset_payables_get_total_outstanding(StateSetHandle handle);
extern char* stateset_payables_create_bills_batch(StateSetHandle handle, const char* inputs_json);
extern char* stateset_payables_get_bills_batch(StateSetHandle handle, const char* ids_json);

// Accounts Receivable API (Exact-Decimal)
extern char* stateset_receivables_get_aging_summary(StateSetHandle handle);
extern char* stateset_receivables_get_customer_aging(StateSetHandle handle, const char* customer_id);
extern char* stateset_receivables_get_aging_report(StateSetHandle handle, const char* filter_json);
extern char* stateset_receivables_log_collection_activity(StateSetHandle handle, const char* input_json);
extern char* stateset_receivables_list_collection_activities(StateSetHandle handle, const char* filter_json);
extern int stateset_receivables_update_collection_status(StateSetHandle handle, const char* invoice_id, const char* status);
extern char* stateset_receivables_get_invoices_due_for_dunning(StateSetHandle handle);
extern char* stateset_receivables_send_dunning_letter(StateSetHandle handle, const char* invoice_id, const char* letter_type, const char* sent_by);
extern char* stateset_receivables_create_write_off(StateSetHandle handle, const char* input_json);
extern char* stateset_receivables_get_write_off(StateSetHandle handle, const char* id);
extern char* stateset_receivables_list_write_offs(StateSetHandle handle, const char* filter_json);
extern char* stateset_receivables_reverse_write_off(StateSetHandle handle, const char* id);
extern char* stateset_receivables_create_credit_memo(StateSetHandle handle, const char* input_json);
extern char* stateset_receivables_get_credit_memo(StateSetHandle handle, const char* id);
extern char* stateset_receivables_get_credit_memo_by_number(StateSetHandle handle, const char* number);
extern char* stateset_receivables_list_credit_memos(StateSetHandle handle, const char* filter_json);
extern char* stateset_receivables_apply_credit_memo(StateSetHandle handle, const char* input_json);
extern char* stateset_receivables_void_credit_memo(StateSetHandle handle, const char* id);
extern char* stateset_receivables_get_unapplied_credits(StateSetHandle handle, const char* customer_id);
extern char* stateset_receivables_apply_payment_to_invoices(StateSetHandle handle, const char* input_json);
extern char* stateset_receivables_get_payment_applications(StateSetHandle handle, const char* payment_id);
extern int stateset_receivables_unapply_payment(StateSetHandle handle, const char* application_id);
extern char* stateset_receivables_get_customer_summary(StateSetHandle handle, const char* customer_id);
extern char* stateset_receivables_generate_statement(StateSetHandle handle, const char* request_json);
extern char* stateset_receivables_get_total_outstanding(StateSetHandle handle);
extern char* stateset_receivables_get_dso(StateSetHandle handle, int days);
extern char* stateset_receivables_get_average_days_to_pay(StateSetHandle handle, const char* customer_id);
extern char* stateset_receivables_get_customers_batch(StateSetHandle handle, const char* ids_json);

// B2B Companies API
extern int stateset_company_is_supported(StateSetHandle handle);
extern char* stateset_company_create(StateSetHandle handle, const char* input_json);
extern char* stateset_company_get(StateSetHandle handle, const char* id);
extern char* stateset_company_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_company_list(StateSetHandle handle, const char* filter_json);
extern int stateset_company_delete(StateSetHandle handle, const char* id);
extern char* stateset_company_list_addresses(StateSetHandle handle, const char* company_id);
extern char* stateset_company_list_price_overrides(StateSetHandle handle, const char* company_id);
extern char* stateset_company_create_contact(StateSetHandle handle, const char* input_json);
extern char* stateset_company_get_contact(StateSetHandle handle, const char* id);
extern char* stateset_company_list_contacts(StateSetHandle handle, const char* company_id);

// Fraud Detection & Risk API
extern int stateset_fraud_is_supported(StateSetHandle handle);
extern char* stateset_fraud_create_assessment(StateSetHandle handle, const char* input_json);
extern char* stateset_fraud_get_assessment(StateSetHandle handle, const char* order_id);
extern char* stateset_fraud_list_assessments(StateSetHandle handle, const char* filter_json);
extern char* stateset_fraud_review_assessment(StateSetHandle handle, const char* order_id, const char* decision, const char* reviewer, const char* notes);
extern char* stateset_fraud_create_rule(StateSetHandle handle, const char* input_json);
extern char* stateset_fraud_get_rule(StateSetHandle handle, const char* id);
extern char* stateset_fraud_update_rule(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_fraud_list_rules(StateSetHandle handle, const char* filter_json);
extern int stateset_fraud_delete_rule(StateSetHandle handle, const char* id);
extern char* stateset_fraud_get_active_rules(StateSetHandle handle);

// Revenue Recognition (ASC 606) API
extern int stateset_revrec_is_supported(StateSetHandle handle);
extern char* stateset_revrec_create_contract(StateSetHandle handle, const char* input_json);
extern char* stateset_revrec_get_contract(StateSetHandle handle, const char* id);
extern char* stateset_revrec_list_contracts(StateSetHandle handle, const char* filter_json);
extern char* stateset_revrec_update_contract(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_revrec_list_obligations(StateSetHandle handle, const char* contract_id);
extern char* stateset_revrec_generate_schedule(StateSetHandle handle, const char* obligation_id);
extern char* stateset_revrec_get_schedule(StateSetHandle handle, const char* obligation_id);
extern char* stateset_revrec_recognize_period(StateSetHandle handle, const char* obligation_id, const char* through_date);
*/
import "C"

import (
	"encoding/json"
	"unsafe"
)

// =============================================================================
// Accounts Payable Models & API (Exact-Decimal Money Strings)
// =============================================================================

// ApBill represents a supplier bill in Accounts Payable.
type ApBill struct {
	ID                  string  `json:"id"`
	BillNumber          string  `json:"bill_number"`
	SupplierID          string  `json:"supplier_id"`
	SupplierName        *string `json:"supplier_name,omitempty"`
	PurchaseOrderID     *string `json:"purchase_order_id,omitempty"`
	Status              string  `json:"status"`
	BillDate            string  `json:"bill_date"`
	DueDate             string  `json:"due_date"`
	PaymentTerms        *string `json:"payment_terms,omitempty"`
	Subtotal            string  `json:"subtotal"`
	TaxAmount           string  `json:"tax_amount"`
	ShippingAmount      string  `json:"shipping_amount"`
	DiscountAmount      string  `json:"discount_amount"`
	TotalAmount         string  `json:"total_amount"`
	AmountPaid          string  `json:"amount_paid"`
	AmountDue           string  `json:"amount_due"`
	Currency            string  `json:"currency"`
	ReferenceNumber     *string `json:"reference_number,omitempty"`
	Memo                *string `json:"memo,omitempty"`
	CreatedBy           *string `json:"created_by,omitempty"`
	ApprovedBy          *string `json:"approved_by,omitempty"`
	MatchOverrideReason *string `json:"match_override_reason,omitempty"`
	CreatedAt           string  `json:"created_at"`
	UpdatedAt           string  `json:"updated_at"`
}

// ApBillItem represents a single line item on an AP bill.
type ApBillItem struct {
	ID          string  `json:"id"`
	BillID      string  `json:"bill_id"`
	LineNumber  int32   `json:"line_number"`
	Description string  `json:"description"`
	AccountCode *string `json:"account_code,omitempty"`
	Quantity    string  `json:"quantity"`
	UnitPrice   string  `json:"unit_price"`
	Amount      string  `json:"amount"`
	TaxRate     *string `json:"tax_rate,omitempty"`
	TaxAmount   string  `json:"tax_amount"`
	PoLineID    *string `json:"po_line_id,omitempty"`
	CreatedAt   string  `json:"created_at"`
}

// CreateApBillItemInput defines a bill line item using exact decimal strings.
type CreateApBillItemInput struct {
	Description string `json:"description"`
	AccountCode string `json:"account_code,omitempty"`
	Quantity    string `json:"quantity"`
	UnitPrice   string `json:"unit_price"`
	TaxRate     string `json:"tax_rate,omitempty"`
	PoLineID    string `json:"po_line_id,omitempty"`
}

// CreateApBillInput defines parameters for creating a supplier bill.
type CreateApBillInput struct {
	CreatedBy       string                  `json:"created_by,omitempty"`
	BillNumber      string                  `json:"bill_number,omitempty"`
	SupplierID      string                  `json:"supplier_id"`
	PurchaseOrderID string                  `json:"purchase_order_id,omitempty"`
	BillDate        string                  `json:"bill_date,omitempty"`
	DueDate         string                  `json:"due_date"`
	PaymentTerms    string                  `json:"payment_terms,omitempty"`
	Currency        string                  `json:"currency,omitempty"`
	ReferenceNumber string                  `json:"reference_number,omitempty"`
	Memo            string                  `json:"memo,omitempty"`
	Items           []CreateApBillItemInput `json:"items"`
}

// UpdateApBillInput defines updatable fields on a supplier bill.
type UpdateApBillInput struct {
	DueDate         *string `json:"due_date,omitempty"`
	PaymentTerms    *string `json:"payment_terms,omitempty"`
	ReferenceNumber *string `json:"reference_number,omitempty"`
	Memo            *string `json:"memo,omitempty"`
}

// ApBillPayment represents an outgoing AP supplier payment.
type ApBillPayment struct {
	ID              string  `json:"id"`
	PaymentNumber   string  `json:"payment_number"`
	SupplierID      string  `json:"supplier_id"`
	PaymentDate     string  `json:"payment_date"`
	PaymentMethod   string  `json:"payment_method"`
	Amount          string  `json:"amount"`
	Currency        string  `json:"currency"`
	ReferenceNumber *string `json:"reference_number,omitempty"`
	BankAccount     *string `json:"bank_account,omitempty"`
	CheckNumber     *string `json:"check_number,omitempty"`
	Memo            *string `json:"memo,omitempty"`
	Status          string  `json:"status"`
	CreatedAt       string  `json:"created_at"`
	UpdatedAt       string  `json:"updated_at"`
}

// ApPaymentAllocation maps a supplier payment to a bill.
type ApPaymentAllocation struct {
	ID        string `json:"id"`
	PaymentID string `json:"payment_id"`
	BillID    string `json:"bill_id"`
	Amount    string `json:"amount"`
	CreatedAt string `json:"created_at"`
}

// ApPaymentAllocationInput specifies a bill allocation amount.
type ApPaymentAllocationInput struct {
	BillID string `json:"bill_id"`
	Amount string `json:"amount"`
}

// CreateApPaymentInput defines parameters for creating a supplier payment.
type CreateApPaymentInput struct {
	SupplierID      string                     `json:"supplier_id"`
	PaymentDate     string                     `json:"payment_date,omitempty"`
	PaymentMethod   string                     `json:"payment_method"`
	Amount          string                     `json:"amount"`
	Currency        string                     `json:"currency,omitempty"`
	ReferenceNumber string                     `json:"reference_number,omitempty"`
	BankAccount     string                     `json:"bank_account,omitempty"`
	CheckNumber     string                     `json:"check_number,omitempty"`
	Memo            string                     `json:"memo,omitempty"`
	Allocations     []ApPaymentAllocationInput `json:"allocations"`
}

// PayApBillInput defines parameters for paying a bill directly.
type PayApBillInput struct {
	Amount          string `json:"amount"`
	PaymentMethod   string `json:"payment_method"`
	ReferenceNumber string `json:"reference_number,omitempty"`
	Memo            string `json:"memo,omitempty"`
	PaymentDate     string `json:"payment_date,omitempty"`
}

// ApPaymentRun represents a scheduled batch AP disbursement run.
type ApPaymentRun struct {
	ID            string  `json:"id"`
	RunNumber     string  `json:"run_number"`
	Status        string  `json:"status"`
	PaymentDate   string  `json:"payment_date"`
	PaymentMethod string  `json:"payment_method"`
	Currency      *string `json:"currency,omitempty"`
	TotalAmount   string  `json:"total_amount"`
	PaymentCount  int32   `json:"payment_count"`
	Notes         *string `json:"notes,omitempty"`
	CreatedBy     *string `json:"created_by,omitempty"`
	ApprovedBy    *string `json:"approved_by,omitempty"`
	ApprovedAt    *string `json:"approved_at,omitempty"`
	ProcessedAt   *string `json:"processed_at,omitempty"`
	CreatedAt     string  `json:"created_at"`
	UpdatedAt     string  `json:"updated_at"`
}

// CreateApPaymentRunInput defines parameters for creating a payment run.
type CreateApPaymentRunInput struct {
	PaymentDate   string   `json:"payment_date"`
	PaymentMethod string   `json:"payment_method"`
	BillIDs       []string `json:"bill_ids"`
	Notes         string   `json:"notes,omitempty"`
	CreatedBy     string   `json:"created_by,omitempty"`
}

// ApAgingSummary holds exact-decimal AP aging buckets.
type ApAgingSummary struct {
	Current    string `json:"current"`
	Days1To30  string `json:"days_1_30"`
	Days31To60 string `json:"days_31_60"`
	Days61To90 string `json:"days_61_90"`
	DaysOver90 string `json:"days_over_90"`
	Total      string `json:"total"`
}

// SupplierApSummary summarizes outstanding AP balances for a supplier.
type SupplierApSummary struct {
	SupplierID       string  `json:"supplier_id"`
	SupplierName     *string `json:"supplier_name,omitempty"`
	TotalOutstanding string  `json:"total_outstanding"`
	TotalOverdue     string  `json:"total_overdue"`
	BillCount        int32   `json:"bill_count"`
}

// ThreeWayMatchLine reports PO vs Receipt vs Bill comparison for one line.
type ThreeWayMatchLine struct {
	PoLineID         *string  `json:"po_line_id,omitempty"`
	BillItemID       string   `json:"bill_item_id"`
	Description      string   `json:"description"`
	OrderedQuantity  *string  `json:"ordered_quantity,omitempty"`
	OrderedUnitCost  *string  `json:"ordered_unit_cost,omitempty"`
	ReceivedQuantity string   `json:"received_quantity"`
	BilledQuantity   string   `json:"billed_quantity"`
	BilledUnitCost   string   `json:"billed_unit_cost"`
	QuantityVariance string   `json:"quantity_variance"`
	PriceVariance    string   `json:"price_variance"`
	Matched          bool     `json:"matched"`
	Issues           []string `json:"issues"`
}

// ThreeWayMatchResult reports the overall three-way match outcome.
type ThreeWayMatchResult struct {
	MatchStatus      map[string]any      `json:"match_status"`
	TolerancePercent string              `json:"tolerance_percent"`
	Lines            []ThreeWayMatchLine `json:"lines"`
}

// ApBatchResult holds per-item outcomes from CreateBillsBatch.
type ApBatchResult struct {
	Succeeded      []ApBill         `json:"succeeded"`
	Failed         []map[string]any `json:"failed"`
	TotalAttempted int              `json:"total_attempted"`
	SuccessCount   int              `json:"success_count"`
	FailureCount   int              `json:"failure_count"`
}

// AccountsPayableAPI provides exact-decimal Accounts Payable operations.
type AccountsPayableAPI struct {
	commerce *Commerce
}

func (api *AccountsPayableAPI) CreateBill(input CreateApBillInput) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ApBill](C.stateset_payables_create_bill(api.commerce.handle, cJSON))
}

func (api *AccountsPayableAPI) GetBill(id string) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ApBill](C.stateset_payables_get_bill(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) GetBillByNumber(number string) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cNum := C.CString(number)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[ApBill](C.stateset_payables_get_bill_by_number(api.commerce.handle, cNum))
}

func (api *AccountsPayableAPI) UpdateBill(id string, input UpdateApBillInput) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ApBill](C.stateset_payables_update_bill(api.commerce.handle, cID, cJSON))
}

func (api *AccountsPayableAPI) ListBills(filter map[string]any) ([]ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[ApBill](C.stateset_payables_list_bills(api.commerce.handle, cFilter))
}

func (api *AccountsPayableAPI) DeleteBill(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_payables_delete_bill(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *AccountsPayableAPI) ApproveBill(id string) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ApBill](C.stateset_payables_approve_bill(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) ApproveBillAs(id string, actor string, overrideReason string) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cActor := C.CString(actor)
	defer C.free(unsafe.Pointer(cActor))
	cReason := C.CString(overrideReason)
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[ApBill](C.stateset_payables_approve_bill_as(api.commerce.handle, cID, cActor, cReason))
}

func (api *AccountsPayableAPI) ApproveBillWithOverride(id string, reason string) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[ApBill](C.stateset_payables_approve_bill_with_override(api.commerce.handle, cID, cReason))
}

func (api *AccountsPayableAPI) CancelBill(id string) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ApBill](C.stateset_payables_cancel_bill(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) DisputeBill(id string) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ApBill](C.stateset_payables_dispute_bill(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) ResolveBillDispute(id string) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ApBill](C.stateset_payables_resolve_bill_dispute(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) GetBillItems(billID string) ([]ApBillItem, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(billID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ApBillItem](C.stateset_payables_get_bill_items(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) AddBillItem(billID string, item CreateApBillItemInput) (*ApBillItem, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(item)
	if err != nil {
		return nil, err
	}
	cID := C.CString(billID)
	defer C.free(unsafe.Pointer(cID))
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ApBillItem](C.stateset_payables_add_bill_item(api.commerce.handle, cID, cJSON))
}

func (api *AccountsPayableAPI) RemoveBillItem(itemID string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(itemID)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_payables_remove_bill_item(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *AccountsPayableAPI) CountBills(filter map[string]any) (uint64, error) {
	if api.commerce.handle == nil {
		return 0, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return 0, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	val, err := parseStorefrontJSON[uint64](C.stateset_payables_count_bills(api.commerce.handle, cFilter))
	if err != nil {
		return 0, err
	}
	return *val, nil
}

func (api *AccountsPayableAPI) GetOverdueBills() ([]ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[ApBill](C.stateset_payables_get_overdue_bills(api.commerce.handle))
}

func (api *AccountsPayableAPI) GetBillsDueSoon(days int) ([]ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[ApBill](C.stateset_payables_get_bills_due_soon(api.commerce.handle, C.int(days)))
}

func (api *AccountsPayableAPI) ThreeWayMatch(billID string, tolerancePercent string) (*ThreeWayMatchResult, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(billID)
	defer C.free(unsafe.Pointer(cID))
	cTol := C.CString(tolerancePercent)
	defer C.free(unsafe.Pointer(cTol))
	return parseStorefrontJSON[ThreeWayMatchResult](C.stateset_payables_three_way_match(api.commerce.handle, cID, cTol))
}

func (api *AccountsPayableAPI) CreatePayment(input CreateApPaymentInput) (*ApBillPayment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ApBillPayment](C.stateset_payables_create_payment(api.commerce.handle, cJSON))
}

func (api *AccountsPayableAPI) GetPayment(id string) (*ApBillPayment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ApBillPayment](C.stateset_payables_get_payment(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) GetPaymentByNumber(number string) (*ApBillPayment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cNum := C.CString(number)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[ApBillPayment](C.stateset_payables_get_payment_by_number(api.commerce.handle, cNum))
}

func (api *AccountsPayableAPI) ListPayments(filter map[string]any) ([]ApBillPayment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[ApBillPayment](C.stateset_payables_list_payments(api.commerce.handle, cFilter))
}

func (api *AccountsPayableAPI) VoidPayment(id string) (*ApBillPayment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ApBillPayment](C.stateset_payables_void_payment(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) ClearPayment(id string) (*ApBillPayment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ApBillPayment](C.stateset_payables_clear_payment(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) GetPaymentAllocations(paymentID string) ([]ApPaymentAllocation, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(paymentID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ApPaymentAllocation](C.stateset_payables_get_payment_allocations(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) GetPaymentsForBill(billID string) ([]ApBillPayment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(billID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ApBillPayment](C.stateset_payables_get_payments_for_bill(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) CountPayments(filter map[string]any) (uint64, error) {
	if api.commerce.handle == nil {
		return 0, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return 0, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	val, err := parseStorefrontJSON[uint64](C.stateset_payables_count_payments(api.commerce.handle, cFilter))
	if err != nil {
		return 0, err
	}
	return *val, nil
}

func (api *AccountsPayableAPI) PayBill(billID string, input PayApBillInput) (*ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(billID)
	defer C.free(unsafe.Pointer(cID))
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ApBill](C.stateset_payables_pay_bill(api.commerce.handle, cID, cJSON))
}

func (api *AccountsPayableAPI) CreatePaymentRun(input CreateApPaymentRunInput) (*ApPaymentRun, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ApPaymentRun](C.stateset_payables_create_payment_run(api.commerce.handle, cJSON))
}

func (api *AccountsPayableAPI) GetPaymentRun(id string) (*ApPaymentRun, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ApPaymentRun](C.stateset_payables_get_payment_run(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) ListPaymentRuns(filter map[string]any) ([]ApPaymentRun, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[ApPaymentRun](C.stateset_payables_list_payment_runs(api.commerce.handle, cFilter))
}

func (api *AccountsPayableAPI) ApprovePaymentRun(id string, approvedBy string) (*ApPaymentRun, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cBy := C.CString(approvedBy)
	defer C.free(unsafe.Pointer(cBy))
	return parseStorefrontJSON[ApPaymentRun](C.stateset_payables_approve_payment_run(api.commerce.handle, cID, cBy))
}

func (api *AccountsPayableAPI) ProcessPaymentRun(id string) (*ApPaymentRun, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ApPaymentRun](C.stateset_payables_process_payment_run(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) CancelPaymentRun(id string) (*ApPaymentRun, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ApPaymentRun](C.stateset_payables_cancel_payment_run(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) GetPaymentRunBills(runID string) ([]ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(runID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ApBill](C.stateset_payables_get_payment_run_bills(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) GetAgingSummary() (*ApAgingSummary, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSON[ApAgingSummary](C.stateset_payables_get_aging_summary(api.commerce.handle))
}

func (api *AccountsPayableAPI) GetSupplierSummary(supplierID string) (*SupplierApSummary, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(supplierID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[SupplierApSummary](C.stateset_payables_get_supplier_summary(api.commerce.handle, cID))
}

func (api *AccountsPayableAPI) GetTotalOutstanding() (string, error) {
	if api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	val, err := parseStorefrontJSON[string](C.stateset_payables_get_total_outstanding(api.commerce.handle))
	if err != nil {
		return "", err
	}
	return *val, nil
}

func (api *AccountsPayableAPI) CreateBillsBatch(inputs []CreateApBillInput) (*ApBatchResult, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(inputs)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ApBatchResult](C.stateset_payables_create_bills_batch(api.commerce.handle, cJSON))
}

func (api *AccountsPayableAPI) GetBillsBatch(ids []string) ([]ApBill, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(ids)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[ApBill](C.stateset_payables_get_bills_batch(api.commerce.handle, cJSON))
}

// =============================================================================
// Accounts Receivable Models & API (Exact-Decimal Money Strings)
// =============================================================================

// ArAgingSummary holds exact-decimal AR aging buckets.
type ArAgingSummary struct {
	Current    string `json:"current"`
	Days1To30  string `json:"days_1_30"`
	Days31To60 string `json:"days_31_60"`
	Days61To90 string `json:"days_61_90"`
	DaysOver90 string `json:"days_over_90"`
	Total      string `json:"total"`
	AsOfDate   string `json:"as_of_date"`
}

// CustomerArAging holds exact-decimal AR aging buckets for one customer.
type CustomerArAging struct {
	CustomerID        string  `json:"customer_id"`
	CustomerName      *string `json:"customer_name,omitempty"`
	CustomerEmail     *string `json:"customer_email,omitempty"`
	Current           string  `json:"current"`
	Days1To30         string  `json:"days_1_30"`
	Days31To60        string  `json:"days_31_60"`
	Days61To90        string  `json:"days_61_90"`
	DaysOver90        string  `json:"days_over_90"`
	TotalOutstanding  string  `json:"total_outstanding"`
	InvoiceCount      int32   `json:"invoice_count"`
	OldestInvoiceDate *string `json:"oldest_invoice_date,omitempty"`
	LastPaymentDate   *string `json:"last_payment_date,omitempty"`
}

// CollectionActivity represents an AR collection or dunning touchpoint.
type CollectionActivity struct {
	ID                 string  `json:"id"`
	InvoiceID          string  `json:"invoice_id"`
	CustomerID         string  `json:"customer_id"`
	ActivityType       string  `json:"activity_type"`
	ActivityDate       string  `json:"activity_date"`
	DunningLetterType  *string `json:"dunning_letter_type,omitempty"`
	Notes              *string `json:"notes,omitempty"`
	ContactMethod      *string `json:"contact_method,omitempty"`
	ContactResult      *string `json:"contact_result,omitempty"`
	PromiseToPayDate   *string `json:"promise_to_pay_date,omitempty"`
	PromiseToPayAmount *string `json:"promise_to_pay_amount,omitempty"`
	PerformedBy        *string `json:"performed_by,omitempty"`
	CreatedAt          string  `json:"created_at"`
}

// CreateCollectionActivityInput defines parameters for logging a collection activity.
type CreateCollectionActivityInput struct {
	InvoiceID          string `json:"invoice_id"`
	ActivityType       string `json:"activity_type"`
	DunningLetterType  string `json:"dunning_letter_type,omitempty"`
	Notes              string `json:"notes,omitempty"`
	ContactMethod      string `json:"contact_method,omitempty"`
	ContactResult      string `json:"contact_result,omitempty"`
	PromiseToPayDate   string `json:"promise_to_pay_date,omitempty"`
	PromiseToPayAmount string `json:"promise_to_pay_amount,omitempty"`
	PerformedBy        string `json:"performed_by,omitempty"`
}

// ArWriteOff represents a bad-debt write-off record.
type ArWriteOff struct {
	ID               string  `json:"id"`
	WriteOffNumber   string  `json:"write_off_number"`
	InvoiceID        string  `json:"invoice_id"`
	CustomerID       string  `json:"customer_id"`
	Amount           string  `json:"amount"`
	Reason           string  `json:"reason"`
	Notes            *string `json:"notes,omitempty"`
	WriteOffDate     string  `json:"write_off_date"`
	ApprovedBy       *string `json:"approved_by,omitempty"`
	ApprovedAt       *string `json:"approved_at,omitempty"`
	ReversedAt       *string `json:"reversed_at,omitempty"`
	GlJournalEntryID *string `json:"gl_journal_entry_id,omitempty"`
	CreatedAt        string  `json:"created_at"`
}

// CreateWriteOffInput defines parameters for writing off an invoice balance.
type CreateWriteOffInput struct {
	InvoiceID  string `json:"invoice_id"`
	Amount     string `json:"amount"`
	Reason     string `json:"reason"`
	Notes      string `json:"notes,omitempty"`
	ApprovedBy string `json:"approved_by,omitempty"`
}

// ArCreditMemo represents a customer credit memo.
type ArCreditMemo struct {
	ID                string  `json:"id"`
	CreditMemoNumber  string  `json:"credit_memo_number"`
	CustomerID        string  `json:"customer_id"`
	OriginalInvoiceID *string `json:"original_invoice_id,omitempty"`
	Reason            string  `json:"reason"`
	Amount            string  `json:"amount"`
	AppliedAmount     string  `json:"applied_amount"`
	UnappliedAmount   string  `json:"unapplied_amount"`
	Status            string  `json:"status"`
	Notes             *string `json:"notes,omitempty"`
	IssueDate         string  `json:"issue_date"`
	GlJournalEntryID  *string `json:"gl_journal_entry_id,omitempty"`
	CreatedAt         string  `json:"created_at"`
	UpdatedAt         string  `json:"updated_at"`
}

// CreateCreditMemoInput defines parameters for issuing an AR credit memo.
type CreateCreditMemoInput struct {
	CustomerID        string `json:"customer_id"`
	OriginalInvoiceID string `json:"original_invoice_id,omitempty"`
	Reason            string `json:"reason"`
	Amount            string `json:"amount"`
	Notes             string `json:"notes,omitempty"`
}

// ApplyCreditMemoInput applies an AR credit memo to an invoice.
type ApplyCreditMemoInput struct {
	CreditMemoID string `json:"credit_memo_id"`
	InvoiceID    string `json:"invoice_id"`
	Amount       string `json:"amount"`
}

// ArPaymentApplication maps a customer payment to an invoice.
type ArPaymentApplication struct {
	ID            string `json:"id"`
	PaymentID     string `json:"payment_id"`
	InvoiceID     string `json:"invoice_id"`
	AppliedAmount string `json:"applied_amount"`
	AppliedDate   string `json:"applied_date"`
	CreatedAt     string `json:"created_at"`
}

// PaymentApplicationLineInput specifies one invoice allocation in ApplyPaymentToInvoices.
type PaymentApplicationLineInput struct {
	InvoiceID string `json:"invoice_id"`
	Amount    string `json:"amount"`
}

// ApplyPaymentToInvoicesInput allocates a payment across one or more invoices.
type ApplyPaymentToInvoicesInput struct {
	PaymentID    string                        `json:"payment_id"`
	Applications []PaymentApplicationLineInput `json:"applications"`
}

// CustomerArSummary summarizes a customer's AR standing.
type CustomerArSummary struct {
	CustomerID        string  `json:"customer_id"`
	CustomerName      *string `json:"customer_name,omitempty"`
	TotalOutstanding  string  `json:"total_outstanding"`
	TotalOverdue      string  `json:"total_overdue"`
	CreditLimit       *string `json:"credit_limit,omitempty"`
	AvailableCredit   *string `json:"available_credit,omitempty"`
	UnappliedCredits  string  `json:"unapplied_credits"`
	UnappliedPayments string  `json:"unapplied_payments"`
	AverageDaysToPay  *int32  `json:"average_days_to_pay,omitempty"`
	OldestOpenInvoice *string `json:"oldest_open_invoice,omitempty"`
	LastActivityDate  *string `json:"last_activity_date,omitempty"`
	CollectionStatus  string  `json:"collection_status"`
}

// StatementLineItem represents one line in a customer statement.
type StatementLineItem struct {
	Date            string  `json:"date"`
	TransactionType string  `json:"transaction_type"`
	ReferenceNumber string  `json:"reference_number"`
	Description     string  `json:"description"`
	Debit           *string `json:"debit,omitempty"`
	Credit          *string `json:"credit,omitempty"`
	Balance         string  `json:"balance"`
}

// CustomerStatement represents a periodic AR statement for a customer.
type CustomerStatement struct {
	Currency       string              `json:"currency"`
	CustomerID     string              `json:"customer_id"`
	CustomerName   string              `json:"customer_name"`
	CustomerEmail  *string             `json:"customer_email,omitempty"`
	BillingAddress *string             `json:"billing_address,omitempty"`
	StatementDate  string              `json:"statement_date"`
	PeriodStart    string              `json:"period_start"`
	PeriodEnd      string              `json:"period_end"`
	OpeningBalance string              `json:"opening_balance"`
	TotalInvoices  string              `json:"total_invoices"`
	TotalPayments  string              `json:"total_payments"`
	TotalCredits   string              `json:"total_credits"`
	ClosingBalance string              `json:"closing_balance"`
	Aging          CustomerArAging     `json:"aging"`
	LineItems      []StatementLineItem `json:"line_items"`
}

// GenerateStatementInput defines parameters for generating a customer statement.
type GenerateStatementInput struct {
	Currency            string `json:"currency,omitempty"`
	CustomerID          string `json:"customer_id"`
	PeriodStart         string `json:"period_start,omitempty"`
	PeriodEnd           string `json:"period_end,omitempty"`
	IncludePaidInvoices *bool  `json:"include_paid_invoices,omitempty"`
}

// AccountsReceivableAPI provides exact-decimal Accounts Receivable operations.
type AccountsReceivableAPI struct {
	commerce *Commerce
}

func (api *AccountsReceivableAPI) GetAgingSummary() (*ArAgingSummary, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSON[ArAgingSummary](C.stateset_receivables_get_aging_summary(api.commerce.handle))
}

func (api *AccountsReceivableAPI) GetCustomerAging(customerID string) (*CustomerArAging, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CustomerArAging](C.stateset_receivables_get_customer_aging(api.commerce.handle, cID))
}

func (api *AccountsReceivableAPI) GetAgingReport(filter map[string]any) ([]CustomerArAging, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[CustomerArAging](C.stateset_receivables_get_aging_report(api.commerce.handle, cFilter))
}

func (api *AccountsReceivableAPI) LogCollectionActivity(input CreateCollectionActivityInput) (*CollectionActivity, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CollectionActivity](C.stateset_receivables_log_collection_activity(api.commerce.handle, cJSON))
}

func (api *AccountsReceivableAPI) ListCollectionActivities(filter map[string]any) ([]CollectionActivity, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[CollectionActivity](C.stateset_receivables_list_collection_activities(api.commerce.handle, cFilter))
}

func (api *AccountsReceivableAPI) UpdateCollectionStatus(invoiceID string, status string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(invoiceID)
	defer C.free(unsafe.Pointer(cID))
	cStatus := C.CString(status)
	defer C.free(unsafe.Pointer(cStatus))
	if C.stateset_receivables_update_collection_status(api.commerce.handle, cID, cStatus) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *AccountsReceivableAPI) GetInvoicesDueForDunning() ([]map[string]any, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[map[string]any](C.stateset_receivables_get_invoices_due_for_dunning(api.commerce.handle))
}

func (api *AccountsReceivableAPI) SendDunningLetter(invoiceID string, letterType string, sentBy string) (*CollectionActivity, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(invoiceID)
	defer C.free(unsafe.Pointer(cID))
	cType := C.CString(letterType)
	defer C.free(unsafe.Pointer(cType))
	cBy := C.CString(sentBy)
	defer C.free(unsafe.Pointer(cBy))
	return parseStorefrontJSON[CollectionActivity](C.stateset_receivables_send_dunning_letter(api.commerce.handle, cID, cType, cBy))
}

func (api *AccountsReceivableAPI) CreateWriteOff(input CreateWriteOffInput) (*ArWriteOff, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ArWriteOff](C.stateset_receivables_create_write_off(api.commerce.handle, cJSON))
}

func (api *AccountsReceivableAPI) GetWriteOff(id string) (*ArWriteOff, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ArWriteOff](C.stateset_receivables_get_write_off(api.commerce.handle, cID))
}

func (api *AccountsReceivableAPI) ListWriteOffs(filter map[string]any) ([]ArWriteOff, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[ArWriteOff](C.stateset_receivables_list_write_offs(api.commerce.handle, cFilter))
}

func (api *AccountsReceivableAPI) ReverseWriteOff(id string) (*ArWriteOff, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ArWriteOff](C.stateset_receivables_reverse_write_off(api.commerce.handle, cID))
}

func (api *AccountsReceivableAPI) CreateCreditMemo(input CreateCreditMemoInput) (*ArCreditMemo, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ArCreditMemo](C.stateset_receivables_create_credit_memo(api.commerce.handle, cJSON))
}

func (api *AccountsReceivableAPI) GetCreditMemo(id string) (*ArCreditMemo, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ArCreditMemo](C.stateset_receivables_get_credit_memo(api.commerce.handle, cID))
}

func (api *AccountsReceivableAPI) GetCreditMemoByNumber(number string) (*ArCreditMemo, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cNum := C.CString(number)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[ArCreditMemo](C.stateset_receivables_get_credit_memo_by_number(api.commerce.handle, cNum))
}

func (api *AccountsReceivableAPI) ListCreditMemos(filter map[string]any) ([]ArCreditMemo, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[ArCreditMemo](C.stateset_receivables_list_credit_memos(api.commerce.handle, cFilter))
}

func (api *AccountsReceivableAPI) ApplyCreditMemo(input ApplyCreditMemoInput) (*ArCreditMemo, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ArCreditMemo](C.stateset_receivables_apply_credit_memo(api.commerce.handle, cJSON))
}

func (api *AccountsReceivableAPI) VoidCreditMemo(id string) (*ArCreditMemo, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ArCreditMemo](C.stateset_receivables_void_credit_memo(api.commerce.handle, cID))
}

func (api *AccountsReceivableAPI) GetUnappliedCredits(customerID string) ([]ArCreditMemo, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ArCreditMemo](C.stateset_receivables_get_unapplied_credits(api.commerce.handle, cID))
}

func (api *AccountsReceivableAPI) ApplyPaymentToInvoices(input ApplyPaymentToInvoicesInput) ([]ArPaymentApplication, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[ArPaymentApplication](C.stateset_receivables_apply_payment_to_invoices(api.commerce.handle, cJSON))
}

func (api *AccountsReceivableAPI) GetPaymentApplications(paymentID string) ([]ArPaymentApplication, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(paymentID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ArPaymentApplication](C.stateset_receivables_get_payment_applications(api.commerce.handle, cID))
}

func (api *AccountsReceivableAPI) UnapplyPayment(applicationID string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(applicationID)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_receivables_unapply_payment(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *AccountsReceivableAPI) GetCustomerSummary(customerID string) (*CustomerArSummary, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CustomerArSummary](C.stateset_receivables_get_customer_summary(api.commerce.handle, cID))
}

func (api *AccountsReceivableAPI) GenerateStatement(request GenerateStatementInput) (*CustomerStatement, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(request)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CustomerStatement](C.stateset_receivables_generate_statement(api.commerce.handle, cJSON))
}

func (api *AccountsReceivableAPI) GetTotalOutstanding() (string, error) {
	if api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	val, err := parseStorefrontJSON[string](C.stateset_receivables_get_total_outstanding(api.commerce.handle))
	if err != nil {
		return "", err
	}
	return *val, nil
}

func (api *AccountsReceivableAPI) GetDso(days int) (string, error) {
	if api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	val, err := parseStorefrontJSON[string](C.stateset_receivables_get_dso(api.commerce.handle, C.int(days)))
	if err != nil {
		return "", err
	}
	return *val, nil
}

func (api *AccountsReceivableAPI) GetAverageDaysToPay(customerID string) (*int32, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[int32](C.stateset_receivables_get_average_days_to_pay(api.commerce.handle, cID))
}

func (api *AccountsReceivableAPI) GetCustomersBatch(ids []string) ([]CustomerArSummary, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(ids)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CustomerArSummary](C.stateset_receivables_get_customers_batch(api.commerce.handle, cJSON))
}

// =============================================================================
// B2B Companies & Contacts Models & API
// =============================================================================

// Company represents a B2B customer account.
type Company struct {
	ID               string         `json:"id"`
	Name             string         `json:"name"`
	Reference        *string        `json:"reference,omitempty"`
	Email            *string        `json:"email,omitempty"`
	Phone            *string        `json:"phone,omitempty"`
	Currency         string         `json:"currency"`
	PaymentTermsDays *int32         `json:"payment_terms_days,omitempty"`
	Status           string         `json:"status"`
	Tags             []string       `json:"tags"`
	Metadata         map[string]any `json:"metadata,omitempty"`
	CreatedAt        string         `json:"created_at"`
	UpdatedAt        string         `json:"updated_at"`
}

// CreateCompanyInput defines parameters for creating a B2B company.
type CreateCompanyInput struct {
	Name             string         `json:"name"`
	Reference        string         `json:"reference,omitempty"`
	Email            string         `json:"email,omitempty"`
	Phone            string         `json:"phone,omitempty"`
	Currency         string         `json:"currency,omitempty"`
	PaymentTermsDays *int32         `json:"payment_terms_days,omitempty"`
	Tags             []string       `json:"tags,omitempty"`
	Metadata         map[string]any `json:"metadata,omitempty"`
}

// UpdateCompanyInput defines fields that can be updated on a B2B company.
type UpdateCompanyInput struct {
	Name             *string        `json:"name,omitempty"`
	Reference        *string        `json:"reference,omitempty"`
	Email            *string        `json:"email,omitempty"`
	Phone            *string        `json:"phone,omitempty"`
	Currency         *string        `json:"currency,omitempty"`
	PaymentTermsDays *int32         `json:"payment_terms_days,omitempty"`
	Status           *string        `json:"status,omitempty"`
	Tags             []string       `json:"tags,omitempty"`
	Metadata         map[string]any `json:"metadata,omitempty"`
}

// CompanyShippingAddress represents a shipping address on a B2B company.
type CompanyShippingAddress struct {
	ID         string  `json:"id"`
	CompanyID  string  `json:"company_id"`
	Label      *string `json:"label,omitempty"`
	Name       *string `json:"name,omitempty"`
	Line1      string  `json:"line1"`
	Line2      *string `json:"line2,omitempty"`
	City       string  `json:"city"`
	Region     *string `json:"region,omitempty"`
	PostalCode *string `json:"postal_code,omitempty"`
	Country    string  `json:"country"`
	IsDefault  bool    `json:"is_default"`
	CreatedAt  string  `json:"created_at"`
	UpdatedAt  string  `json:"updated_at"`
}

// CompanyPriceOverride represents a B2B contract price override for a product.
type CompanyPriceOverride struct {
	CompanyID string `json:"company_id"`
	ProductID string `json:"product_id"`
	Price     string `json:"price"`
	Currency  string `json:"currency"`
	CreatedAt string `json:"created_at"`
	UpdatedAt string `json:"updated_at"`
}

// CompanyContact represents a contact person associated with one or more companies.
type CompanyContact struct {
	ID            string   `json:"id"`
	FirstName     string   `json:"first_name"`
	LastName      *string  `json:"last_name,omitempty"`
	Email         *string  `json:"email,omitempty"`
	Phone         *string  `json:"phone,omitempty"`
	Title         *string  `json:"title,omitempty"`
	CompanyIDs    []string `json:"company_ids"`
	PortalEnabled bool     `json:"portal_enabled"`
	IsActive      bool     `json:"is_active"`
	CreatedAt     string   `json:"created_at"`
	UpdatedAt     string   `json:"updated_at"`
}

// CreateContactInput defines parameters for creating a B2B company contact.
type CreateContactInput struct {
	FirstName  string   `json:"first_name"`
	LastName   string   `json:"last_name,omitempty"`
	Email      string   `json:"email,omitempty"`
	Phone      string   `json:"phone,omitempty"`
	Title      string   `json:"title,omitempty"`
	CompanyIDs []string `json:"company_ids"`
}

// CompaniesAPI provides B2B company and contact operations.
type CompaniesAPI struct {
	commerce *Commerce
}

func (api *CompaniesAPI) IsSupported() (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	res := C.stateset_company_is_supported(api.commerce.handle)
	if res < 0 {
		return false, lastKernelError()
	}
	return res == 1, nil
}

func (api *CompaniesAPI) Create(input CreateCompanyInput) (*Company, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Company](C.stateset_company_create(api.commerce.handle, cJSON))
}

func (api *CompaniesAPI) Get(id string) (*Company, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Company](C.stateset_company_get(api.commerce.handle, cID))
}

func (api *CompaniesAPI) Update(id string, input UpdateCompanyInput) (*Company, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Company](C.stateset_company_update(api.commerce.handle, cID, cJSON))
}

func (api *CompaniesAPI) List(filter map[string]any) ([]Company, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[Company](C.stateset_company_list(api.commerce.handle, cFilter))
}

func (api *CompaniesAPI) Delete(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_company_delete(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *CompaniesAPI) ListAddresses(companyID string) ([]CompanyShippingAddress, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(companyID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[CompanyShippingAddress](C.stateset_company_list_addresses(api.commerce.handle, cID))
}

func (api *CompaniesAPI) ListPriceOverrides(companyID string) ([]CompanyPriceOverride, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(companyID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[CompanyPriceOverride](C.stateset_company_list_price_overrides(api.commerce.handle, cID))
}

func (api *CompaniesAPI) CreateContact(input CreateContactInput) (*CompanyContact, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CompanyContact](C.stateset_company_create_contact(api.commerce.handle, cJSON))
}

func (api *CompaniesAPI) GetContact(id string) (*CompanyContact, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CompanyContact](C.stateset_company_get_contact(api.commerce.handle, cID))
}

func (api *CompaniesAPI) ListContacts(companyID string) ([]CompanyContact, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(companyID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[CompanyContact](C.stateset_company_list_contacts(api.commerce.handle, cID))
}

// =============================================================================
// Fraud Detection & Risk Models & API
// =============================================================================

// FraudSignal represents a single risk signal detected on an order.
type FraudSignal struct {
	OrderID    string  `json:"order_id"`
	SignalType string  `json:"signal_type"`
	Score      float64 `json:"score"`
	Details    string  `json:"details"`
	DetectedAt string  `json:"detected_at"`
}

// FraudAssessment represents the aggregate risk assessment for an order.
type FraudAssessment struct {
	OrderID     string        `json:"order_id"`
	RiskScore   float64       `json:"risk_score"`
	Signals     []FraudSignal `json:"signals"`
	Decision    string        `json:"decision"`
	ReviewedBy  *string       `json:"reviewed_by,omitempty"`
	ReviewNotes *string       `json:"review_notes,omitempty"`
	CreatedAt   string        `json:"created_at"`
	UpdatedAt   string        `json:"updated_at"`
}

// CreateFraudSignalInput defines a signal when submitting a fraud assessment.
type CreateFraudSignalInput struct {
	SignalType string  `json:"signal_type"`
	Score      float64 `json:"score"`
	Details    string  `json:"details"`
}

// CreateFraudAssessmentInput defines parameters for assessing order fraud risk.
type CreateFraudAssessmentInput struct {
	OrderID string                   `json:"order_id"`
	Signals []CreateFraudSignalInput `json:"signals"`
}

// FraudRule represents a configurable fraud evaluation rule.
type FraudRule struct {
	ID          string  `json:"id"`
	Name        string  `json:"name"`
	Description *string `json:"description,omitempty"`
	SignalType  string  `json:"signal_type"`
	Threshold   float64 `json:"threshold"`
	Action      string  `json:"action"`
	Enabled     bool    `json:"enabled"`
	CreatedAt   string  `json:"created_at"`
	UpdatedAt   string  `json:"updated_at"`
}

// CreateFraudRuleInput defines parameters for creating a fraud detection rule.
type CreateFraudRuleInput struct {
	Name        string  `json:"name"`
	Description string  `json:"description,omitempty"`
	SignalType  string  `json:"signal_type"`
	Threshold   float64 `json:"threshold"`
	Action      string  `json:"action"`
}

// UpdateFraudRuleInput defines fields that can be updated on a fraud rule.
type UpdateFraudRuleInput struct {
	Name        *string  `json:"name,omitempty"`
	Description *string  `json:"description,omitempty"`
	Threshold   *float64 `json:"threshold,omitempty"`
	Action      *string  `json:"action,omitempty"`
	Enabled     *bool    `json:"enabled,omitempty"`
}

// FraudAPI provides order fraud assessment and rule management operations.
type FraudAPI struct {
	commerce *Commerce
}

func (api *FraudAPI) IsSupported() (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	res := C.stateset_fraud_is_supported(api.commerce.handle)
	if res < 0 {
		return false, lastKernelError()
	}
	return res == 1, nil
}

func (api *FraudAPI) CreateAssessment(input CreateFraudAssessmentInput) (*FraudAssessment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[FraudAssessment](C.stateset_fraud_create_assessment(api.commerce.handle, cJSON))
}

func (api *FraudAPI) GetAssessment(orderID string) (*FraudAssessment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[FraudAssessment](C.stateset_fraud_get_assessment(api.commerce.handle, cID))
}

func (api *FraudAPI) ListAssessments(filter map[string]any) ([]FraudAssessment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[FraudAssessment](C.stateset_fraud_list_assessments(api.commerce.handle, cFilter))
}

func (api *FraudAPI) ReviewAssessment(orderID string, decision string, reviewer string, notes string) (*FraudAssessment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	cDecision := C.CString(decision)
	defer C.free(unsafe.Pointer(cDecision))
	cReviewer := C.CString(reviewer)
	defer C.free(unsafe.Pointer(cReviewer))
	cNotes := C.CString(notes)
	defer C.free(unsafe.Pointer(cNotes))
	return parseStorefrontJSON[FraudAssessment](C.stateset_fraud_review_assessment(api.commerce.handle, cID, cDecision, cReviewer, cNotes))
}

func (api *FraudAPI) CreateRule(input CreateFraudRuleInput) (*FraudRule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[FraudRule](C.stateset_fraud_create_rule(api.commerce.handle, cJSON))
}

func (api *FraudAPI) GetRule(id string) (*FraudRule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[FraudRule](C.stateset_fraud_get_rule(api.commerce.handle, cID))
}

func (api *FraudAPI) UpdateRule(id string, input UpdateFraudRuleInput) (*FraudRule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[FraudRule](C.stateset_fraud_update_rule(api.commerce.handle, cID, cJSON))
}

func (api *FraudAPI) ListRules(filter map[string]any) ([]FraudRule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[FraudRule](C.stateset_fraud_list_rules(api.commerce.handle, cFilter))
}

func (api *FraudAPI) DeleteRule(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_fraud_delete_rule(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *FraudAPI) GetActiveRules() ([]FraudRule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[FraudRule](C.stateset_fraud_get_active_rules(api.commerce.handle))
}

// =============================================================================
// Revenue Recognition (ASC 606) Models & API (Exact-Decimal Money Strings)
// =============================================================================

// RecognitionMethodSpec configures ASC 606 recognition timing.
// Method must be "point_in_time", "ratable_over_time" (requires Start and End), or "milestone".
type RecognitionMethodSpec struct {
	Method string `json:"method"`
	Start  string `json:"start,omitempty"`
	End    string `json:"end,omitempty"`
}

// PerformanceObligation represents a distinct promise under a revenue contract.
type PerformanceObligation struct {
	ID                     string                `json:"id"`
	ContractID             string                `json:"contract_id"`
	Description            string                `json:"description"`
	StandaloneSellingPrice *string               `json:"standalone_selling_price,omitempty"`
	AllocatedAmount        string                `json:"allocated_amount"`
	RecognitionMethod      RecognitionMethodSpec `json:"recognition_method"`
	RecognizedAmount       string                `json:"recognized_amount"`
	CreatedAt              string                `json:"created_at"`
	UpdatedAt              string                `json:"updated_at"`
}

// RevenueContract represents an ASC 606 revenue contract.
type RevenueContract struct {
	ID               string                  `json:"id"`
	ContractNumber   string                  `json:"contract_number"`
	CustomerID       string                  `json:"customer_id"`
	OrderID          *string                 `json:"order_id,omitempty"`
	InvoiceID        *string                 `json:"invoice_id,omitempty"`
	TransactionPrice string                  `json:"transaction_price"`
	Currency         string                  `json:"currency"`
	Status           string                  `json:"status"`
	EffectiveDate    string                  `json:"effective_date"`
	Obligations      []PerformanceObligation `json:"obligations"`
	CreatedAt        string                  `json:"created_at"`
	UpdatedAt        string                  `json:"updated_at"`
}

// CreatePerformanceObligationInput defines an obligation when creating a contract.
type CreatePerformanceObligationInput struct {
	Description            string                `json:"description"`
	StandaloneSellingPrice string                `json:"standalone_selling_price,omitempty"`
	AllocatedAmount        string                `json:"allocated_amount"`
	RecognitionMethod      RecognitionMethodSpec `json:"recognition_method"`
}

// CreateRevenueContractInput defines parameters for creating an ASC 606 contract.
type CreateRevenueContractInput struct {
	ContractNumber   string                             `json:"contract_number,omitempty"`
	CustomerID       string                             `json:"customer_id"`
	OrderID          string                             `json:"order_id,omitempty"`
	InvoiceID        string                             `json:"invoice_id,omitempty"`
	TransactionPrice string                             `json:"transaction_price"`
	Currency         string                             `json:"currency,omitempty"`
	EffectiveDate    string                             `json:"effective_date"`
	Obligations      []CreatePerformanceObligationInput `json:"obligations"`
}

// UpdateRevenueContractInput defines updatable fields on a revenue contract.
type UpdateRevenueContractInput struct {
	OrderID       *string `json:"order_id,omitempty"`
	InvoiceID     *string `json:"invoice_id,omitempty"`
	Status        *string `json:"status,omitempty"`
	EffectiveDate *string `json:"effective_date,omitempty"`
}

// RevenueScheduleEntry represents one monthly period on a recognition schedule.
type RevenueScheduleEntry struct {
	Period      uint32 `json:"period"`
	PeriodStart string `json:"period_start"`
	Amount      string `json:"amount"`
	Status      string `json:"status"`
}

// RevenueSchedule represents the persisted ASC 606 schedule for an obligation.
type RevenueSchedule struct {
	ObligationID string                 `json:"obligation_id"`
	Method       RecognitionMethodSpec  `json:"method"`
	Entries      []RevenueScheduleEntry `json:"entries"`
	TotalAmount  string                 `json:"total_amount"`
}

// RevenueRecognitionAPI provides exact-decimal ASC 606 revenue recognition operations.
type RevenueRecognitionAPI struct {
	commerce *Commerce
}

func (api *RevenueRecognitionAPI) IsSupported() (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	res := C.stateset_revrec_is_supported(api.commerce.handle)
	if res < 0 {
		return false, lastKernelError()
	}
	return res == 1, nil
}

func (api *RevenueRecognitionAPI) CreateContract(input CreateRevenueContractInput) (*RevenueContract, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[RevenueContract](C.stateset_revrec_create_contract(api.commerce.handle, cJSON))
}

func (api *RevenueRecognitionAPI) GetContract(id string) (*RevenueContract, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[RevenueContract](C.stateset_revrec_get_contract(api.commerce.handle, cID))
}

func (api *RevenueRecognitionAPI) ListContracts(filter map[string]any) ([]RevenueContract, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[RevenueContract](C.stateset_revrec_list_contracts(api.commerce.handle, cFilter))
}

func (api *RevenueRecognitionAPI) UpdateContract(id string, input UpdateRevenueContractInput) (*RevenueContract, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[RevenueContract](C.stateset_revrec_update_contract(api.commerce.handle, cID, cJSON))
}

func (api *RevenueRecognitionAPI) ListObligations(contractID string) ([]PerformanceObligation, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(contractID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[PerformanceObligation](C.stateset_revrec_list_obligations(api.commerce.handle, cID))
}

func (api *RevenueRecognitionAPI) GenerateSchedule(obligationID string) (*RevenueSchedule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(obligationID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[RevenueSchedule](C.stateset_revrec_generate_schedule(api.commerce.handle, cID))
}

func (api *RevenueRecognitionAPI) GetSchedule(obligationID string) (*RevenueSchedule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(obligationID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[RevenueSchedule](C.stateset_revrec_get_schedule(api.commerce.handle, cID))
}

func (api *RevenueRecognitionAPI) RecognizePeriod(obligationID string, throughDate string) (*RevenueSchedule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(obligationID)
	defer C.free(unsafe.Pointer(cID))
	cDate := C.CString(throughDate)
	defer C.free(unsafe.Pointer(cDate))
	return parseStorefrontJSON[RevenueSchedule](C.stateset_revrec_recognize_period(api.commerce.handle, cID, cDate))
}
