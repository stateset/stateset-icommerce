package stateset

/*
#include <stdlib.h>

typedef void* StateSetHandle;

// B2B Credit Management API (Exact-Decimal)
extern char* stateset_b2b_credit_create_account(StateSetHandle handle, const char* input_json);
extern char* stateset_b2b_credit_get_account(StateSetHandle handle, const char* id);
extern char* stateset_b2b_credit_get_account_by_customer(StateSetHandle handle, const char* customer_id);
extern char* stateset_b2b_credit_update_account(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_b2b_credit_list_accounts(StateSetHandle handle, const char* filter_json);
extern char* stateset_b2b_credit_adjust_limit(StateSetHandle handle, const char* customer_id, const char* new_limit, const char* reason);
extern char* stateset_b2b_credit_suspend_account(StateSetHandle handle, const char* customer_id, const char* reason);
extern char* stateset_b2b_credit_reactivate_account(StateSetHandle handle, const char* customer_id);
extern char* stateset_b2b_credit_check(StateSetHandle handle, const char* customer_id, const char* order_amount);
extern char* stateset_b2b_credit_reserve(StateSetHandle handle, const char* customer_id, const char* order_id, const char* amount);
extern char* stateset_b2b_credit_release_reservation(StateSetHandle handle, const char* customer_id, const char* order_id);
extern char* stateset_b2b_credit_charge(StateSetHandle handle, const char* customer_id, const char* order_id, const char* amount);
extern char* stateset_b2b_credit_place_hold(StateSetHandle handle, const char* input_json);
extern char* stateset_b2b_credit_get_hold(StateSetHandle handle, const char* id);
extern char* stateset_b2b_credit_list_holds(StateSetHandle handle, const char* filter_json);
extern char* stateset_b2b_credit_release_hold(StateSetHandle handle, const char* input_json);
extern char* stateset_b2b_credit_get_active_holds(StateSetHandle handle, const char* customer_id);
extern char* stateset_b2b_credit_get_holds_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_b2b_credit_submit_application(StateSetHandle handle, const char* input_json);
extern char* stateset_b2b_credit_get_application(StateSetHandle handle, const char* id);
extern char* stateset_b2b_credit_list_applications(StateSetHandle handle, const char* filter_json);
extern char* stateset_b2b_credit_review_application(StateSetHandle handle, const char* input_json);
extern char* stateset_b2b_credit_withdraw_application(StateSetHandle handle, const char* id);
extern char* stateset_b2b_credit_record_transaction(StateSetHandle handle, const char* input_json);
extern char* stateset_b2b_credit_list_transactions(StateSetHandle handle, const char* filter_json);
extern char* stateset_b2b_credit_apply_payment(StateSetHandle handle, const char* customer_id, const char* amount, const char* reference_id);
extern char* stateset_b2b_credit_get_customer_summary(StateSetHandle handle, const char* customer_id);
extern char* stateset_b2b_credit_get_aging_report(StateSetHandle handle);
extern char* stateset_b2b_credit_get_over_limit_customers(StateSetHandle handle);

// Fixed Assets API (Exact-Decimal)
extern int stateset_asset_is_supported(StateSetHandle handle);
extern char* stateset_asset_create(StateSetHandle handle, const char* input_json);
extern char* stateset_asset_get(StateSetHandle handle, const char* id);
extern char* stateset_asset_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_asset_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_asset_place_in_service(StateSetHandle handle, const char* id, const char* date);
extern char* stateset_asset_dispose(StateSetHandle handle, const char* id, const char* date, const char* proceeds, const char* notes);
extern char* stateset_asset_write_off(StateSetHandle handle, const char* id, const char* date, const char* notes);
extern char* stateset_asset_generate_schedule(StateSetHandle handle, const char* id);
extern char* stateset_asset_get_schedule(StateSetHandle handle, const char* id);
extern char* stateset_asset_post_depreciation(StateSetHandle handle, const char* id, int periods);

// Shipping Zones & Methods API (Exact-Decimal)
extern int stateset_shipzone_is_supported(StateSetHandle handle);
extern char* stateset_shipzone_create(StateSetHandle handle, const char* input_json);
extern char* stateset_shipzone_get(StateSetHandle handle, const char* id);
extern char* stateset_shipzone_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_shipzone_list(StateSetHandle handle, const char* filter_json);
extern int stateset_shipzone_delete(StateSetHandle handle, const char* id);
extern char* stateset_shipzone_find_matching(StateSetHandle handle, const char* country, const char* region, const char* postal_code);
extern char* stateset_shipzone_create_method(StateSetHandle handle, const char* input_json);
extern char* stateset_shipzone_get_method(StateSetHandle handle, const char* id);
extern char* stateset_shipzone_list_methods(StateSetHandle handle, const char* filter_json);
extern int stateset_shipzone_delete_method(StateSetHandle handle, const char* id);
extern char* stateset_shipzone_calculate_rates(StateSetHandle handle, const char* request_json);

// Product Reviews API
extern int stateset_review_is_supported(StateSetHandle handle);
extern char* stateset_review_create(StateSetHandle handle, const char* input_json);
extern char* stateset_review_get(StateSetHandle handle, const char* id);
extern char* stateset_review_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_review_list(StateSetHandle handle, const char* filter_json);
extern int stateset_review_delete(StateSetHandle handle, const char* id);
extern char* stateset_review_get_summary(StateSetHandle handle, const char* product_id);
extern int stateset_review_mark_helpful(StateSetHandle handle, const char* id);
extern int stateset_review_mark_reported(StateSetHandle handle, const char* id);

// Wishlists API
extern int stateset_wishlist_is_supported(StateSetHandle handle);
extern char* stateset_wishlist_create(StateSetHandle handle, const char* input_json);
extern char* stateset_wishlist_get(StateSetHandle handle, const char* id);
extern char* stateset_wishlist_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_wishlist_list(StateSetHandle handle, const char* filter_json);
extern int stateset_wishlist_delete(StateSetHandle handle, const char* id);
extern char* stateset_wishlist_add_item(StateSetHandle handle, const char* wishlist_id, const char* item_json);
extern int stateset_wishlist_remove_item(StateSetHandle handle, const char* wishlist_id, const char* product_id);

// Customer Segments API
extern int stateset_segment_is_supported(StateSetHandle handle);
extern char* stateset_segment_create(StateSetHandle handle, const char* input_json);
extern char* stateset_segment_get(StateSetHandle handle, const char* id);
extern char* stateset_segment_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_segment_list(StateSetHandle handle, const char* filter_json);
extern int stateset_segment_delete(StateSetHandle handle, const char* id);
extern char* stateset_segment_add_member(StateSetHandle handle, const char* segment_id, const char* customer_id);
extern int stateset_segment_remove_member(StateSetHandle handle, const char* segment_id, const char* customer_id);
extern char* stateset_segment_list_members(StateSetHandle handle, const char* segment_id, int limit, int offset);
extern int stateset_segment_is_member(StateSetHandle handle, const char* segment_id, const char* customer_id);
extern char* stateset_segment_count_members(StateSetHandle handle, const char* segment_id);

// Currency & FX Completion API (Exact-Decimal)
extern char* stateset_fx_set_rate(StateSetHandle handle, const char* input_json);
extern char* stateset_fx_set_rates(StateSetHandle handle, const char* inputs_json);
extern char* stateset_fx_get_rates_for(StateSetHandle handle, const char* base_currency);
extern char* stateset_fx_list_rates(StateSetHandle handle, const char* filter_json);
extern int stateset_fx_delete_rate(StateSetHandle handle, const char* id);
extern char* stateset_fx_convert(StateSetHandle handle, const char* input_json);
extern char* stateset_fx_convert_amount(StateSetHandle handle, const char* amount, const char* from_currency, const char* to_currency);
extern char* stateset_fx_update_settings(StateSetHandle handle, const char* settings_json);
extern char* stateset_fx_set_base_currency(StateSetHandle handle, const char* currency);
extern char* stateset_fx_enable_currencies(StateSetHandle handle, const char* currencies_json);
extern int stateset_fx_is_enabled(StateSetHandle handle, const char* currency);
extern char* stateset_fx_base_currency(StateSetHandle handle);
extern char* stateset_fx_enabled_currencies(StateSetHandle handle);
extern char* stateset_fx_format(StateSetHandle handle, const char* amount, const char* currency);

// Analytics & Forecasting Completion API (Exact-Decimal)
extern char* stateset_analytics_v2_revenue_by_period(StateSetHandle handle, const char* query_json);
extern char* stateset_analytics_v2_product_performance(StateSetHandle handle, const char* query_json);
extern char* stateset_analytics_v2_customer_metrics(StateSetHandle handle, const char* query_json);
extern char* stateset_analytics_v2_inventory_health(StateSetHandle handle);
extern char* stateset_analytics_v2_low_stock_items(StateSetHandle handle, const char* threshold);
extern char* stateset_analytics_v2_inventory_movement(StateSetHandle handle, const char* query_json);
extern char* stateset_analytics_v2_order_status_breakdown(StateSetHandle handle, const char* query_json);
extern char* stateset_analytics_v2_fulfillment_metrics(StateSetHandle handle, const char* query_json);
extern char* stateset_analytics_v2_return_metrics(StateSetHandle handle, const char* query_json);
extern char* stateset_analytics_v2_demand_forecast(StateSetHandle handle, const char* skus_json, int days_ahead);
extern char* stateset_analytics_v2_revenue_forecast(StateSetHandle handle, int periods_ahead, const char* granularity);
*/
import "C"

import (
	"encoding/json"
	"unsafe"
)

// =============================================================================
// B2B Credit Management Models & API (Exact-Decimal Money Strings)
// =============================================================================

// CreditAccount represents a B2B customer credit line.
type CreditAccount struct {
	ID              string  `json:"id"`
	CustomerID      string  `json:"customer_id"`
	CreditLimit     string  `json:"credit_limit"`
	AvailableCredit string  `json:"available_credit"`
	CurrentBalance  string  `json:"current_balance"`
	HoldAmount      string  `json:"hold_amount"`
	Currency        string  `json:"currency"`
	Status          string  `json:"status"`
	PaymentTerms    *string `json:"payment_terms,omitempty"`
	RiskRating      *string `json:"risk_rating,omitempty"`
	LastReviewDate  *string `json:"last_review_date,omitempty"`
	NextReviewDate  *string `json:"next_review_date,omitempty"`
	Notes           *string `json:"notes,omitempty"`
	CreatedAt       string  `json:"created_at"`
	UpdatedAt       string  `json:"updated_at"`
}

// CreateCreditAccountInput defines parameters for creating a credit account.
type CreateCreditAccountInput struct {
	CustomerID   string `json:"customer_id"`
	CreditLimit  string `json:"credit_limit"`
	Currency     string `json:"currency,omitempty"`
	PaymentTerms string `json:"payment_terms,omitempty"`
	RiskRating   string `json:"risk_rating,omitempty"`
	Notes        string `json:"notes,omitempty"`
}

// UpdateCreditAccountInput defines fields that can be updated on a credit account.
type UpdateCreditAccountInput struct {
	CreditLimit  *string `json:"credit_limit,omitempty"`
	Status       *string `json:"status,omitempty"`
	PaymentTerms *string `json:"payment_terms,omitempty"`
	RiskRating   *string `json:"risk_rating,omitempty"`
	Notes        *string `json:"notes,omitempty"`
}

// CreditCheckResult describes whether a customer's credit covers an order amount.
type CreditCheckResult struct {
	CustomerID       string  `json:"customer_id"`
	OrderAmount      string  `json:"order_amount"`
	CreditLimit      string  `json:"credit_limit"`
	AvailableCredit  string  `json:"available_credit"`
	CurrentBalance   string  `json:"current_balance"`
	Approved         bool    `json:"approved"`
	Reason           *string `json:"reason,omitempty"`
	RequiresApproval bool    `json:"requires_approval"`
	CheckedAt        string  `json:"checked_at"`
}

// CreditHold represents a credit hold placed on a customer or order.
type CreditHold struct {
	ID           string  `json:"id"`
	CustomerID   string  `json:"customer_id"`
	OrderID      *string `json:"order_id,omitempty"`
	HoldType     string  `json:"hold_type"`
	HoldAmount   string  `json:"hold_amount"`
	Reason       string  `json:"reason"`
	Status       string  `json:"status"`
	PlacedBy     *string `json:"placed_by,omitempty"`
	PlacedAt     string  `json:"placed_at"`
	ReleasedBy   *string `json:"released_by,omitempty"`
	ReleasedAt   *string `json:"released_at,omitempty"`
	ReleaseNotes *string `json:"release_notes,omitempty"`
	CreatedAt    string  `json:"created_at"`
}

// PlaceCreditHoldInput defines parameters for placing a credit hold.
type PlaceCreditHoldInput struct {
	CustomerID string `json:"customer_id"`
	OrderID    string `json:"order_id,omitempty"`
	HoldType   string `json:"hold_type"`
	HoldAmount string `json:"hold_amount"`
	Reason     string `json:"reason"`
	PlacedBy   string `json:"placed_by,omitempty"`
}

// ReleaseCreditHoldInput defines parameters for releasing a credit hold.
type ReleaseCreditHoldInput struct {
	HoldID       string `json:"hold_id"`
	ReleasedBy   string `json:"released_by,omitempty"`
	ReleaseNotes string `json:"release_notes,omitempty"`
}

// CreditApplication represents a customer credit application.
type CreditApplication struct {
	ID                string  `json:"id"`
	ApplicationNumber string  `json:"application_number"`
	CustomerID        string  `json:"customer_id"`
	RequestedLimit    string  `json:"requested_limit"`
	ApprovedLimit     *string `json:"approved_limit,omitempty"`
	Status            string  `json:"status"`
	BusinessName      *string `json:"business_name,omitempty"`
	TaxID             *string `json:"tax_id,omitempty"`
	YearsInBusiness   *int32  `json:"years_in_business,omitempty"`
	AnnualRevenue     *string `json:"annual_revenue,omitempty"`
	BankReference     *string `json:"bank_reference,omitempty"`
	TradeReferences   *string `json:"trade_references,omitempty"`
	SubmittedAt       string  `json:"submitted_at"`
	ReviewedBy        *string `json:"reviewed_by,omitempty"`
	ReviewedAt        *string `json:"reviewed_at,omitempty"`
	DecisionNotes     *string `json:"decision_notes,omitempty"`
	CreatedAt         string  `json:"created_at"`
	UpdatedAt         string  `json:"updated_at"`
}

// SubmitCreditApplicationInput defines parameters for submitting a credit application.
type SubmitCreditApplicationInput struct {
	CustomerID      string `json:"customer_id"`
	RequestedLimit  string `json:"requested_limit"`
	BusinessName    string `json:"business_name,omitempty"`
	TaxID           string `json:"tax_id,omitempty"`
	YearsInBusiness *int32 `json:"years_in_business,omitempty"`
	AnnualRevenue   string `json:"annual_revenue,omitempty"`
	BankReference   string `json:"bank_reference,omitempty"`
	TradeReferences string `json:"trade_references,omitempty"`
}

// ReviewCreditApplicationInput defines parameters for reviewing a credit application.
type ReviewCreditApplicationInput struct {
	ApplicationID string  `json:"application_id"`
	ApprovedLimit *string `json:"approved_limit,omitempty"`
	Status        string  `json:"status"`
	ReviewedBy    string  `json:"reviewed_by"`
	DecisionNotes string  `json:"decision_notes,omitempty"`
}

// CreditTransaction represents a single credit ledger transaction.
type CreditTransaction struct {
	ID              string  `json:"id"`
	CustomerID      string  `json:"customer_id"`
	TransactionType string  `json:"transaction_type"`
	Amount          string  `json:"amount"`
	RunningBalance  string  `json:"running_balance"`
	ReferenceType   *string `json:"reference_type,omitempty"`
	ReferenceID     *string `json:"reference_id,omitempty"`
	Notes           *string `json:"notes,omitempty"`
	CreatedAt       string  `json:"created_at"`
}

// RecordCreditTransactionInput defines parameters for recording a credit transaction.
type RecordCreditTransactionInput struct {
	CustomerID      string `json:"customer_id"`
	TransactionType string `json:"transaction_type"`
	Amount          string `json:"amount"`
	ReferenceType   string `json:"reference_type,omitempty"`
	ReferenceID     string `json:"reference_id,omitempty"`
	Notes           string `json:"notes,omitempty"`
}

// CustomerCreditSummary summarizes a customer's credit standing.
type CustomerCreditSummary struct {
	CustomerID      string  `json:"customer_id"`
	CreditLimit     string  `json:"credit_limit"`
	CurrentBalance  string  `json:"current_balance"`
	AvailableCredit string  `json:"available_credit"`
	OldestDueDate   *string `json:"oldest_due_date,omitempty"`
	DaysPastDue     int32   `json:"days_past_due"`
	HoldCount       int32   `json:"hold_count"`
}

// CreditAgingBucket holds exact-decimal credit aging totals.
type CreditAgingBucket struct {
	Current    string `json:"current"`
	Days1To30  string `json:"days_1_30"`
	Days31To60 string `json:"days_31_60"`
	Days61To90 string `json:"days_61_90"`
	DaysOver90 string `json:"days_over_90"`
	Total      string `json:"total"`
}

// CreditAgingReportEntry associates a customer ID with its credit aging bucket.
type CreditAgingReportEntry struct {
	CustomerID string            `json:"customer_id"`
	Bucket     CreditAgingBucket `json:"bucket"`
}

// CreditAPI provides exact-decimal B2B credit management operations.
type CreditAPI struct {
	commerce *Commerce
}

func (api *CreditAPI) CreateCreditAccount(input CreateCreditAccountInput) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CreditAccount](C.stateset_b2b_credit_create_account(api.commerce.handle, cJSON))
}

func (api *CreditAPI) GetCreditAccount(id string) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CreditAccount](C.stateset_b2b_credit_get_account(api.commerce.handle, cID))
}

func (api *CreditAPI) GetCreditAccountByCustomer(customerID string) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCustomer))
	return parseOptionalStorefrontJSON[CreditAccount](C.stateset_b2b_credit_get_account_by_customer(api.commerce.handle, cCustomer))
}

func (api *CreditAPI) UpdateCreditAccount(id string, input UpdateCreditAccountInput) (*CreditAccount, error) {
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
	return parseStorefrontJSON[CreditAccount](C.stateset_b2b_credit_update_account(api.commerce.handle, cID, cJSON))
}

func (api *CreditAPI) ListCreditAccounts(filter map[string]any) ([]CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[CreditAccount](C.stateset_b2b_credit_list_accounts(api.commerce.handle, cFilter))
}

func (api *CreditAPI) AdjustCreditLimit(customerID, newLimit, reason string) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	cLimit := C.CString(newLimit)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cCustomer))
	defer C.free(unsafe.Pointer(cLimit))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[CreditAccount](C.stateset_b2b_credit_adjust_limit(api.commerce.handle, cCustomer, cLimit, cReason))
}

func (api *CreditAPI) SuspendCreditAccount(customerID, reason string) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cCustomer))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[CreditAccount](C.stateset_b2b_credit_suspend_account(api.commerce.handle, cCustomer, cReason))
}

func (api *CreditAPI) ReactivateCreditAccount(customerID string) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCustomer))
	return parseStorefrontJSON[CreditAccount](C.stateset_b2b_credit_reactivate_account(api.commerce.handle, cCustomer))
}

func (api *CreditAPI) CheckCredit(customerID, orderAmount string) (*CreditCheckResult, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	cAmount := C.CString(orderAmount)
	defer C.free(unsafe.Pointer(cCustomer))
	defer C.free(unsafe.Pointer(cAmount))
	return parseStorefrontJSON[CreditCheckResult](C.stateset_b2b_credit_check(api.commerce.handle, cCustomer, cAmount))
}

func (api *CreditAPI) ReserveCredit(customerID, orderID, amount string) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	cOrder := C.CString(orderID)
	cAmount := C.CString(amount)
	defer C.free(unsafe.Pointer(cCustomer))
	defer C.free(unsafe.Pointer(cOrder))
	defer C.free(unsafe.Pointer(cAmount))
	return parseStorefrontJSON[CreditAccount](C.stateset_b2b_credit_reserve(api.commerce.handle, cCustomer, cOrder, cAmount))
}

func (api *CreditAPI) ReleaseCreditReservation(customerID, orderID string) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	cOrder := C.CString(orderID)
	defer C.free(unsafe.Pointer(cCustomer))
	defer C.free(unsafe.Pointer(cOrder))
	return parseStorefrontJSON[CreditAccount](C.stateset_b2b_credit_release_reservation(api.commerce.handle, cCustomer, cOrder))
}

func (api *CreditAPI) ChargeCredit(customerID, orderID, amount string) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	cOrder := C.CString(orderID)
	cAmount := C.CString(amount)
	defer C.free(unsafe.Pointer(cCustomer))
	defer C.free(unsafe.Pointer(cOrder))
	defer C.free(unsafe.Pointer(cAmount))
	return parseStorefrontJSON[CreditAccount](C.stateset_b2b_credit_charge(api.commerce.handle, cCustomer, cOrder, cAmount))
}

func (api *CreditAPI) PlaceHold(input PlaceCreditHoldInput) (*CreditHold, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CreditHold](C.stateset_b2b_credit_place_hold(api.commerce.handle, cJSON))
}

func (api *CreditAPI) GetHold(id string) (*CreditHold, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CreditHold](C.stateset_b2b_credit_get_hold(api.commerce.handle, cID))
}

func (api *CreditAPI) ListHolds(filter map[string]any) ([]CreditHold, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[CreditHold](C.stateset_b2b_credit_list_holds(api.commerce.handle, cFilter))
}

func (api *CreditAPI) ReleaseHold(input ReleaseCreditHoldInput) (*CreditHold, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CreditHold](C.stateset_b2b_credit_release_hold(api.commerce.handle, cJSON))
}

func (api *CreditAPI) GetActiveHolds(customerID string) ([]CreditHold, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCustomer))
	return parseStorefrontJSONArray[CreditHold](C.stateset_b2b_credit_get_active_holds(api.commerce.handle, cCustomer))
}

func (api *CreditAPI) GetHoldsForOrder(orderID string) ([]CreditHold, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cOrder := C.CString(orderID)
	defer C.free(unsafe.Pointer(cOrder))
	return parseStorefrontJSONArray[CreditHold](C.stateset_b2b_credit_get_holds_for_order(api.commerce.handle, cOrder))
}

func (api *CreditAPI) SubmitApplication(input SubmitCreditApplicationInput) (*CreditApplication, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CreditApplication](C.stateset_b2b_credit_submit_application(api.commerce.handle, cJSON))
}

func (api *CreditAPI) GetApplication(id string) (*CreditApplication, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CreditApplication](C.stateset_b2b_credit_get_application(api.commerce.handle, cID))
}

func (api *CreditAPI) ListApplications(filter map[string]any) ([]CreditApplication, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[CreditApplication](C.stateset_b2b_credit_list_applications(api.commerce.handle, cFilter))
}

func (api *CreditAPI) ReviewApplication(input ReviewCreditApplicationInput) (*CreditApplication, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CreditApplication](C.stateset_b2b_credit_review_application(api.commerce.handle, cJSON))
}

func (api *CreditAPI) WithdrawApplication(id string) (*CreditApplication, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[CreditApplication](C.stateset_b2b_credit_withdraw_application(api.commerce.handle, cID))
}

func (api *CreditAPI) RecordTransaction(input RecordCreditTransactionInput) (*CreditTransaction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CreditTransaction](C.stateset_b2b_credit_record_transaction(api.commerce.handle, cJSON))
}

func (api *CreditAPI) ListTransactions(filter map[string]any) ([]CreditTransaction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[CreditTransaction](C.stateset_b2b_credit_list_transactions(api.commerce.handle, cFilter))
}

func (api *CreditAPI) ApplyPayment(customerID, amount, referenceID string) (*CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	cAmount := C.CString(amount)
	cRef := C.CString(referenceID)
	defer C.free(unsafe.Pointer(cCustomer))
	defer C.free(unsafe.Pointer(cAmount))
	defer C.free(unsafe.Pointer(cRef))
	return parseStorefrontJSON[CreditAccount](C.stateset_b2b_credit_apply_payment(api.commerce.handle, cCustomer, cAmount, cRef))
}

func (api *CreditAPI) GetCustomerSummary(customerID string) (*CustomerCreditSummary, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCustomer := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCustomer))
	return parseOptionalStorefrontJSON[CustomerCreditSummary](C.stateset_b2b_credit_get_customer_summary(api.commerce.handle, cCustomer))
}

func (api *CreditAPI) GetAgingReport() ([]CreditAgingReportEntry, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[CreditAgingReportEntry](C.stateset_b2b_credit_get_aging_report(api.commerce.handle))
}

func (api *CreditAPI) GetOverLimitCustomers() ([]CreditAccount, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[CreditAccount](C.stateset_b2b_credit_get_over_limit_customers(api.commerce.handle))
}

// =============================================================================
// Fixed Assets Models & API (Exact-Decimal Money Strings)
// =============================================================================

// DepreciationMethodSpec configures a fixed asset's depreciation formula.
type DepreciationMethodSpec struct {
	Method string `json:"method"`
	Rate   string `json:"rate,omitempty"`
}

// AssetDisposal represents disposal details for a fixed asset.
type AssetDisposal struct {
	DisposalDate        string  `json:"disposal_date"`
	Proceeds            string  `json:"proceeds"`
	BookValueAtDisposal string  `json:"book_value_at_disposal"`
	GainLoss            string  `json:"gain_loss"`
	Notes               *string `json:"notes,omitempty"`
}

// FixedAsset represents a capitalized asset in the fixed asset register.
type FixedAsset struct {
	ID                               string                 `json:"id"`
	AssetNumber                      string                 `json:"asset_number"`
	Name                             string                 `json:"name"`
	Description                      *string                `json:"description,omitempty"`
	Category                         string                 `json:"category"`
	AcquisitionDate                  string                 `json:"acquisition_date"`
	AcquisitionCost                  string                 `json:"acquisition_cost"`
	SalvageValue                     string                 `json:"salvage_value"`
	UsefulLifeMonths                 uint32                 `json:"useful_life_months"`
	DepreciationMethod               DepreciationMethodSpec `json:"depreciation_method"`
	Status                           string                 `json:"status"`
	InServiceDate                    *string                `json:"in_service_date,omitempty"`
	LocationID                       *string                `json:"location_id,omitempty"`
	AssetAccountID                   *string                `json:"asset_account_id,omitempty"`
	AccumulatedDepreciationAccountID *string                `json:"accumulated_depreciation_account_id,omitempty"`
	AcquisitionOffsetAccountID       *string                `json:"acquisition_offset_account_id,omitempty"`
	DisposalGainLossAccountID        *string                `json:"disposal_gain_loss_account_id,omitempty"`
	DepreciationExpenseAccountID     *string                `json:"depreciation_expense_account_id,omitempty"`
	AccumulatedDepreciation          string                 `json:"accumulated_depreciation"`
	Currency                         string                 `json:"currency"`
	Disposal                         *AssetDisposal         `json:"disposal,omitempty"`
	CreatedAt                        string                 `json:"created_at"`
	UpdatedAt                        string                 `json:"updated_at"`
}

// CreateFixedAssetInput defines parameters for registering a fixed asset.
type CreateFixedAssetInput struct {
	AssetNumber                      string                 `json:"asset_number,omitempty"`
	Name                             string                 `json:"name"`
	Description                      string                 `json:"description,omitempty"`
	Category                         string                 `json:"category"`
	AcquisitionDate                  string                 `json:"acquisition_date"`
	AcquisitionCost                  string                 `json:"acquisition_cost"`
	SalvageValue                     string                 `json:"salvage_value"`
	UsefulLifeMonths                 uint32                 `json:"useful_life_months"`
	DepreciationMethod               DepreciationMethodSpec `json:"depreciation_method"`
	InServiceDate                    string                 `json:"in_service_date,omitempty"`
	LocationID                       string                 `json:"location_id,omitempty"`
	AssetAccountID                   string                 `json:"asset_account_id,omitempty"`
	AccumulatedDepreciationAccountID string                 `json:"accumulated_depreciation_account_id,omitempty"`
	AcquisitionOffsetAccountID       string                 `json:"acquisition_offset_account_id,omitempty"`
	DisposalGainLossAccountID        string                 `json:"disposal_gain_loss_account_id,omitempty"`
	DepreciationExpenseAccountID     string                 `json:"depreciation_expense_account_id,omitempty"`
	Currency                         string                 `json:"currency,omitempty"`
}

// UpdateFixedAssetInput defines partial updates to a fixed asset.
type UpdateFixedAssetInput struct {
	Name                             *string `json:"name,omitempty"`
	Description                      *string `json:"description,omitempty"`
	Category                         *string `json:"category,omitempty"`
	SalvageValue                     *string `json:"salvage_value,omitempty"`
	UsefulLifeMonths                 *uint32 `json:"useful_life_months,omitempty"`
	InServiceDate                    *string `json:"in_service_date,omitempty"`
	LocationID                       *string `json:"location_id,omitempty"`
	AssetAccountID                   *string `json:"asset_account_id,omitempty"`
	AccumulatedDepreciationAccountID *string `json:"accumulated_depreciation_account_id,omitempty"`
	AcquisitionOffsetAccountID       *string `json:"acquisition_offset_account_id,omitempty"`
	DisposalGainLossAccountID        *string `json:"disposal_gain_loss_account_id,omitempty"`
	DepreciationExpenseAccountID     *string `json:"depreciation_expense_account_id,omitempty"`
}

// DepreciationEntry represents a single monthly depreciation period.
type DepreciationEntry struct {
	Period      uint32 `json:"period"`
	Amount      string `json:"amount"`
	Accumulated string `json:"accumulated"`
	BookValue   string `json:"book_value"`
	Status      string `json:"status"`
}

// DepreciationSchedule holds the full depreciation schedule for a fixed asset.
type DepreciationSchedule struct {
	AssetID           string                 `json:"asset_id"`
	Method            DepreciationMethodSpec `json:"method"`
	Entries           []DepreciationEntry    `json:"entries"`
	TotalDepreciation string                 `json:"total_depreciation"`
}

// FixedAssetsAPI provides exact-decimal fixed asset register operations.
type FixedAssetsAPI struct {
	commerce *Commerce
}

func (api *FixedAssetsAPI) IsSupported() (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	res := C.stateset_asset_is_supported(api.commerce.handle)
	if res < 0 {
		return false, lastKernelError()
	}
	return res != 0, nil
}

func (api *FixedAssetsAPI) Create(input CreateFixedAssetInput) (*FixedAsset, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[FixedAsset](C.stateset_asset_create(api.commerce.handle, cJSON))
}

func (api *FixedAssetsAPI) Get(id string) (*FixedAsset, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[FixedAsset](C.stateset_asset_get(api.commerce.handle, cID))
}

func (api *FixedAssetsAPI) List(filter map[string]any) ([]FixedAsset, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[FixedAsset](C.stateset_asset_list(api.commerce.handle, cFilter))
}

func (api *FixedAssetsAPI) Update(id string, input UpdateFixedAssetInput) (*FixedAsset, error) {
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
	return parseStorefrontJSON[FixedAsset](C.stateset_asset_update(api.commerce.handle, cID, cJSON))
}

func (api *FixedAssetsAPI) PlaceInService(id, date string) (*FixedAsset, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	cDate := C.CString(date)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cDate))
	return parseStorefrontJSON[FixedAsset](C.stateset_asset_place_in_service(api.commerce.handle, cID, cDate))
}

func (api *FixedAssetsAPI) Dispose(id, date, proceeds, notes string) (*FixedAsset, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	cDate := C.CString(date)
	cProceeds := C.CString(proceeds)
	cNotes := C.CString(notes)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cDate))
	defer C.free(unsafe.Pointer(cProceeds))
	defer C.free(unsafe.Pointer(cNotes))
	return parseStorefrontJSON[FixedAsset](C.stateset_asset_dispose(api.commerce.handle, cID, cDate, cProceeds, cNotes))
}

func (api *FixedAssetsAPI) WriteOff(id, date, notes string) (*FixedAsset, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	cDate := C.CString(date)
	cNotes := C.CString(notes)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cDate))
	defer C.free(unsafe.Pointer(cNotes))
	return parseStorefrontJSON[FixedAsset](C.stateset_asset_write_off(api.commerce.handle, cID, cDate, cNotes))
}

func (api *FixedAssetsAPI) GenerateSchedule(id string) (*DepreciationSchedule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[DepreciationSchedule](C.stateset_asset_generate_schedule(api.commerce.handle, cID))
}

func (api *FixedAssetsAPI) GetSchedule(id string) (*DepreciationSchedule, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[DepreciationSchedule](C.stateset_asset_get_schedule(api.commerce.handle, cID))
}

func (api *FixedAssetsAPI) PostDepreciation(id string, periods uint32) (*FixedAsset, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[FixedAsset](C.stateset_asset_post_depreciation(api.commerce.handle, cID, C.int(periods)))
}

// =============================================================================
// Shipping Zones & Methods Models & API (Exact-Decimal)
// =============================================================================

// ShippingZone represents a geographic shipping zone.
type ShippingZone struct {
	ID          string   `json:"id"`
	Name        string   `json:"name"`
	Countries   []string `json:"countries"`
	Regions     []string `json:"regions"`
	PostalCodes []string `json:"postal_codes"`
	Priority    int32    `json:"priority"`
	IsActive    bool     `json:"is_active"`
	CreatedAt   string   `json:"created_at"`
	UpdatedAt   string   `json:"updated_at"`
}

// CreateShippingZoneInput defines parameters for creating a shipping zone.
type CreateShippingZoneInput struct {
	Name        string   `json:"name"`
	Countries   []string `json:"countries"`
	Regions     []string `json:"regions"`
	PostalCodes []string `json:"postal_codes"`
	Priority    *int32   `json:"priority,omitempty"`
}

// UpdateShippingZoneInput defines partial updates to a shipping zone.
type UpdateShippingZoneInput struct {
	Name        *string  `json:"name,omitempty"`
	Countries   []string `json:"countries,omitempty"`
	Regions     []string `json:"regions,omitempty"`
	PostalCodes []string `json:"postal_codes,omitempty"`
	Priority    *int32   `json:"priority,omitempty"`
	IsActive    *bool    `json:"is_active,omitempty"`
}

// ShippingCondition defines a weight- or price-based rate tier.
type ShippingCondition struct {
	MinWeight *string `json:"min_weight,omitempty"`
	MaxWeight *string `json:"max_weight,omitempty"`
	MinPrice  *string `json:"min_price,omitempty"`
	MaxPrice  *string `json:"max_price,omitempty"`
	Rate      string  `json:"rate"`
}

// ZoneShippingMethod represents a shipping method configured inside a zone.
type ZoneShippingMethod struct {
	ID              string              `json:"id"`
	ZoneID          string              `json:"zone_id"`
	Name            string              `json:"name"`
	Carrier         *string             `json:"carrier,omitempty"`
	MethodType      string              `json:"method_type"`
	BaseRate        string              `json:"base_rate"`
	Currency        string              `json:"currency"`
	MinDeliveryDays *int32              `json:"min_delivery_days,omitempty"`
	MaxDeliveryDays *int32              `json:"max_delivery_days,omitempty"`
	Conditions      []ShippingCondition `json:"conditions"`
	IsActive        bool                `json:"is_active"`
	CreatedAt       string              `json:"created_at"`
	UpdatedAt       string              `json:"updated_at"`
}

// CreateZoneShippingMethodInput defines parameters for adding a shipping method to a zone.
type CreateZoneShippingMethodInput struct {
	ZoneID          string              `json:"zone_id"`
	Name            string              `json:"name"`
	Carrier         string              `json:"carrier,omitempty"`
	MethodType      string              `json:"method_type"`
	BaseRate        string              `json:"base_rate"`
	Currency        string              `json:"currency"`
	MinDeliveryDays *int32              `json:"min_delivery_days,omitempty"`
	MaxDeliveryDays *int32              `json:"max_delivery_days,omitempty"`
	Conditions      []ShippingCondition `json:"conditions"`
}

// ZoneShippingRateRequest queries calculated shipping rates for a destination.
type ZoneShippingRateRequest struct {
	Country    string `json:"country"`
	Region     string `json:"region,omitempty"`
	PostalCode string `json:"postal_code,omitempty"`
	Weight     string `json:"weight,omitempty"`
	OrderTotal string `json:"order_total,omitempty"`
	Currency   string `json:"currency"`
}

// ZoneShippingRate represents a calculated shipping option.
type ZoneShippingRate struct {
	MethodID        string  `json:"method_id"`
	MethodName      string  `json:"method_name"`
	Carrier         *string `json:"carrier,omitempty"`
	Rate            string  `json:"rate"`
	Currency        string  `json:"currency"`
	MinDeliveryDays *int32  `json:"min_delivery_days,omitempty"`
	MaxDeliveryDays *int32  `json:"max_delivery_days,omitempty"`
}

// ShippingZonesAPI provides geographic shipping zone and rate calculation operations.
type ShippingZonesAPI struct {
	commerce *Commerce
}

func (api *ShippingZonesAPI) IsSupported() (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	res := C.stateset_shipzone_is_supported(api.commerce.handle)
	if res < 0 {
		return false, lastKernelError()
	}
	return res != 0, nil
}

func (api *ShippingZonesAPI) Create(input CreateShippingZoneInput) (*ShippingZone, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	if input.Countries == nil {
		input.Countries = []string{}
	}
	if input.Regions == nil {
		input.Regions = []string{}
	}
	if input.PostalCodes == nil {
		input.PostalCodes = []string{}
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ShippingZone](C.stateset_shipzone_create(api.commerce.handle, cJSON))
}

func (api *ShippingZonesAPI) Get(id string) (*ShippingZone, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ShippingZone](C.stateset_shipzone_get(api.commerce.handle, cID))
}

func (api *ShippingZonesAPI) Update(id string, input UpdateShippingZoneInput) (*ShippingZone, error) {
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
	return parseStorefrontJSON[ShippingZone](C.stateset_shipzone_update(api.commerce.handle, cID, cJSON))
}

func (api *ShippingZonesAPI) List(filter map[string]any) ([]ShippingZone, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[ShippingZone](C.stateset_shipzone_list(api.commerce.handle, cFilter))
}

func (api *ShippingZonesAPI) Delete(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_shipzone_delete(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *ShippingZonesAPI) FindMatchingZones(country, region, postalCode string) ([]ShippingZone, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCountry := C.CString(country)
	cRegion := C.CString(region)
	cPostal := C.CString(postalCode)
	defer C.free(unsafe.Pointer(cCountry))
	defer C.free(unsafe.Pointer(cRegion))
	defer C.free(unsafe.Pointer(cPostal))
	return parseStorefrontJSONArray[ShippingZone](C.stateset_shipzone_find_matching(api.commerce.handle, cCountry, cRegion, cPostal))
}

func (api *ShippingZonesAPI) CreateMethod(input CreateZoneShippingMethodInput) (*ZoneShippingMethod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	if input.Conditions == nil {
		input.Conditions = []ShippingCondition{}
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ZoneShippingMethod](C.stateset_shipzone_create_method(api.commerce.handle, cJSON))
}

func (api *ShippingZonesAPI) GetMethod(id string) (*ZoneShippingMethod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ZoneShippingMethod](C.stateset_shipzone_get_method(api.commerce.handle, cID))
}

func (api *ShippingZonesAPI) ListMethods(filter map[string]any) ([]ZoneShippingMethod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[ZoneShippingMethod](C.stateset_shipzone_list_methods(api.commerce.handle, cFilter))
}

func (api *ShippingZonesAPI) DeleteMethod(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_shipzone_delete_method(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *ShippingZonesAPI) CalculateRates(request ZoneShippingRateRequest) ([]ZoneShippingRate, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(request)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[ZoneShippingRate](C.stateset_shipzone_calculate_rates(api.commerce.handle, cJSON))
}

// =============================================================================
// Product Reviews Models & API
// =============================================================================

// Review represents a customer product review.
type Review struct {
	ID               string  `json:"id"`
	ProductID        string  `json:"product_id"`
	CustomerID       string  `json:"customer_id"`
	Rating           uint8   `json:"rating"`
	Title            *string `json:"title,omitempty"`
	Body             *string `json:"body,omitempty"`
	Status           string  `json:"status"`
	VerifiedPurchase bool    `json:"verified_purchase"`
	HelpfulCount     uint32  `json:"helpful_count"`
	ReportedCount    uint32  `json:"reported_count"`
	CreatedAt        string  `json:"created_at"`
	UpdatedAt        string  `json:"updated_at"`
}

// ReviewSummary aggregates ratings for a product.
type ReviewSummary struct {
	ProductID          string    `json:"product_id"`
	AverageRating      float64   `json:"average_rating"`
	TotalReviews       uint64    `json:"total_reviews"`
	RatingDistribution [5]uint32 `json:"rating_distribution"`
}

// CreateReviewInput defines parameters for creating a product review.
type CreateReviewInput struct {
	ProductID        string `json:"product_id"`
	CustomerID       string `json:"customer_id"`
	Rating           uint8  `json:"rating"`
	Title            string `json:"title,omitempty"`
	Body             string `json:"body,omitempty"`
	VerifiedPurchase bool   `json:"verified_purchase"`
}

// UpdateReviewInput defines partial updates to a product review.
type UpdateReviewInput struct {
	Rating *uint8  `json:"rating,omitempty"`
	Title  *string `json:"title,omitempty"`
	Body   *string `json:"body,omitempty"`
	Status *string `json:"status,omitempty"`
}

// ReviewsAPI provides product review and moderation operations.
type ReviewsAPI struct {
	commerce *Commerce
}

func (api *ReviewsAPI) IsSupported() (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	res := C.stateset_review_is_supported(api.commerce.handle)
	if res < 0 {
		return false, lastKernelError()
	}
	return res != 0, nil
}

func (api *ReviewsAPI) Create(input CreateReviewInput) (*Review, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Review](C.stateset_review_create(api.commerce.handle, cJSON))
}

func (api *ReviewsAPI) Get(id string) (*Review, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Review](C.stateset_review_get(api.commerce.handle, cID))
}

func (api *ReviewsAPI) Update(id string, input UpdateReviewInput) (*Review, error) {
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
	return parseStorefrontJSON[Review](C.stateset_review_update(api.commerce.handle, cID, cJSON))
}

func (api *ReviewsAPI) List(filter map[string]any) ([]Review, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[Review](C.stateset_review_list(api.commerce.handle, cFilter))
}

func (api *ReviewsAPI) Delete(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_review_delete(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *ReviewsAPI) GetSummary(productID string) (*ReviewSummary, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cProduct := C.CString(productID)
	defer C.free(unsafe.Pointer(cProduct))
	return parseStorefrontJSON[ReviewSummary](C.stateset_review_get_summary(api.commerce.handle, cProduct))
}

func (api *ReviewsAPI) MarkHelpful(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_review_mark_helpful(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *ReviewsAPI) MarkReported(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_review_mark_reported(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

// =============================================================================
// Wishlists Models & API
// =============================================================================

// WishlistItem represents a saved product in a wishlist.
type WishlistItem struct {
	ProductID string  `json:"product_id"`
	VariantID *string `json:"variant_id,omitempty"`
	AddedAt   string  `json:"added_at"`
	Note      *string `json:"note,omitempty"`
	Quantity  uint32  `json:"quantity"`
	Priority  *int32  `json:"priority,omitempty"`
}

// Wishlist represents a customer's saved product list.
type Wishlist struct {
	ID         string         `json:"id"`
	CustomerID string         `json:"customer_id"`
	Name       string         `json:"name"`
	IsPublic   bool           `json:"is_public"`
	Items      []WishlistItem `json:"items"`
	CreatedAt  string         `json:"created_at"`
	UpdatedAt  string         `json:"updated_at"`
}

// CreateWishlistInput defines parameters for creating a wishlist.
type CreateWishlistInput struct {
	CustomerID string `json:"customer_id"`
	Name       string `json:"name"`
	IsPublic   bool   `json:"is_public"`
}

// UpdateWishlistInput defines partial updates to a wishlist.
type UpdateWishlistInput struct {
	Name     *string `json:"name,omitempty"`
	IsPublic *bool   `json:"is_public,omitempty"`
}

// AddWishlistItemInput defines parameters for adding a product to a wishlist.
type AddWishlistItemInput struct {
	ProductID string  `json:"product_id"`
	VariantID string  `json:"variant_id,omitempty"`
	Note      string  `json:"note,omitempty"`
	Quantity  *uint32 `json:"quantity,omitempty"`
	Priority  *int32  `json:"priority,omitempty"`
}

// WishlistsAPI provides customer wishlist operations.
type WishlistsAPI struct {
	commerce *Commerce
}

func (api *WishlistsAPI) IsSupported() (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	res := C.stateset_wishlist_is_supported(api.commerce.handle)
	if res < 0 {
		return false, lastKernelError()
	}
	return res != 0, nil
}

func (api *WishlistsAPI) Create(input CreateWishlistInput) (*Wishlist, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Wishlist](C.stateset_wishlist_create(api.commerce.handle, cJSON))
}

func (api *WishlistsAPI) Get(id string) (*Wishlist, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Wishlist](C.stateset_wishlist_get(api.commerce.handle, cID))
}

func (api *WishlistsAPI) Update(id string, input UpdateWishlistInput) (*Wishlist, error) {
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
	return parseStorefrontJSON[Wishlist](C.stateset_wishlist_update(api.commerce.handle, cID, cJSON))
}

func (api *WishlistsAPI) List(filter map[string]any) ([]Wishlist, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[Wishlist](C.stateset_wishlist_list(api.commerce.handle, cFilter))
}

func (api *WishlistsAPI) Delete(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_wishlist_delete(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *WishlistsAPI) AddItem(wishlistID string, item AddWishlistItemInput) (*WishlistItem, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(item)
	if err != nil {
		return nil, err
	}
	cWishlist := C.CString(wishlistID)
	defer C.free(unsafe.Pointer(cWishlist))
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WishlistItem](C.stateset_wishlist_add_item(api.commerce.handle, cWishlist, cJSON))
}

func (api *WishlistsAPI) RemoveItem(wishlistID, productID string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cWishlist := C.CString(wishlistID)
	cProduct := C.CString(productID)
	defer C.free(unsafe.Pointer(cWishlist))
	defer C.free(unsafe.Pointer(cProduct))
	if C.stateset_wishlist_remove_item(api.commerce.handle, cWishlist, cProduct) != 0 {
		return lastKernelError()
	}
	return nil
}

// =============================================================================
// Customer Segments Models & API
// =============================================================================

// SegmentRule defines a dynamic customer segment predicate.
type SegmentRule struct {
	Field    string `json:"field"`
	Operator string `json:"operator"`
	Value    string `json:"value"`
}

// Segment represents a static or dynamic customer segment.
type Segment struct {
	ID          string        `json:"id"`
	Name        string        `json:"name"`
	Description *string       `json:"description,omitempty"`
	SegmentType string        `json:"segment_type"`
	Rules       []SegmentRule `json:"rules"`
	MemberCount uint64        `json:"member_count"`
	CreatedAt   string        `json:"created_at"`
	UpdatedAt   string        `json:"updated_at"`
}

// SegmentMembership represents a customer's membership in a segment.
type SegmentMembership struct {
	SegmentID  string `json:"segment_id"`
	CustomerID string `json:"customer_id"`
	JoinedAt   string `json:"joined_at"`
}

// CreateSegmentInput defines parameters for creating a customer segment.
type CreateSegmentInput struct {
	Name        string        `json:"name"`
	Description string        `json:"description,omitempty"`
	SegmentType string        `json:"segment_type"`
	Rules       []SegmentRule `json:"rules"`
}

// UpdateSegmentInput defines partial updates to a customer segment.
type UpdateSegmentInput struct {
	Name        *string       `json:"name,omitempty"`
	Description *string       `json:"description,omitempty"`
	Rules       []SegmentRule `json:"rules,omitempty"`
}

// SegmentsAPI provides customer segment and membership operations.
type SegmentsAPI struct {
	commerce *Commerce
}

func (api *SegmentsAPI) IsSupported() (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	res := C.stateset_segment_is_supported(api.commerce.handle)
	if res < 0 {
		return false, lastKernelError()
	}
	return res != 0, nil
}

func (api *SegmentsAPI) Create(input CreateSegmentInput) (*Segment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	if input.Rules == nil {
		input.Rules = []SegmentRule{}
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Segment](C.stateset_segment_create(api.commerce.handle, cJSON))
}

func (api *SegmentsAPI) Get(id string) (*Segment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Segment](C.stateset_segment_get(api.commerce.handle, cID))
}

func (api *SegmentsAPI) Update(id string, input UpdateSegmentInput) (*Segment, error) {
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
	return parseStorefrontJSON[Segment](C.stateset_segment_update(api.commerce.handle, cID, cJSON))
}

func (api *SegmentsAPI) List(filter map[string]any) ([]Segment, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[Segment](C.stateset_segment_list(api.commerce.handle, cFilter))
}

func (api *SegmentsAPI) Delete(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_segment_delete(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *SegmentsAPI) AddMember(segmentID, customerID string) (*SegmentMembership, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cSegment := C.CString(segmentID)
	cCustomer := C.CString(customerID)
	defer C.free(unsafe.Pointer(cSegment))
	defer C.free(unsafe.Pointer(cCustomer))
	return parseStorefrontJSON[SegmentMembership](C.stateset_segment_add_member(api.commerce.handle, cSegment, cCustomer))
}

func (api *SegmentsAPI) RemoveMember(segmentID, customerID string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cSegment := C.CString(segmentID)
	cCustomer := C.CString(customerID)
	defer C.free(unsafe.Pointer(cSegment))
	defer C.free(unsafe.Pointer(cCustomer))
	if C.stateset_segment_remove_member(api.commerce.handle, cSegment, cCustomer) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *SegmentsAPI) ListMembers(segmentID string, limit, offset int) ([]SegmentMembership, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cSegment := C.CString(segmentID)
	defer C.free(unsafe.Pointer(cSegment))
	return parseStorefrontJSONArray[SegmentMembership](C.stateset_segment_list_members(api.commerce.handle, cSegment, C.int(limit), C.int(offset)))
}

func (api *SegmentsAPI) IsMember(segmentID, customerID string) (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	cSegment := C.CString(segmentID)
	cCustomer := C.CString(customerID)
	defer C.free(unsafe.Pointer(cSegment))
	defer C.free(unsafe.Pointer(cCustomer))
	res := C.stateset_segment_is_member(api.commerce.handle, cSegment, cCustomer)
	if res < 0 {
		return false, lastKernelError()
	}
	return res != 0, nil
}

func (api *SegmentsAPI) CountMembers(segmentID string) (uint64, error) {
	if api.commerce.handle == nil {
		return 0, ErrNullHandle
	}
	cSegment := C.CString(segmentID)
	defer C.free(unsafe.Pointer(cSegment))
	val, err := parseStorefrontJSON[uint64](C.stateset_segment_count_members(api.commerce.handle, cSegment))
	if err != nil {
		return 0, err
	}
	return *val, nil
}

// =============================================================================
// CurrencyAPI Exact-Decimal & Store Settings Completion Methods
// =============================================================================

// SetExchangeRateInput defines an exact-decimal exchange rate update.
type SetExchangeRateInput struct {
	BaseCurrency  Currency `json:"base_currency"`
	QuoteCurrency Currency `json:"quote_currency"`
	Rate          string   `json:"rate"`
	Source        string   `json:"source,omitempty"`
}

// ExchangeRateRecord represents a persisted exchange rate with exact-decimal strings.
type ExchangeRateRecord struct {
	ID            string `json:"id"`
	BaseCurrency  string `json:"base_currency"`
	QuoteCurrency string `json:"quote_currency"`
	Rate          string `json:"rate"`
	Source        string `json:"source"`
	RateAt        string `json:"rate_at"`
	CreatedAt     string `json:"created_at"`
	UpdatedAt     string `json:"updated_at"`
}

// ConvertCurrencyInput defines an exact-decimal currency conversion request.
type ConvertCurrencyInput struct {
	From   Currency `json:"from"`
	To     Currency `json:"to"`
	Amount string   `json:"amount"`
}

// ExactConversionResult represents an exact-decimal currency conversion result.
type ExactConversionResult struct {
	OriginalAmount   string `json:"original_amount"`
	OriginalCurrency string `json:"original_currency"`
	ConvertedAmount  string `json:"converted_amount"`
	TargetCurrency   string `json:"target_currency"`
	Rate             string `json:"rate"`
	InverseRate      string `json:"inverse_rate"`
	RateAt           string `json:"rate_at"`
}

func (api *CurrencyAPI) SetRateExact(input SetExchangeRateInput) (*ExchangeRateRecord, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ExchangeRateRecord](C.stateset_fx_set_rate(api.commerce.handle, cJSON))
}

func (api *CurrencyAPI) SetRates(inputs []SetExchangeRateInput) ([]ExchangeRateRecord, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(inputs)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[ExchangeRateRecord](C.stateset_fx_set_rates(api.commerce.handle, cJSON))
}

func (api *CurrencyAPI) GetRatesFor(baseCurrency Currency) ([]ExchangeRateRecord, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cBase := C.CString(string(baseCurrency))
	defer C.free(unsafe.Pointer(cBase))
	return parseStorefrontJSONArray[ExchangeRateRecord](C.stateset_fx_get_rates_for(api.commerce.handle, cBase))
}

func (api *CurrencyAPI) ListRates(filter map[string]any) ([]ExchangeRateRecord, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterStr, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterStr)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[ExchangeRateRecord](C.stateset_fx_list_rates(api.commerce.handle, cFilter))
}

func (api *CurrencyAPI) DeleteRate(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_fx_delete_rate(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

func (api *CurrencyAPI) ConvertExact(input ConvertCurrencyInput) (*ExactConversionResult, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ExactConversionResult](C.stateset_fx_convert(api.commerce.handle, cJSON))
}

func (api *CurrencyAPI) ConvertAmount(amount string, fromCurrency, toCurrency Currency) (string, error) {
	if api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cAmount := C.CString(amount)
	cFrom := C.CString(string(fromCurrency))
	cTo := C.CString(string(toCurrency))
	defer C.free(unsafe.Pointer(cAmount))
	defer C.free(unsafe.Pointer(cFrom))
	defer C.free(unsafe.Pointer(cTo))
	val, err := parseStorefrontJSON[string](C.stateset_fx_convert_amount(api.commerce.handle, cAmount, cFrom, cTo))
	if err != nil {
		return "", err
	}
	return *val, nil
}

func (api *CurrencyAPI) UpdateSettings(settings StoreCurrencySettings) (*StoreCurrencySettings, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(settings)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[StoreCurrencySettings](C.stateset_fx_update_settings(api.commerce.handle, cJSON))
}

func (api *CurrencyAPI) SetBaseCurrency(currency Currency) (*StoreCurrencySettings, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCur := C.CString(string(currency))
	defer C.free(unsafe.Pointer(cCur))
	return parseStorefrontJSON[StoreCurrencySettings](C.stateset_fx_set_base_currency(api.commerce.handle, cCur))
}

func (api *CurrencyAPI) EnableCurrencies(currencies []Currency) (*StoreCurrencySettings, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	payload, err := json.Marshal(currencies)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(string(payload))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[StoreCurrencySettings](C.stateset_fx_enable_currencies(api.commerce.handle, cJSON))
}

func (api *CurrencyAPI) IsEnabled(currency Currency) (bool, error) {
	if api.commerce.handle == nil {
		return false, ErrNullHandle
	}
	cCur := C.CString(string(currency))
	defer C.free(unsafe.Pointer(cCur))
	res := C.stateset_fx_is_enabled(api.commerce.handle, cCur)
	if res < 0 {
		return false, lastKernelError()
	}
	return res != 0, nil
}

func (api *CurrencyAPI) BaseCurrency() (Currency, error) {
	if api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	val, err := parseStorefrontJSON[Currency](C.stateset_fx_base_currency(api.commerce.handle))
	if err != nil {
		return "", err
	}
	return *val, nil
}

func (api *CurrencyAPI) EnabledCurrencies() ([]Currency, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSONArray[Currency](C.stateset_fx_enabled_currencies(api.commerce.handle))
}

func (api *CurrencyAPI) Format(amount string, currency Currency) (string, error) {
	if api.commerce.handle == nil {
		return "", ErrNullHandle
	}
	cAmount := C.CString(amount)
	cCur := C.CString(string(currency))
	defer C.free(unsafe.Pointer(cAmount))
	defer C.free(unsafe.Pointer(cCur))
	val, err := parseStorefrontJSON[string](C.stateset_fx_format(api.commerce.handle, cAmount, cCur))
	if err != nil {
		return "", err
	}
	return *val, nil
}

// =============================================================================
// AnalyticsAPI Completion Models & Methods (Exact-Decimal)
// =============================================================================

// AnalyticsDateRange specifies a custom UTC date range for analytics queries.
type AnalyticsDateRange struct {
	Start string `json:"start,omitempty"`
	End   string `json:"end,omitempty"`
}

// AnalyticsQuery configures period, granularity, and limits for analytics calls.
type AnalyticsQuery struct {
	Period          string              `json:"period,omitempty"`
	DateRange       *AnalyticsDateRange `json:"date_range,omitempty"`
	Granularity     string              `json:"granularity,omitempty"`
	Limit           *uint32             `json:"limit,omitempty"`
	ComparePrevious *bool               `json:"compare_previous,omitempty"`
}

// RevenueByPeriod represents revenue aggregated into a time bucket.
type RevenueByPeriod struct {
	Period      string `json:"period"`
	Revenue     string `json:"revenue"`
	OrderCount  uint64 `json:"order_count"`
	PeriodStart string `json:"period_start"`
}

// ProductPerformance compares a product's sales across periods.
type ProductPerformance struct {
	ProductID            string `json:"product_id"`
	SKU                  string `json:"sku"`
	Name                 string `json:"name"`
	UnitsSold            uint64 `json:"units_sold"`
	Revenue              string `json:"revenue"`
	PreviousUnitsSold    uint64 `json:"previous_units_sold"`
	PreviousRevenue      string `json:"previous_revenue"`
	UnitsGrowthPercent   string `json:"units_growth_percent"`
	RevenueGrowthPercent string `json:"revenue_growth_percent"`
}

// CustomerMetrics summarizes customer acquisition and lifetime value.
type CustomerMetrics struct {
	TotalCustomers           uint64  `json:"total_customers"`
	NewCustomers             uint64  `json:"new_customers"`
	ReturningCustomers       uint64  `json:"returning_customers"`
	AverageLifetimeValue     string  `json:"average_lifetime_value"`
	AverageOrdersPerCustomer string  `json:"average_orders_per_customer"`
	RetentionRatePercent     *string `json:"retention_rate_percent,omitempty"`
}

// InventoryHealth summarizes SKU stock health.
type InventoryHealth struct {
	TotalSKUs      uint64  `json:"total_skus"`
	InStockSKUs    uint64  `json:"in_stock_skus"`
	LowStockSKUs   uint64  `json:"low_stock_skus"`
	OutOfStockSKUs uint64  `json:"out_of_stock_skus"`
	TotalValue     string  `json:"total_value"`
	TurnoverRatio  *string `json:"turnover_ratio,omitempty"`
}

// LowStockItem describes a SKU below its stock threshold.
type LowStockItem struct {
	SKU               string  `json:"sku"`
	Name              string  `json:"name"`
	OnHand            string  `json:"on_hand"`
	Allocated         string  `json:"allocated"`
	Available         string  `json:"available"`
	ReorderPoint      *string `json:"reorder_point,omitempty"`
	AverageDailySales *string `json:"average_daily_sales,omitempty"`
	DaysOfStock       *string `json:"days_of_stock,omitempty"`
}

// InventoryMovement summarizes stock inflow and outflow per SKU.
type InventoryMovement struct {
	SKU           string `json:"sku"`
	Name          string `json:"name"`
	UnitsSold     uint64 `json:"units_sold"`
	UnitsReceived uint64 `json:"units_received"`
	UnitsReturned uint64 `json:"units_returned"`
	UnitsAdjusted int64  `json:"units_adjusted"`
	NetChange     int64  `json:"net_change"`
}

// OrderStatusBreakdown counts orders by lifecycle status.
type OrderStatusBreakdown struct {
	Pending    uint64 `json:"pending"`
	Confirmed  uint64 `json:"confirmed"`
	Processing uint64 `json:"processing"`
	Shipped    uint64 `json:"shipped"`
	Delivered  uint64 `json:"delivered"`
	Cancelled  uint64 `json:"cancelled"`
	Refunded   uint64 `json:"refunded"`
	Total      uint64 `json:"total"`
}

// FulfillmentMetrics summarizes order shipping and delivery speed.
type FulfillmentMetrics struct {
	AvgTimeToShipHours    *string `json:"avg_time_to_ship_hours,omitempty"`
	AvgTimeToDeliverHours *string `json:"avg_time_to_deliver_hours,omitempty"`
	OnTimeShippingPercent *string `json:"on_time_shipping_percent,omitempty"`
	OnTimeDeliveryPercent *string `json:"on_time_delivery_percent,omitempty"`
	ShippedToday          uint64  `json:"shipped_today"`
	AwaitingShipment      uint64  `json:"awaiting_shipment"`
}

// ReturnReasonCount counts returns by reason.
type ReturnReasonCount struct {
	Reason     string `json:"reason"`
	Count      uint64 `json:"count"`
	Percentage string `json:"percentage"`
}

// TopReturnedProduct identifies a frequently returned SKU.
type TopReturnedProduct struct {
	SKU               string `json:"sku"`
	Name              string `json:"name"`
	UnitsReturned     uint64 `json:"units_returned"`
	UnitsSold         uint64 `json:"units_sold"`
	ReturnRatePercent string `json:"return_rate_percent"`
}

// ReturnMetrics summarizes return volumes and rates.
type ReturnMetrics struct {
	TotalReturns        uint64               `json:"total_returns"`
	ReturnRatePercent   string               `json:"return_rate_percent"`
	TotalRefunded       string               `json:"total_refunded"`
	ByReason            []ReturnReasonCount  `json:"by_reason"`
	TopReturnedProducts []TopReturnedProduct `json:"top_returned_products"`
}

// DemandForecast projects future demand for a SKU.
type DemandForecast struct {
	SKU                    string  `json:"sku"`
	Name                   string  `json:"name"`
	AverageDailyDemand     string  `json:"average_daily_demand"`
	ForecastedDemand       string  `json:"forecasted_demand"`
	Confidence             string  `json:"confidence"`
	CurrentStock           string  `json:"current_stock"`
	DaysUntilStockout      *int32  `json:"days_until_stockout,omitempty"`
	RecommendedReorderQty  *string `json:"recommended_reorder_qty,omitempty"`
	RecommendedReorderDate *string `json:"recommended_reorder_date,omitempty"`
	Trend                  string  `json:"trend"`
}

// RevenueForecast projects future revenue with confidence bounds.
type RevenueForecast struct {
	Period            string `json:"period"`
	ForecastedRevenue string `json:"forecasted_revenue"`
	LowerBound        string `json:"lower_bound"`
	UpperBound        string `json:"upper_bound"`
	ConfidenceLevel   string `json:"confidence_level"`
	BasedOnPeriods    uint32 `json:"based_on_periods"`
}

func marshalAnalyticsQuery(query *AnalyticsQuery) (string, error) {
	if query == nil {
		return "{}", nil
	}
	payload, err := json.Marshal(query)
	if err != nil {
		return "", err
	}
	return string(payload), nil
}

func (api *AnalyticsAPI) RevenueByPeriod(query *AnalyticsQuery) ([]RevenueByPeriod, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	queryStr, err := marshalAnalyticsQuery(query)
	if err != nil {
		return nil, err
	}
	cQuery := C.CString(queryStr)
	defer C.free(unsafe.Pointer(cQuery))
	return parseStorefrontJSONArray[RevenueByPeriod](C.stateset_analytics_v2_revenue_by_period(api.commerce.handle, cQuery))
}

func (api *AnalyticsAPI) ProductPerformance(query *AnalyticsQuery) ([]ProductPerformance, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	queryStr, err := marshalAnalyticsQuery(query)
	if err != nil {
		return nil, err
	}
	cQuery := C.CString(queryStr)
	defer C.free(unsafe.Pointer(cQuery))
	return parseStorefrontJSONArray[ProductPerformance](C.stateset_analytics_v2_product_performance(api.commerce.handle, cQuery))
}

func (api *AnalyticsAPI) CustomerMetrics(query *AnalyticsQuery) (*CustomerMetrics, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	queryStr, err := marshalAnalyticsQuery(query)
	if err != nil {
		return nil, err
	}
	cQuery := C.CString(queryStr)
	defer C.free(unsafe.Pointer(cQuery))
	return parseStorefrontJSON[CustomerMetrics](C.stateset_analytics_v2_customer_metrics(api.commerce.handle, cQuery))
}

func (api *AnalyticsAPI) InventoryHealth() (*InventoryHealth, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	return parseStorefrontJSON[InventoryHealth](C.stateset_analytics_v2_inventory_health(api.commerce.handle))
}

func (api *AnalyticsAPI) LowStockItems(threshold *string) ([]LowStockItem, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	var cThreshold *C.char
	if threshold != nil && *threshold != "" {
		cThreshold = C.CString(*threshold)
		defer C.free(unsafe.Pointer(cThreshold))
	}
	return parseStorefrontJSONArray[LowStockItem](C.stateset_analytics_v2_low_stock_items(api.commerce.handle, cThreshold))
}

func (api *AnalyticsAPI) InventoryMovement(query *AnalyticsQuery) ([]InventoryMovement, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	queryStr, err := marshalAnalyticsQuery(query)
	if err != nil {
		return nil, err
	}
	cQuery := C.CString(queryStr)
	defer C.free(unsafe.Pointer(cQuery))
	return parseStorefrontJSONArray[InventoryMovement](C.stateset_analytics_v2_inventory_movement(api.commerce.handle, cQuery))
}

func (api *AnalyticsAPI) OrderStatusBreakdown(query *AnalyticsQuery) (*OrderStatusBreakdown, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	queryStr, err := marshalAnalyticsQuery(query)
	if err != nil {
		return nil, err
	}
	cQuery := C.CString(queryStr)
	defer C.free(unsafe.Pointer(cQuery))
	return parseStorefrontJSON[OrderStatusBreakdown](C.stateset_analytics_v2_order_status_breakdown(api.commerce.handle, cQuery))
}

func (api *AnalyticsAPI) FulfillmentMetrics(query *AnalyticsQuery) (*FulfillmentMetrics, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	queryStr, err := marshalAnalyticsQuery(query)
	if err != nil {
		return nil, err
	}
	cQuery := C.CString(queryStr)
	defer C.free(unsafe.Pointer(cQuery))
	return parseStorefrontJSON[FulfillmentMetrics](C.stateset_analytics_v2_fulfillment_metrics(api.commerce.handle, cQuery))
}

func (api *AnalyticsAPI) ReturnMetrics(query *AnalyticsQuery) (*ReturnMetrics, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	queryStr, err := marshalAnalyticsQuery(query)
	if err != nil {
		return nil, err
	}
	cQuery := C.CString(queryStr)
	defer C.free(unsafe.Pointer(cQuery))
	return parseStorefrontJSON[ReturnMetrics](C.stateset_analytics_v2_return_metrics(api.commerce.handle, cQuery))
}

func (api *AnalyticsAPI) DemandForecast(skus []string, daysAhead uint32) ([]DemandForecast, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	var cSKUs *C.char
	if len(skus) > 0 {
		payload, err := json.Marshal(skus)
		if err != nil {
			return nil, err
		}
		cSKUs = C.CString(string(payload))
		defer C.free(unsafe.Pointer(cSKUs))
	}
	return parseStorefrontJSONArray[DemandForecast](C.stateset_analytics_v2_demand_forecast(api.commerce.handle, cSKUs, C.int(daysAhead)))
}

func (api *AnalyticsAPI) RevenueForecast(periodsAhead uint32, granularity string) ([]RevenueForecast, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cGranularity := C.CString(granularity)
	defer C.free(unsafe.Pointer(cGranularity))
	return parseStorefrontJSONArray[RevenueForecast](C.stateset_analytics_v2_revenue_forecast(api.commerce.handle, C.int(periodsAhead), cGranularity))
}
