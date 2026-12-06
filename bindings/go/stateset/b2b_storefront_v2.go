package stateset

/*
#include <stdlib.h>

typedef void* StateSetHandle;

// General Ledger v2 Extensions (46/46 = 100%)
extern char* stateset_ledger_v2_create_journal_entry_as(StateSetHandle handle, const char* input_json, const char* actor);
extern char* stateset_ledger_v2_get_auto_posting_config(StateSetHandle handle);
extern char* stateset_ledger_v2_set_auto_posting_config(StateSetHandle handle, const char* input_json);
extern char* stateset_ledger_v2_revalue(StateSetHandle handle, const char* as_of_date, const char* base_currency);
extern char* stateset_ledger_v2_run_period_close(StateSetHandle handle, const char* period_id, const char* closed_by);
extern char* stateset_ledger_v2_reclose_period(StateSetHandle handle, const char* period_id, const char* closed_by);
extern char* stateset_ledger_v2_close_month(StateSetHandle handle, const char* period_id, const char* options_json);
extern char* stateset_ledger_v2_auto_post_invoice(StateSetHandle handle, const char* invoice_id);
extern char* stateset_ledger_v2_auto_post_payment_received(StateSetHandle handle, const char* payment_id);
extern char* stateset_ledger_v2_auto_post_bill(StateSetHandle handle, const char* bill_id);
extern char* stateset_ledger_v2_auto_post_bill_payment(StateSetHandle handle, const char* payment_id);
extern char* stateset_ledger_v2_auto_post_inventory_cost(StateSetHandle handle, const char* cost_transaction_id);
extern char* stateset_ledger_v2_auto_post_credit_memo(StateSetHandle handle, const char* credit_memo_id);
extern char* stateset_ledger_v2_auto_post_write_off(StateSetHandle handle, const char* write_off_id);
extern char* stateset_ledger_v2_get_account_transactions(StateSetHandle handle, const char* account_id, const char* filter_json);
extern char* stateset_ledger_v2_create_accounts_batch(StateSetHandle handle, const char* inputs_json);
extern char* stateset_ledger_v2_get_accounts_batch(StateSetHandle handle, const char* ids_json);

// Gift Cards, Store Credits & Loyalty Finish-Off (100% each)
extern int stateset_gift_card_v2_is_supported(StateSetHandle handle);
extern char* stateset_gift_card_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern int stateset_store_credit_v2_is_supported(StateSetHandle handle);
extern int stateset_loyalty_v2_is_supported(StateSetHandle handle);

// Promotions v2 Extensions (19/19 = 100%)
extern char* stateset_promotion_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_promotion_v2_validate_coupon(StateSetHandle handle, const char* code);
extern char* stateset_promotion_v2_apply(StateSetHandle handle, const char* request_json);
extern char* stateset_promotion_v2_record_usage(StateSetHandle handle, const char* input_json);
extern char* stateset_promotion_v2_list_usage(StateSetHandle handle, const char* filter_json);
extern char* stateset_promotion_v2_get_active(StateSetHandle handle);
extern int stateset_promotion_v2_is_valid(StateSetHandle handle, const char* id);
extern char* stateset_promotion_v2_add_condition(StateSetHandle handle, const char* promotion_id, const char* condition_json);

// Subscriptions v2 Extensions (35/35 = 100%)
extern char* stateset_sub_v2_update_plan(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_sub_v2_enroll_paid_membership(StateSetHandle handle, const char* payment_id, const char* plan_id);
extern char* stateset_sub_v2_record_paid_renewal(StateSetHandle handle, const char* receipt_json);
extern char* stateset_sub_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_sub_v2_create_billing_cycle(StateSetHandle handle, const char* subscription_id, int cycle_number, const char* period_start, const char* period_end);
extern char* stateset_sub_v2_create_claimed_billing_cycle(StateSetHandle handle, const char* worker_id, const char* subscription_id, int cycle_number, const char* period_start, const char* period_end);
extern char* stateset_sub_v2_get_billing_cycle(StateSetHandle handle, const char* id);
extern char* stateset_sub_v2_list_billing_cycles(StateSetHandle handle, const char* filter_json);
extern char* stateset_sub_v2_update_billing_cycle_status(StateSetHandle handle, const char* id, const char* status);
extern char* stateset_sub_v2_mark_cycle_paid(StateSetHandle handle, const char* id);
extern char* stateset_sub_v2_mark_cycle_failed(StateSetHandle handle, const char* id);
extern char* stateset_sub_v2_get_events(StateSetHandle handle, const char* subscription_id);
extern char* stateset_sub_v2_get_active_plans(StateSetHandle handle);
extern char* stateset_sub_v2_get_customer_subscriptions(StateSetHandle handle, const char* customer_id);
extern char* stateset_sub_v2_get_active_customer_subscriptions(StateSetHandle handle, const char* customer_id);
extern int stateset_sub_v2_is_active(StateSetHandle handle, const char* id);
extern int stateset_sub_v2_is_in_trial(StateSetHandle handle, const char* id);
extern char* stateset_sub_v2_get_due_for_billing(StateSetHandle handle, const char* before);
extern char* stateset_sub_v2_claim_due_for_billing(StateSetHandle handle, unsigned int limit, const char* worker_id, long long lease_secs, const char* now);
extern int stateset_sub_v2_release_billing_claim(StateSetHandle handle, const char* id, const char* worker_id);
extern char* stateset_sub_v2_get_trials_ending(StateSetHandle handle, long long within_days);

// Routed Card Payments
extern char* stateset_pay_route_card(StateSetHandle handle, const char* input_json);

// Payment Obligations (8/8 = 100%)
extern int stateset_pay_obl_is_supported(StateSetHandle handle);
extern char* stateset_pay_obl_create(StateSetHandle handle, const char* input_json);
extern char* stateset_pay_obl_get(StateSetHandle handle, const char* id);
extern char* stateset_pay_obl_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_pay_obl_record_payment(StateSetHandle handle, const char* id, const char* amount);
extern char* stateset_pay_obl_set_status(StateSetHandle handle, const char* id, const char* status);
extern char* stateset_pay_obl_link_bill(StateSetHandle handle, const char* id, const char* bill_id);
extern char* stateset_pay_obl_dashboard(StateSetHandle handle, const char* today);

// Prepayments (8/8 = 100%)
extern int stateset_prepay_is_supported(StateSetHandle handle);
extern char* stateset_prepay_create(StateSetHandle handle, const char* input_json);
extern char* stateset_prepay_get(StateSetHandle handle, const char* id);
extern char* stateset_prepay_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_prepay_apply(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_prepay_list_applications(StateSetHandle handle, const char* id);
extern char* stateset_prepay_reverse_application(StateSetHandle handle, const char* id, const char* application_id);
extern char* stateset_prepay_refund(StateSetHandle handle, const char* id);

// Vendor Credits (8/8 = 100%)
extern int stateset_vcred_is_supported(StateSetHandle handle);
extern char* stateset_vcred_create(StateSetHandle handle, const char* input_json);
extern char* stateset_vcred_get(StateSetHandle handle, const char* id);
extern char* stateset_vcred_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_vcred_apply(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_vcred_list_applications(StateSetHandle handle, const char* id);
extern char* stateset_vcred_reverse_application(StateSetHandle handle, const char* id, const char* application_id);
extern char* stateset_vcred_cancel(StateSetHandle handle, const char* id);

// Vendor Returns (7/7 = 100%)
extern int stateset_vret_is_supported(StateSetHandle handle);
extern char* stateset_vret_create(StateSetHandle handle, const char* input_json);
extern char* stateset_vret_get(StateSetHandle handle, const char* id);
extern char* stateset_vret_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_vret_submit(StateSetHandle handle, const char* id);
extern char* stateset_vret_process(StateSetHandle handle, const char* id, int generate_credit);
extern char* stateset_vret_cancel(StateSetHandle handle, const char* id);
*/
import "C"

import (
	"encoding/json"
	"unsafe"
)

// =============================================================================
// General Ledger v2 Models & Extensions (46/46 = 100%)
// =============================================================================

// AutoPostingConfig represents automatic GL posting account mappings.
type AutoPostingConfig struct {
	ID                                string  `json:"id"`
	ConfigName                        string  `json:"config_name"`
	CashAccountID                     string  `json:"cash_account_id"`
	AccountsReceivableAccountID       string  `json:"accounts_receivable_account_id"`
	InventoryAccountID                string  `json:"inventory_account_id"`
	AccountsPayableAccountID          string  `json:"accounts_payable_account_id"`
	UnearnedRevenueAccountID          *string `json:"unearned_revenue_account_id,omitempty"`
	SalesRevenueAccountID             string  `json:"sales_revenue_account_id"`
	ShippingRevenueAccountID          *string `json:"shipping_revenue_account_id,omitempty"`
	SalesTaxPayableAccountID          *string `json:"sales_tax_payable_account_id,omitempty"`
	GoodsReceivedNotInvoicedAccountID *string `json:"goods_received_not_invoiced_account_id,omitempty"`
	InventoryAdjustmentAccountID      *string `json:"inventory_adjustment_account_id,omitempty"`
	WorkInProgressAccountID           *string `json:"work_in_progress_account_id,omitempty"`
	CogsAccountID                     string  `json:"cogs_account_id"`
	BadDebtExpenseAccountID           *string `json:"bad_debt_expense_account_id,omitempty"`
	FxGainLossAccountID               *string `json:"fx_gain_loss_account_id,omitempty"`
	AutoPostDepreciation              bool    `json:"auto_post_depreciation"`
	AutoPostRevenueRecognition        bool    `json:"auto_post_revenue_recognition"`
	IsActive                          bool    `json:"is_active"`
	CreatedAt                         string  `json:"created_at"`
	UpdatedAt                         string  `json:"updated_at"`
}

// CreateAutoPostingConfigInput configures automatic GL postings.
type CreateAutoPostingConfigInput struct {
	ConfigName                        string  `json:"config_name"`
	CashAccountID                     string  `json:"cash_account_id"`
	AccountsReceivableAccountID       string  `json:"accounts_receivable_account_id"`
	InventoryAccountID                string  `json:"inventory_account_id"`
	AccountsPayableAccountID          string  `json:"accounts_payable_account_id"`
	UnearnedRevenueAccountID          *string `json:"unearned_revenue_account_id,omitempty"`
	SalesRevenueAccountID             string  `json:"sales_revenue_account_id"`
	ShippingRevenueAccountID          *string `json:"shipping_revenue_account_id,omitempty"`
	SalesTaxPayableAccountID          *string `json:"sales_tax_payable_account_id,omitempty"`
	GoodsReceivedNotInvoicedAccountID *string `json:"goods_received_not_invoiced_account_id,omitempty"`
	InventoryAdjustmentAccountID      *string `json:"inventory_adjustment_account_id,omitempty"`
	WorkInProgressAccountID           *string `json:"work_in_progress_account_id,omitempty"`
	CogsAccountID                     string  `json:"cogs_account_id"`
	BadDebtExpenseAccountID           *string `json:"bad_debt_expense_account_id,omitempty"`
	FxGainLossAccountID               *string `json:"fx_gain_loss_account_id,omitempty"`
	AutoPostDepreciation              bool    `json:"auto_post_depreciation,omitempty"`
	AutoPostRevenueRecognition        bool    `json:"auto_post_revenue_recognition,omitempty"`
}

// RevaluationLine represents one account's FX revaluation calculation.
type RevaluationLine struct {
	AccountID          string `json:"account_id"`
	AccountNumber      string `json:"account_number"`
	AccountName        string `json:"account_name"`
	Currency           string `json:"currency"`
	NormalBalance      string `json:"normal_balance"`
	ForeignBalance     string `json:"foreign_balance"`
	CarryingValue      string `json:"carrying_value"`
	Rate               string `json:"rate"`
	RevaluedValue      string `json:"revalued_value"`
	Adjustment         string `json:"adjustment"`
	UnrealizedGainLoss string `json:"unrealized_gain_loss"`
}

// RevaluationResult represents the outcome of period-end FX revaluation.
type RevaluationResult struct {
	AsOfDate                string            `json:"as_of_date"`
	BaseCurrency            string            `json:"base_currency"`
	TotalUnrealizedGainLoss string            `json:"total_unrealized_gain_loss"`
	Lines                   []RevaluationLine `json:"lines"`
	JournalEntry            *JournalEntry     `json:"journal_entry,omitempty"`
}

// CloseMonthOptions controls month-end close execution.
type CloseMonthOptions struct {
	DryRun                 bool    `json:"dry_run,omitempty"`
	SkipDepreciation       bool    `json:"skip_depreciation,omitempty"`
	SkipRevenueRecognition bool    `json:"skip_revenue_recognition,omitempty"`
	SkipFxRevaluation      bool    `json:"skip_fx_revaluation,omitempty"`
	SkipPeriodClose        bool    `json:"skip_period_close,omitempty"`
	FailOnWarnings         bool    `json:"fail_on_warnings,omitempty"`
	ClosedBy               *string `json:"closed_by,omitempty"`
}

// CloseMonthStepReport summarizes one step of month-end close.
type CloseMonthStepReport struct {
	Status          string   `json:"status"`
	EntryCount      uint64   `json:"entry_count"`
	TotalAmount     string   `json:"total_amount"`
	Warnings        []string `json:"warnings"`
	FailedItemCount uint64   `json:"failed_item_count"`
}

// CloseMonthReport summarizes a full month-end close run.
type CloseMonthReport struct {
	PeriodID           string               `json:"period_id"`
	PeriodName         string               `json:"period_name"`
	DryRun             bool                 `json:"dry_run"`
	Depreciation       CloseMonthStepReport `json:"depreciation"`
	RevenueRecognition CloseMonthStepReport `json:"revenue_recognition"`
	FxRevaluation      CloseMonthStepReport `json:"fx_revaluation"`
	PeriodClose        CloseMonthStepReport `json:"period_close"`
	ClosingEntry       *JournalEntry        `json:"closing_entry,omitempty"`
	PeriodStatus       string               `json:"period_status"`
}

// GlAccountBatchResult represents batch account creation results.
type GlAccountBatchResult struct {
	Succeeded    []GlAccount  `json:"succeeded"`
	Failed       []BatchError `json:"failed"`
	TotalCount   int          `json:"total_count"`
	SuccessCount int          `json:"success_count"`
	FailureCount int          `json:"failure_count"`
}

// CreateJournalEntryAs creates a journal entry attributing auto-posting to an authenticated actor.
func (api *GeneralLedgerAPI) CreateJournalEntryAs(input CreateJournalEntryInput, actor string) (*JournalEntry, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	cActor := C.CString(actor)
	defer C.free(unsafe.Pointer(cJSON))
	defer C.free(unsafe.Pointer(cActor))
	return parseStorefrontJSON[JournalEntry](C.stateset_ledger_v2_create_journal_entry_as(api.commerce.handle, cJSON, cActor))
}

// GetAutoPostingConfig returns the active auto-posting configuration, if any.
func (api *GeneralLedgerAPI) GetAutoPostingConfig() (*AutoPostingConfig, error) {
	return parseOptionalStorefrontJSON[AutoPostingConfig](C.stateset_ledger_v2_get_auto_posting_config(api.commerce.handle))
}

// SetAutoPostingConfig saves the automatic GL posting configuration.
func (api *GeneralLedgerAPI) SetAutoPostingConfig(input CreateAutoPostingConfigInput) (*AutoPostingConfig, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[AutoPostingConfig](C.stateset_ledger_v2_set_auto_posting_config(api.commerce.handle, cJSON))
}

// Revalue revalues foreign-currency posting accounts as of a YYYY-MM-DD date.
func (api *GeneralLedgerAPI) Revalue(asOfDate string, baseCurrency *string) (*RevaluationResult, error) {
	cDate := C.CString(asOfDate)
	defer C.free(unsafe.Pointer(cDate))
	var cCur *C.char
	if baseCurrency != nil {
		cCur = C.CString(*baseCurrency)
		defer C.free(unsafe.Pointer(cCur))
	}
	return parseStorefrontJSON[RevaluationResult](C.stateset_ledger_v2_revalue(api.commerce.handle, cDate, cCur))
}

// RunPeriodClose runs period close, sweeping revenue/expense into retained earnings.
func (api *GeneralLedgerAPI) RunPeriodClose(periodID, closedBy string) (*JournalEntry, error) {
	cID := C.CString(periodID)
	cBy := C.CString(closedBy)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cBy))
	return parseStorefrontJSON[JournalEntry](C.stateset_ledger_v2_run_period_close(api.commerce.handle, cID, cBy))
}

// ReclosePeriod voids any standing closing entry and re-closes a reopened period.
func (api *GeneralLedgerAPI) ReclosePeriod(periodID, closedBy string) (*JournalEntry, error) {
	cID := C.CString(periodID)
	cBy := C.CString(closedBy)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cBy))
	return parseStorefrontJSON[JournalEntry](C.stateset_ledger_v2_reclose_period(api.commerce.handle, cID, cBy))
}

// CloseMonth orchestrates month-end depreciation, revenue recognition, FX revaluation, and period close.
func (api *GeneralLedgerAPI) CloseMonth(periodID string, options *CloseMonthOptions) (*CloseMonthReport, error) {
	payload, err := marshalCoreV2OptionalJSON(options)
	if err != nil {
		return nil, err
	}
	cID := C.CString(periodID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CloseMonthReport](C.stateset_ledger_v2_close_month(api.commerce.handle, cID, cJSON))
}

// AutoPostInvoice automatically posts a customer invoice to the general ledger.
func (api *GeneralLedgerAPI) AutoPostInvoice(invoiceID string) (*JournalEntry, error) {
	cID := C.CString(invoiceID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[JournalEntry](C.stateset_ledger_v2_auto_post_invoice(api.commerce.handle, cID))
}

// AutoPostPaymentReceived automatically posts a customer payment receipt to the general ledger.
func (api *GeneralLedgerAPI) AutoPostPaymentReceived(paymentID string) (*JournalEntry, error) {
	cID := C.CString(paymentID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[JournalEntry](C.stateset_ledger_v2_auto_post_payment_received(api.commerce.handle, cID))
}

// AutoPostBill automatically posts a supplier bill to the general ledger.
func (api *GeneralLedgerAPI) AutoPostBill(billID string) (*JournalEntry, error) {
	cID := C.CString(billID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[JournalEntry](C.stateset_ledger_v2_auto_post_bill(api.commerce.handle, cID))
}

// AutoPostBillPayment automatically posts a supplier bill payment to the general ledger.
func (api *GeneralLedgerAPI) AutoPostBillPayment(paymentID string) (*JournalEntry, error) {
	cID := C.CString(paymentID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[JournalEntry](C.stateset_ledger_v2_auto_post_bill_payment(api.commerce.handle, cID))
}

// AutoPostInventoryCost automatically posts an inventory cost transaction (COGS) to the general ledger.
func (api *GeneralLedgerAPI) AutoPostInventoryCost(costTransactionID string) (*JournalEntry, error) {
	cID := C.CString(costTransactionID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[JournalEntry](C.stateset_ledger_v2_auto_post_inventory_cost(api.commerce.handle, cID))
}

// AutoPostCreditMemo automatically posts a customer credit memo to the general ledger.
func (api *GeneralLedgerAPI) AutoPostCreditMemo(creditMemoID string) (*JournalEntry, error) {
	cID := C.CString(creditMemoID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[JournalEntry](C.stateset_ledger_v2_auto_post_credit_memo(api.commerce.handle, cID))
}

// AutoPostWriteOff automatically posts a customer AR write-off to the general ledger.
func (api *GeneralLedgerAPI) AutoPostWriteOff(writeOffID string) (*JournalEntry, error) {
	cID := C.CString(writeOffID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[JournalEntry](C.stateset_ledger_v2_auto_post_write_off(api.commerce.handle, cID))
}

// GetAccountTransactions returns journal entry lines for an account matching an optional filter.
func (api *GeneralLedgerAPI) GetAccountTransactions(accountID string, filter map[string]any) ([]JournalEntryLine, error) {
	payload, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cID := C.CString(accountID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[JournalEntryLine](C.stateset_ledger_v2_get_account_transactions(api.commerce.handle, cID, cJSON))
}

// CreateAccountsBatch creates multiple GL accounts in a batch.
func (api *GeneralLedgerAPI) CreateAccountsBatch(inputs []CreateGlAccountInput) (*GlAccountBatchResult, error) {
	payload, err := marshalCoreV2JSON(inputs)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[GlAccountBatchResult](C.stateset_ledger_v2_create_accounts_batch(api.commerce.handle, cJSON))
}

// GetAccountsBatch retrieves multiple GL accounts by IDs.
func (api *GeneralLedgerAPI) GetAccountsBatch(ids []string) ([]GlAccount, error) {
	payload, err := marshalCoreV2JSON(ids)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[GlAccount](C.stateset_ledger_v2_get_accounts_batch(api.commerce.handle, cJSON))
}

// =============================================================================
// Gift Cards, Store Credits & Loyalty Finish-Off (100% each)
// =============================================================================

// UpdateGiftCardInput defines partial updates for a gift card.
type UpdateGiftCardInput struct {
	Status         *string `json:"status,omitempty"`
	RecipientEmail *string `json:"recipient_email,omitempty"`
	ExpiresAt      *string `json:"expires_at,omitempty"`
	ClearExpiresAt *bool   `json:"clear_expires_at,omitempty"`
}

// IsSupported reports whether gift cards are supported by the active backend.
func (api *GiftCardsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_gift_card_v2_is_supported(api.commerce.handle))
}

// Update updates a gift card's status, recipient email, or expiration.
func (api *GiftCardsAPI) Update(id string, input UpdateGiftCardInput) (*GiftCard, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[GiftCard](C.stateset_gift_card_v2_update(api.commerce.handle, cID, cJSON))
}

// IsSupported reports whether store credits are supported by the active backend.
func (api *StoreCreditsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_store_credit_v2_is_supported(api.commerce.handle))
}

// IsSupported reports whether loyalty programs are supported by the active backend.
func (api *LoyaltyAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_loyalty_v2_is_supported(api.commerce.handle))
}

// =============================================================================
// Promotions v2 Models & Extensions (19/19 = 100%)
// =============================================================================

// UpdatePromotionInput defines partial updates for a promotion.
type UpdatePromotionInput struct {
	Name              *string         `json:"name,omitempty"`
	Description       *string         `json:"description,omitempty"`
	InternalNotes     *string         `json:"internal_notes,omitempty"`
	Status            *string         `json:"status,omitempty"`
	PercentageOff     *string         `json:"percentage_off,omitempty"`
	FixedAmountOff    *string         `json:"fixed_amount_off,omitempty"`
	MaxDiscountAmount *string         `json:"max_discount_amount,omitempty"`
	StartsAt          *string         `json:"starts_at,omitempty"`
	EndsAt            *string         `json:"ends_at,omitempty"`
	TotalUsageLimit   *int32          `json:"total_usage_limit,omitempty"`
	PerCustomerLimit  *int32          `json:"per_customer_limit,omitempty"`
	Priority          *int32          `json:"priority,omitempty"`
	Metadata          json.RawMessage `json:"metadata,omitempty"`
}

// PromotionLineItemInput describes one cart/order line for promotion evaluation.
type PromotionLineItemInput struct {
	ID          string   `json:"id"`
	ProductID   *string  `json:"product_id,omitempty"`
	VariantID   *string  `json:"variant_id,omitempty"`
	SKU         *string  `json:"sku,omitempty"`
	CategoryIDs []string `json:"category_ids,omitempty"`
	Quantity    int32    `json:"quantity"`
	UnitPrice   string   `json:"unit_price"`
	LineTotal   string   `json:"line_total"`
}

// ApplyPromotionsRequest evaluates active and coupon promotions against an order or cart snapshot.
type ApplyPromotionsRequest struct {
	CartID          *string                  `json:"cart_id,omitempty"`
	CustomerID      *string                  `json:"customer_id,omitempty"`
	CouponCodes     []string                 `json:"coupon_codes,omitempty"`
	LineItems       []PromotionLineItemInput `json:"line_items,omitempty"`
	Subtotal        string                   `json:"subtotal"`
	ShippingAmount  string                   `json:"shipping_amount,omitempty"`
	ShippingCountry *string                  `json:"shipping_country,omitempty"`
	ShippingState   *string                  `json:"shipping_state,omitempty"`
	Currency        string                   `json:"currency,omitempty"`
	IsFirstOrder    bool                     `json:"is_first_order,omitempty"`
}

// RecordPromotionUsageInput records a promotion redemption in the usage ledger.
type RecordPromotionUsageInput struct {
	PromotionID    string  `json:"promotion_id"`
	CouponID       *string `json:"coupon_id,omitempty"`
	CustomerID     *string `json:"customer_id,omitempty"`
	OrderID        *string `json:"order_id,omitempty"`
	CartID         *string `json:"cart_id,omitempty"`
	DiscountAmount string  `json:"discount_amount"`
	Currency       string  `json:"currency,omitempty"`
}

// PromotionUsage represents one promotion redemption entry.
type PromotionUsage struct {
	ID             string  `json:"id"`
	PromotionID    string  `json:"promotion_id"`
	CouponID       *string `json:"coupon_id,omitempty"`
	CustomerID     *string `json:"customer_id,omitempty"`
	OrderID        *string `json:"order_id,omitempty"`
	CartID         *string `json:"cart_id,omitempty"`
	DiscountAmount string  `json:"discount_amount"`
	Currency       string  `json:"currency"`
	UsedAt         string  `json:"used_at"`
}

// PromotionUsageFilter filters promotion usage ledger queries.
type PromotionUsageFilter struct {
	PromotionID *string `json:"promotion_id,omitempty"`
	CouponID    *string `json:"coupon_id,omitempty"`
	CustomerID  *string `json:"customer_id,omitempty"`
	OrderID     *string `json:"order_id,omitempty"`
	CartID      *string `json:"cart_id,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// CreatePromotionConditionInput defines a condition attached to a promotion.
type CreatePromotionConditionInput struct {
	ConditionType string `json:"condition_type"`
	Operator      string `json:"operator"`
	Value         string `json:"value"`
	IsRequired    *bool  `json:"is_required,omitempty"`
}

// Update updates a promotion by ID.
func (api *PromotionsAPI) Update(id string, input UpdatePromotionInput) (*Promotion, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Promotion](C.stateset_promotion_v2_update(api.commerce.handle, cID, cJSON))
}

// ValidateCoupon checks whether a coupon code and its parent promotion are currently redeemable.
func (api *PromotionsAPI) ValidateCoupon(code string) (*CouponCode, error) {
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[CouponCode](C.stateset_promotion_v2_validate_coupon(api.commerce.handle, cCode))
}

// Apply evaluates applicable promotions against a pricing request.
func (api *PromotionsAPI) Apply(request ApplyPromotionsRequest) (json.RawMessage, error) {
	payload, err := marshalCoreV2JSON(request)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	res, err := parseStorefrontJSON[json.RawMessage](C.stateset_promotion_v2_apply(api.commerce.handle, cJSON))
	if err != nil {
		return nil, err
	}
	return *res, nil
}

// RecordUsage records a promotion redemption in the audit ledger.
func (api *PromotionsAPI) RecordUsage(input RecordPromotionUsageInput) (*PromotionUsage, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PromotionUsage](C.stateset_promotion_v2_record_usage(api.commerce.handle, cJSON))
}

// ListUsage lists promotion redemption ledger entries.
func (api *PromotionsAPI) ListUsage(filter *PromotionUsageFilter) ([]PromotionUsage, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PromotionUsage](C.stateset_promotion_v2_list_usage(api.commerce.handle, cJSON))
}

// GetActive returns all currently active promotions.
func (api *PromotionsAPI) GetActive() ([]Promotion, error) {
	return parseStorefrontJSONArray[Promotion](C.stateset_promotion_v2_get_active(api.commerce.handle))
}

// IsValid reports whether a promotion is currently active and valid.
func (api *PromotionsAPI) IsValid(id string) (bool, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Bool(C.stateset_promotion_v2_is_valid(api.commerce.handle, cID))
}

// AddCondition attaches a validated condition to an existing promotion.
func (api *PromotionsAPI) AddCondition(promotionID string, condition CreatePromotionConditionInput) (*Promotion, error) {
	payload, err := marshalCoreV2JSON(condition)
	if err != nil {
		return nil, err
	}
	cID := C.CString(promotionID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Promotion](C.stateset_promotion_v2_add_condition(api.commerce.handle, cID, cJSON))
}

// =============================================================================
// Subscriptions v2 Models & Extensions (35/35 = 100%)
// =============================================================================

// UpdateSubscriptionPlanInput defines partial updates for a subscription plan.
type UpdateSubscriptionPlanInput struct {
	Name                       *string         `json:"name,omitempty"`
	Description                *string         `json:"description,omitempty"`
	Status                     *string         `json:"status,omitempty"`
	Price                      *string         `json:"price,omitempty"`
	SetupFee                   *string         `json:"setup_fee,omitempty"`
	TrialDays                  *int32          `json:"trial_days,omitempty"`
	TrialRequiresPaymentMethod *bool           `json:"trial_requires_payment_method,omitempty"`
	MinCycles                  *int32          `json:"min_cycles,omitempty"`
	MaxCycles                  *int32          `json:"max_cycles,omitempty"`
	DiscountPercent            *string         `json:"discount_percent,omitempty"`
	DiscountAmount             *string         `json:"discount_amount,omitempty"`
	Metadata                   json.RawMessage `json:"metadata,omitempty"`
}

// UpdateSubscriptionInput defines partial updates for a subscription.
type UpdateSubscriptionInput struct {
	Status          *string         `json:"status,omitempty"`
	Price           *string         `json:"price,omitempty"`
	PaymentMethodID *string         `json:"payment_method_id,omitempty"`
	ShippingAddress *Address        `json:"shipping_address,omitempty"`
	BillingAddress  *Address        `json:"billing_address,omitempty"`
	NextBillingDate *string         `json:"next_billing_date,omitempty"`
	DiscountPercent *string         `json:"discount_percent,omitempty"`
	DiscountAmount  *string         `json:"discount_amount,omitempty"`
	CouponCode      *string         `json:"coupon_code,omitempty"`
	Metadata        json.RawMessage `json:"metadata,omitempty"`
}

// PaidMembershipRenewalInput records an externally collected membership renewal period.
type PaidMembershipRenewalInput struct {
	SubscriptionID string `json:"subscription_id"`
	PaymentID      string `json:"payment_id"`
	InvoiceKey     string `json:"invoice_key"`
	PeriodStart    string `json:"period_start"`
	PeriodEnd      string `json:"period_end"`
	Tax            string `json:"tax,omitempty"`
}

// BillingCycle represents one billing period on a subscription.
type BillingCycle struct {
	ID             string  `json:"id"`
	SubscriptionID string  `json:"subscription_id"`
	CycleNumber    int32   `json:"cycle_number"`
	Status         string  `json:"status"`
	PeriodStart    string  `json:"period_start"`
	PeriodEnd      string  `json:"period_end"`
	BilledAt       *string `json:"billed_at,omitempty"`
	Subtotal       string  `json:"subtotal"`
	Discount       string  `json:"discount"`
	Tax            string  `json:"tax"`
	Total          string  `json:"total"`
	Currency       string  `json:"currency"`
	PaymentID      *string `json:"payment_id,omitempty"`
	OrderID        *string `json:"order_id,omitempty"`
	InvoiceID      *string `json:"invoice_id,omitempty"`
	FailureReason  *string `json:"failure_reason,omitempty"`
	RetryCount     int32   `json:"retry_count"`
	NextRetryAt    *string `json:"next_retry_at,omitempty"`
	CreatedAt      string  `json:"created_at"`
	UpdatedAt      string  `json:"updated_at"`
}

// BillingCycleFilter filters billing cycle queries.
type BillingCycleFilter struct {
	SubscriptionID *string `json:"subscription_id,omitempty"`
	Status         *string `json:"status,omitempty"`
	FromDate       *string `json:"from_date,omitempty"`
	ToDate         *string `json:"to_date,omitempty"`
	Limit          *uint32 `json:"limit,omitempty"`
	Offset         *uint32 `json:"offset,omitempty"`
}

// SubscriptionEvent represents one audit log event on a subscription.
type SubscriptionEvent struct {
	ID             string          `json:"id"`
	SubscriptionID string          `json:"subscription_id"`
	EventType      string          `json:"event_type"`
	Description    string          `json:"description"`
	Data           json.RawMessage `json:"data,omitempty"`
	TriggeredBy    *string         `json:"triggered_by,omitempty"`
	CreatedAt      string          `json:"created_at"`
}

// UpdatePlan updates a subscription plan by ID.
func (api *SubscriptionsAPI) UpdatePlan(id string, input UpdateSubscriptionPlanInput) (*SubscriptionPlan, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SubscriptionPlan](C.stateset_sub_v2_update_plan(api.commerce.handle, cID, cJSON))
}

// EnrollPaidMembership idempotently enrolls the owner of a settled order payment for a plan.
func (api *SubscriptionsAPI) EnrollPaidMembership(paymentID, planID string) (*Subscription, error) {
	cPay := C.CString(paymentID)
	cPlan := C.CString(planID)
	defer C.free(unsafe.Pointer(cPay))
	defer C.free(unsafe.Pointer(cPlan))
	return parseStorefrontJSON[Subscription](C.stateset_sub_v2_enroll_paid_membership(api.commerce.handle, cPay, cPlan))
}

// RecordPaidRenewal records a processor-collected membership renewal period.
func (api *SubscriptionsAPI) RecordPaidRenewal(receipt PaidMembershipRenewalInput) (*BillingCycle, error) {
	payload, err := marshalCoreV2JSON(receipt)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BillingCycle](C.stateset_sub_v2_record_paid_renewal(api.commerce.handle, cJSON))
}

// Update updates a subscription by ID.
func (api *SubscriptionsAPI) Update(id string, input UpdateSubscriptionInput) (*Subscription, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Subscription](C.stateset_sub_v2_update(api.commerce.handle, cID, cJSON))
}

// CreateBillingCycle creates a billing cycle for a subscription (RFC3339 period bounds).
func (api *SubscriptionsAPI) CreateBillingCycle(subscriptionID string, cycleNumber int32, periodStart, periodEnd string) (*BillingCycle, error) {
	cID := C.CString(subscriptionID)
	cStart := C.CString(periodStart)
	cEnd := C.CString(periodEnd)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cStart))
	defer C.free(unsafe.Pointer(cEnd))
	return parseStorefrontJSON[BillingCycle](C.stateset_sub_v2_create_billing_cycle(api.commerce.handle, cID, C.int(cycleNumber), cStart, cEnd))
}

// CreateClaimedBillingCycle creates a billing cycle while holding a worker billing lease.
func (api *SubscriptionsAPI) CreateClaimedBillingCycle(workerID, subscriptionID string, cycleNumber int32, periodStart, periodEnd string) (*BillingCycle, error) {
	cWorker := C.CString(workerID)
	cID := C.CString(subscriptionID)
	cStart := C.CString(periodStart)
	cEnd := C.CString(periodEnd)
	defer C.free(unsafe.Pointer(cWorker))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cStart))
	defer C.free(unsafe.Pointer(cEnd))
	return parseStorefrontJSON[BillingCycle](C.stateset_sub_v2_create_claimed_billing_cycle(api.commerce.handle, cWorker, cID, C.int(cycleNumber), cStart, cEnd))
}

// GetBillingCycle retrieves a billing cycle by ID.
func (api *SubscriptionsAPI) GetBillingCycle(id string) (*BillingCycle, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[BillingCycle](C.stateset_sub_v2_get_billing_cycle(api.commerce.handle, cID))
}

// ListBillingCycles lists billing cycles matching an optional filter.
func (api *SubscriptionsAPI) ListBillingCycles(filter *BillingCycleFilter) ([]BillingCycle, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[BillingCycle](C.stateset_sub_v2_list_billing_cycles(api.commerce.handle, cJSON))
}

// UpdateBillingCycleStatus updates the status of a billing cycle.
func (api *SubscriptionsAPI) UpdateBillingCycleStatus(id, status string) (*BillingCycle, error) {
	cID := C.CString(id)
	cStatus := C.CString(status)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cStatus))
	return parseStorefrontJSON[BillingCycle](C.stateset_sub_v2_update_billing_cycle_status(api.commerce.handle, cID, cStatus))
}

// MarkCyclePaid marks a billing cycle as paid.
func (api *SubscriptionsAPI) MarkCyclePaid(id string) (*BillingCycle, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[BillingCycle](C.stateset_sub_v2_mark_cycle_paid(api.commerce.handle, cID))
}

// MarkCycleFailed marks a billing cycle as failed.
func (api *SubscriptionsAPI) MarkCycleFailed(id string) (*BillingCycle, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[BillingCycle](C.stateset_sub_v2_mark_cycle_failed(api.commerce.handle, cID))
}

// GetEvents returns audit log events for a subscription.
func (api *SubscriptionsAPI) GetEvents(subscriptionID string) ([]SubscriptionEvent, error) {
	cID := C.CString(subscriptionID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[SubscriptionEvent](C.stateset_sub_v2_get_events(api.commerce.handle, cID))
}

// GetActivePlans returns all active subscription plans.
func (api *SubscriptionsAPI) GetActivePlans() ([]SubscriptionPlan, error) {
	return parseStorefrontJSONArray[SubscriptionPlan](C.stateset_sub_v2_get_active_plans(api.commerce.handle))
}

// GetCustomerSubscriptions returns all subscriptions for a customer.
func (api *SubscriptionsAPI) GetCustomerSubscriptions(customerID string) ([]Subscription, error) {
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Subscription](C.stateset_sub_v2_get_customer_subscriptions(api.commerce.handle, cID))
}

// GetActiveCustomerSubscriptions returns active subscriptions for a customer.
func (api *SubscriptionsAPI) GetActiveCustomerSubscriptions(customerID string) ([]Subscription, error) {
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Subscription](C.stateset_sub_v2_get_active_customer_subscriptions(api.commerce.handle, cID))
}

// IsActive reports whether a subscription is currently active.
func (api *SubscriptionsAPI) IsActive(id string) (bool, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Bool(C.stateset_sub_v2_is_active(api.commerce.handle, cID))
}

// IsInTrial reports whether a subscription is currently in trial.
func (api *SubscriptionsAPI) IsInTrial(id string) (bool, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Bool(C.stateset_sub_v2_is_in_trial(api.commerce.handle, cID))
}

// GetDueForBilling returns subscriptions due for billing on or before an RFC3339 timestamp.
func (api *SubscriptionsAPI) GetDueForBilling(beforeRFC3339 string) ([]Subscription, error) {
	cBefore := C.CString(beforeRFC3339)
	defer C.free(unsafe.Pointer(cBefore))
	return parseStorefrontJSONArray[Subscription](C.stateset_sub_v2_get_due_for_billing(api.commerce.handle, cBefore))
}

// ClaimDueForBilling atomically claims a batch of due subscriptions under a worker lease.
func (api *SubscriptionsAPI) ClaimDueForBilling(limit uint32, workerID string, leaseSecs int64, nowRFC3339 string) ([]Subscription, error) {
	cWorker := C.CString(workerID)
	cNow := C.CString(nowRFC3339)
	defer C.free(unsafe.Pointer(cWorker))
	defer C.free(unsafe.Pointer(cNow))
	return parseStorefrontJSONArray[Subscription](C.stateset_sub_v2_claim_due_for_billing(api.commerce.handle, C.uint(limit), cWorker, C.longlong(leaseSecs), cNow))
}

// ReleaseBillingClaim releases a worker's billing lease on a subscription.
func (api *SubscriptionsAPI) ReleaseBillingClaim(id, workerID string) (bool, error) {
	cID := C.CString(id)
	cWorker := C.CString(workerID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cWorker))
	return parseCoreV2Bool(C.stateset_sub_v2_release_billing_claim(api.commerce.handle, cID, cWorker))
}

// GetTrialsEnding returns trial subscriptions ending within the specified number of days.
func (api *SubscriptionsAPI) GetTrialsEnding(withinDays int64) ([]Subscription, error) {
	return parseStorefrontJSONArray[Subscription](C.stateset_sub_v2_get_trials_ending(api.commerce.handle, C.longlong(withinDays)))
}

// =============================================================================
// Routed Card Payments (PaymentsAPI extension)
// =============================================================================

// CardProcessorAccount configures one operator-owned payment processor route.
type CardProcessorAccount struct {
	Account             string   `json:"account"`
	Provider            string   `json:"provider"`
	Secret              string   `json:"secret"`
	Location            *string  `json:"location,omitempty"`
	MerchantAccount     *string  `json:"merchant_account,omitempty"`
	LivePrefix          *string  `json:"live_prefix,omitempty"`
	ProcessingChannelID *string  `json:"processing_channel_id,omitempty"`
	ReturnURL           *string  `json:"return_url,omitempty"`
	Sandbox             *bool    `json:"sandbox,omitempty"`
	Currencies          []string `json:"currencies,omitempty"`
	Methods             []string `json:"methods,omitempty"`
	Available           bool     `json:"available"`
	Token               *string  `json:"token,omitempty"`
	Customer            *string  `json:"customer,omitempty"`
}

// RouteCardInput requests a routed card operation ("authorize", "capture", "refund", "selected", "reconcile", "expire").
type RouteCardInput struct {
	PaymentID  string                 `json:"payment_id"`
	Action     string                 `json:"action"`
	Accounts   []CardProcessorAccount `json:"accounts,omitempty"`
	Amount     *string                `json:"amount,omitempty"`
	RequestKey *string                `json:"request_key,omitempty"`
	Reason     *string                `json:"reason,omitempty"`
	Account    *string                `json:"account,omitempty"`
	Reference  *string                `json:"reference,omitempty"`
}

// RouteCardOutput reports the outcome of a routed card operation.
type RouteCardOutput struct {
	State     string  `json:"state"`
	Account   *string `json:"account,omitempty"`
	Provider  *string `json:"provider,omitempty"`
	Reference *string `json:"reference,omitempty"`
	ActionURL *string `json:"action_url,omitempty"`
	Code      *string `json:"code,omitempty"`
	Message   *string `json:"message,omitempty"`
	RefundID  *string `json:"refund_id,omitempty"`
	Amount    *string `json:"amount,omitempty"`
	Currency  *string `json:"currency,omitempty"`
}

// RouteCard executes a server-side routed card operation across configured processor accounts.
func (api *PaymentsAPI) RouteCard(input RouteCardInput) (*RouteCardOutput, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[RouteCardOutput](C.stateset_pay_route_card(api.commerce.handle, cJSON))
}

// =============================================================================
// Payment Obligations API (8/8 = 100%)
// =============================================================================

// PaymentObligation represents a scheduled AP obligation owed to a supplier.
type PaymentObligation struct {
	ID              string   `json:"id"`
	Number          string   `json:"number"`
	SupplierID      string   `json:"supplier_id"`
	PurchaseOrderID *string  `json:"purchase_order_id,omitempty"`
	Amount          string   `json:"amount"`
	AmountPaid      string   `json:"amount_paid"`
	Currency        string   `json:"currency"`
	DueDate         string   `json:"due_date"`
	Status          string   `json:"status"`
	LinkedBillIDs   []string `json:"linked_bill_ids"`
	Notes           *string  `json:"notes,omitempty"`
	CreatedAt       string   `json:"created_at"`
	UpdatedAt       string   `json:"updated_at"`
}

// CreatePaymentObligationInput creates a scheduled supplier payment obligation.
type CreatePaymentObligationInput struct {
	SupplierID      string  `json:"supplier_id"`
	PurchaseOrderID *string `json:"purchase_order_id,omitempty"`
	Amount          string  `json:"amount"`
	Currency        *string `json:"currency,omitempty"`
	DueDate         string  `json:"due_date"`
	Notes           *string `json:"notes,omitempty"`
}

// PaymentObligationFilter filters payment obligation listings.
type PaymentObligationFilter struct {
	SupplierID *string `json:"supplier_id,omitempty"`
	Status     *string `json:"status,omitempty"`
	DueBefore  *string `json:"due_before,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// PaymentObligationDashboard summarizes open and overdue supplier payment obligations.
type PaymentObligationDashboard struct {
	OpenCount        uint64 `json:"open_count"`
	TotalOutstanding string `json:"total_outstanding"`
	OverdueCount     uint64 `json:"overdue_count"`
	OverdueAmount    string `json:"overdue_amount"`
}

// PaymentObligationsAPI provides scheduled supplier payment obligation operations.
type PaymentObligationsAPI struct {
	commerce *Commerce
}

// IsSupported reports whether payment obligations are supported by the active backend.
func (api *PaymentObligationsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_pay_obl_is_supported(api.commerce.handle))
}

// Create creates a new payment obligation.
func (api *PaymentObligationsAPI) Create(input CreatePaymentObligationInput) (*PaymentObligation, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PaymentObligation](C.stateset_pay_obl_create(api.commerce.handle, cJSON))
}

// Get retrieves a payment obligation by ID.
func (api *PaymentObligationsAPI) Get(id string) (*PaymentObligation, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[PaymentObligation](C.stateset_pay_obl_get(api.commerce.handle, cID))
}

// List lists payment obligations matching an optional filter.
func (api *PaymentObligationsAPI) List(filter *PaymentObligationFilter) ([]PaymentObligation, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PaymentObligation](C.stateset_pay_obl_list(api.commerce.handle, cJSON))
}

// RecordPayment records an exact-decimal payment against an obligation.
func (api *PaymentObligationsAPI) RecordPayment(id, amount string) (*PaymentObligation, error) {
	cID := C.CString(id)
	cAmt := C.CString(amount)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAmt))
	return parseStorefrontJSON[PaymentObligation](C.stateset_pay_obl_record_payment(api.commerce.handle, cID, cAmt))
}

// SetStatus transitions a payment obligation's status.
func (api *PaymentObligationsAPI) SetStatus(id, status string) (*PaymentObligation, error) {
	cID := C.CString(id)
	cStatus := C.CString(status)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cStatus))
	return parseStorefrontJSON[PaymentObligation](C.stateset_pay_obl_set_status(api.commerce.handle, cID, cStatus))
}

// LinkBill links an AP bill to a payment obligation.
func (api *PaymentObligationsAPI) LinkBill(id, billID string) (*PaymentObligation, error) {
	cID := C.CString(id)
	cBill := C.CString(billID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cBill))
	return parseStorefrontJSON[PaymentObligation](C.stateset_pay_obl_link_bill(api.commerce.handle, cID, cBill))
}

// Dashboard returns the aggregate payment obligation dashboard as of a YYYY-MM-DD date.
func (api *PaymentObligationsAPI) Dashboard(today string) (*PaymentObligationDashboard, error) {
	cDate := C.CString(today)
	defer C.free(unsafe.Pointer(cDate))
	return parseStorefrontJSON[PaymentObligationDashboard](C.stateset_pay_obl_dashboard(api.commerce.handle, cDate))
}

// =============================================================================
// Prepayments API (8/8 = 100%)
// =============================================================================

// Prepayment represents an advance payment made to a supplier.
type Prepayment struct {
	ID             string  `json:"id"`
	Number         string  `json:"number"`
	SupplierID     string  `json:"supplier_id"`
	Amount         string  `json:"amount"`
	Remaining      string  `json:"remaining"`
	RefundedAmount string  `json:"refunded_amount"`
	RefundedAt     *string `json:"refunded_at,omitempty"`
	Currency       string  `json:"currency"`
	Status         string  `json:"status"`
	Method         *string `json:"method,omitempty"`
	Reference      *string `json:"reference,omitempty"`
	Memo           *string `json:"memo,omitempty"`
	CreatedAt      string  `json:"created_at"`
	UpdatedAt      string  `json:"updated_at"`
}

// PrepaymentApplication represents one application of a prepayment against a bill or obligation.
type PrepaymentApplication struct {
	ID           string `json:"id"`
	PrepaymentID string `json:"prepayment_id"`
	TargetType   string `json:"target_type"`
	TargetID     string `json:"target_id"`
	Amount       string `json:"amount"`
	Reversed     bool   `json:"reversed"`
	CreatedAt    string `json:"created_at"`
}

// CreatePrepaymentInput creates a supplier prepayment.
type CreatePrepaymentInput struct {
	SupplierID string  `json:"supplier_id"`
	Amount     string  `json:"amount"`
	Currency   *string `json:"currency,omitempty"`
	Method     *string `json:"method,omitempty"`
	Reference  *string `json:"reference,omitempty"`
	Memo       *string `json:"memo,omitempty"`
}

// ApplyPrepaymentInput applies a prepayment against a bill or payment obligation.
type ApplyPrepaymentInput struct {
	TargetType string `json:"target_type"`
	TargetID   string `json:"target_id"`
	Amount     string `json:"amount"`
}

// PrepaymentFilter filters supplier prepayment queries.
type PrepaymentFilter struct {
	SupplierID *string `json:"supplier_id,omitempty"`
	Status     *string `json:"status,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// PrepaymentsAPI provides supplier advance prepayment operations.
type PrepaymentsAPI struct {
	commerce *Commerce
}

// IsSupported reports whether prepayments are supported by the active backend.
func (api *PrepaymentsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_prepay_is_supported(api.commerce.handle))
}

// Create creates a new supplier prepayment.
func (api *PrepaymentsAPI) Create(input CreatePrepaymentInput) (*Prepayment, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Prepayment](C.stateset_prepay_create(api.commerce.handle, cJSON))
}

// Get retrieves a prepayment by ID.
func (api *PrepaymentsAPI) Get(id string) (*Prepayment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Prepayment](C.stateset_prepay_get(api.commerce.handle, cID))
}

// List lists prepayments matching an optional filter.
func (api *PrepaymentsAPI) List(filter *PrepaymentFilter) ([]Prepayment, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Prepayment](C.stateset_prepay_list(api.commerce.handle, cJSON))
}

// Apply applies a prepayment against a bill or payment obligation.
func (api *PrepaymentsAPI) Apply(id string, input ApplyPrepaymentInput) (*Prepayment, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Prepayment](C.stateset_prepay_apply(api.commerce.handle, cID, cJSON))
}

// ListApplications lists applications for a prepayment.
func (api *PrepaymentsAPI) ListApplications(id string) ([]PrepaymentApplication, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[PrepaymentApplication](C.stateset_prepay_list_applications(api.commerce.handle, cID))
}

// ReverseApplication reverses a previously recorded prepayment application.
func (api *PrepaymentsAPI) ReverseApplication(id, applicationID string) (*Prepayment, error) {
	cID := C.CString(id)
	cApp := C.CString(applicationID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cApp))
	return parseStorefrontJSON[Prepayment](C.stateset_prepay_reverse_application(api.commerce.handle, cID, cApp))
}

// Refund refunds the remaining prepayment balance and closes the prepayment.
func (api *PrepaymentsAPI) Refund(id string) (*Prepayment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Prepayment](C.stateset_prepay_refund(api.commerce.handle, cID))
}

// =============================================================================
// Vendor Credits API (8/8 = 100%)
// =============================================================================

// VendorCredit represents a credit owed by a supplier.
type VendorCredit struct {
	ID             string  `json:"id"`
	Number         string  `json:"number"`
	SupplierID     string  `json:"supplier_id"`
	VendorReturnID *string `json:"vendor_return_id,omitempty"`
	Amount         string  `json:"amount"`
	Remaining      string  `json:"remaining"`
	Currency       string  `json:"currency"`
	Status         string  `json:"status"`
	Memo           *string `json:"memo,omitempty"`
	CreatedAt      string  `json:"created_at"`
	UpdatedAt      string  `json:"updated_at"`
}

// VendorCreditApplication represents one application of a vendor credit.
type VendorCreditApplication struct {
	ID             string `json:"id"`
	VendorCreditID string `json:"vendor_credit_id"`
	TargetType     string `json:"target_type"`
	TargetID       string `json:"target_id"`
	Amount         string `json:"amount"`
	Reversed       bool   `json:"reversed"`
	CreatedAt      string `json:"created_at"`
}

// CreateVendorCreditInput creates a supplier-owed vendor credit.
type CreateVendorCreditInput struct {
	SupplierID     string  `json:"supplier_id"`
	VendorReturnID *string `json:"vendor_return_id,omitempty"`
	Amount         string  `json:"amount"`
	Currency       *string `json:"currency,omitempty"`
	Memo           *string `json:"memo,omitempty"`
}

// ApplyVendorCreditInput applies a vendor credit against a bill or payment obligation.
type ApplyVendorCreditInput struct {
	TargetType string `json:"target_type"`
	TargetID   string `json:"target_id"`
	Amount     string `json:"amount"`
}

// VendorCreditFilter filters vendor credit listings.
type VendorCreditFilter struct {
	SupplierID *string `json:"supplier_id,omitempty"`
	Status     *string `json:"status,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// VendorCreditsAPI provides supplier vendor credit operations.
type VendorCreditsAPI struct {
	commerce *Commerce
}

// IsSupported reports whether vendor credits are supported by the active backend.
func (api *VendorCreditsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_vcred_is_supported(api.commerce.handle))
}

// Create creates a new vendor credit.
func (api *VendorCreditsAPI) Create(input CreateVendorCreditInput) (*VendorCredit, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[VendorCredit](C.stateset_vcred_create(api.commerce.handle, cJSON))
}

// Get retrieves a vendor credit by ID.
func (api *VendorCreditsAPI) Get(id string) (*VendorCredit, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[VendorCredit](C.stateset_vcred_get(api.commerce.handle, cID))
}

// List lists vendor credits matching an optional filter.
func (api *VendorCreditsAPI) List(filter *VendorCreditFilter) ([]VendorCredit, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[VendorCredit](C.stateset_vcred_list(api.commerce.handle, cJSON))
}

// Apply applies a vendor credit against a bill or payment obligation.
func (api *VendorCreditsAPI) Apply(id string, input ApplyVendorCreditInput) (*VendorCredit, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[VendorCredit](C.stateset_vcred_apply(api.commerce.handle, cID, cJSON))
}

// ListApplications lists applications for a vendor credit.
func (api *VendorCreditsAPI) ListApplications(id string) ([]VendorCreditApplication, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[VendorCreditApplication](C.stateset_vcred_list_applications(api.commerce.handle, cID))
}

// ReverseApplication reverses a previously recorded vendor credit application.
func (api *VendorCreditsAPI) ReverseApplication(id, applicationID string) (*VendorCredit, error) {
	cID := C.CString(id)
	cApp := C.CString(applicationID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cApp))
	return parseStorefrontJSON[VendorCredit](C.stateset_vcred_reverse_application(api.commerce.handle, cID, cApp))
}

// Cancel cancels an open vendor credit.
func (api *VendorCreditsAPI) Cancel(id string) (*VendorCredit, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[VendorCredit](C.stateset_vcred_cancel(api.commerce.handle, cID))
}

// =============================================================================
// Vendor Returns API (7/7 = 100%)
// =============================================================================

// VendorReturnItem represents one line item on a return-to-supplier record.
type VendorReturnItem struct {
	ID               string  `json:"id"`
	VendorReturnID   string  `json:"vendor_return_id"`
	ProductID        string  `json:"product_id"`
	SKU              string  `json:"sku"`
	SourceLocationID *int32  `json:"source_location_id,omitempty"`
	LotID            *string `json:"lot_id,omitempty"`
	Quantity         string  `json:"quantity"`
	UnitCost         string  `json:"unit_cost"`
	Reason           string  `json:"reason"`
}

// VendorReturn represents a return of goods to a supplier (RTV).
type VendorReturn struct {
	ID              string             `json:"id"`
	Number          string             `json:"number"`
	SupplierID      string             `json:"supplier_id"`
	PurchaseOrderID *string            `json:"purchase_order_id,omitempty"`
	WarehouseID     *int32             `json:"warehouse_id,omitempty"`
	Status          string             `json:"status"`
	Currency        string             `json:"currency"`
	Items           []VendorReturnItem `json:"items"`
	CreditGenerated bool               `json:"credit_generated"`
	Notes           *string            `json:"notes,omitempty"`
	ProcessedAt     *string            `json:"processed_at,omitempty"`
	CreatedAt       string             `json:"created_at"`
	UpdatedAt       string             `json:"updated_at"`
}

// CreateVendorReturnItemInput defines one line item to return to a supplier.
type CreateVendorReturnItemInput struct {
	ProductID        string  `json:"product_id"`
	SKU              string  `json:"sku"`
	SourceLocationID int32   `json:"source_location_id"`
	LotID            *string `json:"lot_id,omitempty"`
	Quantity         string  `json:"quantity"`
	UnitCost         string  `json:"unit_cost"`
	Reason           string  `json:"reason,omitempty"`
}

// CreateVendorReturnInput creates a draft vendor return (RTV).
type CreateVendorReturnInput struct {
	SupplierID      string                        `json:"supplier_id"`
	WarehouseID     int32                         `json:"warehouse_id"`
	PurchaseOrderID *string                       `json:"purchase_order_id,omitempty"`
	Currency        *string                       `json:"currency,omitempty"`
	Items           []CreateVendorReturnItemInput `json:"items"`
	Notes           *string                       `json:"notes,omitempty"`
}

// VendorReturnFilter filters vendor return queries.
type VendorReturnFilter struct {
	SupplierID *string `json:"supplier_id,omitempty"`
	Status     *string `json:"status,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// VendorReturnsAPI provides return-to-supplier (RTV) operations.
type VendorReturnsAPI struct {
	commerce *Commerce
}

// IsSupported reports whether vendor returns are supported by the active backend.
func (api *VendorReturnsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_vret_is_supported(api.commerce.handle))
}

// Create creates a new draft vendor return.
func (api *VendorReturnsAPI) Create(input CreateVendorReturnInput) (*VendorReturn, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[VendorReturn](C.stateset_vret_create(api.commerce.handle, cJSON))
}

// Get retrieves a vendor return by ID.
func (api *VendorReturnsAPI) Get(id string) (*VendorReturn, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[VendorReturn](C.stateset_vret_get(api.commerce.handle, cID))
}

// List lists vendor returns matching an optional filter.
func (api *VendorReturnsAPI) List(filter *VendorReturnFilter) ([]VendorReturn, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[VendorReturn](C.stateset_vret_list(api.commerce.handle, cJSON))
}

// Submit submits a draft vendor return to the supplier.
func (api *VendorReturnsAPI) Submit(id string) (*VendorReturn, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[VendorReturn](C.stateset_vret_submit(api.commerce.handle, cID))
}

// Process processes a vendor return, removing stock and optionally generating a vendor credit.
func (api *VendorReturnsAPI) Process(id string, generateCredit bool) (*VendorReturn, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	flag := C.int(0)
	if generateCredit {
		flag = 1
	}
	return parseStorefrontJSON[VendorReturn](C.stateset_vret_process(api.commerce.handle, cID, flag))
}

// Cancel cancels a vendor return before processing.
func (api *VendorReturnsAPI) Cancel(id string) (*VendorReturn, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[VendorReturn](C.stateset_vret_cancel(api.commerce.handle, cID))
}
