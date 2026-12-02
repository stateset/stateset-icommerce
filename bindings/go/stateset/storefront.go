package stateset

/*
#include <stdlib.h>

typedef void* StateSetHandle;

// Thread-local error detail (declared in kernel.go, linked from stateset-go)
extern char* stateset_last_error(void);

// Carts Lifecycle API
extern char* stateset_cart_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_cart_get_items(StateSetHandle handle, const char* cart_id);
extern int stateset_cart_clear_items(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_add_line_item(StateSetHandle handle, const char* cart_id, const char* item_json);
extern char* stateset_cart_set_shipping_address(StateSetHandle handle, const char* cart_id, const char* address_json);
extern char* stateset_cart_apply_discount(StateSetHandle handle, const char* cart_id, const char* coupon_code);
extern char* stateset_cart_remove_discount(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_set_tax(StateSetHandle handle, const char* cart_id, const char* tax_amount);
extern char* stateset_cart_recalculate(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_mark_ready_for_payment(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_begin_checkout(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_reserve_inventory(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_release_inventory(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_complete(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_cancel(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_abandon(StateSetHandle handle, const char* cart_id);
extern char* stateset_cart_expire(StateSetHandle handle, const char* cart_id);

// Gift Cards API
extern char* stateset_gift_card_create(StateSetHandle handle, const char* input_json);
extern char* stateset_gift_card_get(StateSetHandle handle, const char* id);
extern char* stateset_gift_card_get_by_code(StateSetHandle handle, const char* code);
extern char* stateset_gift_card_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_gift_card_charge(StateSetHandle handle, const char* id, const char* amount, const char* reference_id);
extern char* stateset_gift_card_refund(StateSetHandle handle, const char* id, const char* amount, const char* reference_id);
extern char* stateset_gift_card_disable(StateSetHandle handle, const char* id);
extern char* stateset_gift_card_get_transactions(StateSetHandle handle, const char* id);

// Store Credits API
extern char* stateset_store_credit_create(StateSetHandle handle, const char* input_json);
extern char* stateset_store_credit_get(StateSetHandle handle, const char* id);
extern char* stateset_store_credit_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_store_credit_adjust(StateSetHandle handle, const char* id, const char* amount, const char* note, const char* reference_id);
extern char* stateset_store_credit_apply(StateSetHandle handle, const char* id, const char* amount, const char* reference_id);
extern char* stateset_store_credit_get_transactions(StateSetHandle handle, const char* id);

// Promotions & Coupons API
extern char* stateset_promotion_create(StateSetHandle handle, const char* input_json);
extern char* stateset_promotion_get(StateSetHandle handle, const char* id);
extern char* stateset_promotion_get_by_code(StateSetHandle handle, const char* code);
extern char* stateset_promotion_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_promotion_activate(StateSetHandle handle, const char* id);
extern char* stateset_promotion_deactivate(StateSetHandle handle, const char* id);
extern int stateset_promotion_delete(StateSetHandle handle, const char* id);
extern char* stateset_promotion_create_coupon(StateSetHandle handle, const char* input_json);
extern char* stateset_promotion_get_coupon(StateSetHandle handle, const char* id);
extern char* stateset_promotion_get_coupon_by_code(StateSetHandle handle, const char* code);
extern char* stateset_promotion_list_coupons(StateSetHandle handle, const char* filter_json);

// Subscriptions & Plans API
extern char* stateset_subscription_create_plan(StateSetHandle handle, const char* input_json);
extern char* stateset_subscription_get_plan(StateSetHandle handle, const char* id);
extern char* stateset_subscription_get_plan_by_code(StateSetHandle handle, const char* code);
extern char* stateset_subscription_list_plans(StateSetHandle handle, const char* filter_json);
extern char* stateset_subscription_activate_plan(StateSetHandle handle, const char* id);
extern char* stateset_subscription_archive_plan(StateSetHandle handle, const char* id);
extern char* stateset_subscription_subscribe(StateSetHandle handle, const char* input_json);
extern char* stateset_subscription_get(StateSetHandle handle, const char* id);
extern char* stateset_subscription_get_by_number(StateSetHandle handle, const char* number);
extern char* stateset_subscription_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_subscription_pause(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_subscription_resume(StateSetHandle handle, const char* id);
extern char* stateset_subscription_cancel(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_subscription_skip_next_cycle(StateSetHandle handle, const char* id, const char* reason);
*/
import "C"

import (
	"encoding/json"
	"errors"
	"unsafe"
)

func parseStorefrontJSON[T any](cstr *C.char) (*T, error) {
	if cstr == nil {
		return nil, lastKernelError()
	}
	jsonStr := goStringFree(cstr)
	if jsonStr == "" {
		return nil, lastKernelError()
	}
	var result T
	if err := json.Unmarshal([]byte(jsonStr), &result); err != nil {
		return nil, err
	}
	return &result, nil
}

func parseOptionalStorefrontJSON[T any](cstr *C.char) (*T, error) {
	if cstr == nil {
		cErr := C.stateset_last_error()
		if cErr != nil {
			msg := goStringFree(cErr)
			if msg != "" {
				return nil, errors.New(msg)
			}
		}
		return nil, nil
	}
	return parseStorefrontJSON[T](cstr)
}

func parseStorefrontJSONArray[T any](cstr *C.char) ([]T, error) {
	if cstr == nil {
		return nil, lastKernelError()
	}
	jsonStr := goStringFree(cstr)
	if jsonStr == "" {
		return []T{}, nil
	}
	var result []T
	if err := json.Unmarshal([]byte(jsonStr), &result); err != nil {
		return nil, err
	}
	return result, nil
}

func marshalOptionalFilter(filter map[string]any) (string, error) {
	if len(filter) == 0 {
		return "", nil
	}
	b, err := json.Marshal(filter)
	if err != nil {
		return "", err
	}
	return string(b), nil
}

// =============================================================================
// Storefront Domain Models (Exact-Decimal Money Strings)
// =============================================================================

// GiftCard represents an issued gift card with exact-decimal balances.
type GiftCard struct {
	ID             string  `json:"id"`
	Code           string  `json:"code"`
	InitialBalance string  `json:"initial_balance"`
	CurrentBalance string  `json:"current_balance"`
	Currency       string  `json:"currency"`
	Status         string  `json:"status"`
	RecipientEmail *string `json:"recipient_email,omitempty"`
	SenderName     *string `json:"sender_name,omitempty"`
	Message        *string `json:"message,omitempty"`
	ExpiresAt      *string `json:"expires_at,omitempty"`
	CreatedAt      string  `json:"created_at"`
	UpdatedAt      string  `json:"updated_at"`
}

// GiftCardTransaction represents a charge, refund, or adjustment on a gift card.
type GiftCardTransaction struct {
	ID              string  `json:"id"`
	GiftCardID      string  `json:"gift_card_id"`
	Amount          string  `json:"amount"`
	BalanceAfter    string  `json:"balance_after"`
	TransactionType string  `json:"transaction_type"`
	ReferenceID     *string `json:"reference_id,omitempty"`
	CreatedAt       string  `json:"created_at"`
}

// CreateGiftCardInput configures issuing a new gift card.
type CreateGiftCardInput struct {
	Code           string `json:"code,omitempty"`
	InitialBalance string `json:"initial_balance"`
	Currency       string `json:"currency,omitempty"`
	RecipientEmail string `json:"recipient_email,omitempty"`
	SenderName     string `json:"sender_name,omitempty"`
	Message        string `json:"message,omitempty"`
	ExpiresAt      string `json:"expires_at,omitempty"`
}

// StoreCredit represents a customer store credit balance.
type StoreCredit struct {
	ID              string  `json:"id"`
	CustomerID      string  `json:"customer_id"`
	OriginalBalance string  `json:"original_balance"`
	CurrentBalance  string  `json:"current_balance"`
	Currency        string  `json:"currency"`
	Status          string  `json:"status"`
	Reason          string  `json:"reason"`
	ReferenceID     *string `json:"reference_id,omitempty"`
	Note            *string `json:"note,omitempty"`
	ExpiresAt       *string `json:"expires_at,omitempty"`
	CreatedAt       string  `json:"created_at"`
	UpdatedAt       string  `json:"updated_at"`
}

// StoreCreditTransaction represents an issuance, adjustment, or application on a store credit.
type StoreCreditTransaction struct {
	ID              string  `json:"id"`
	StoreCreditID   string  `json:"store_credit_id"`
	Amount          string  `json:"amount"`
	BalanceAfter    string  `json:"balance_after"`
	TransactionType string  `json:"transaction_type"`
	ReferenceID     *string `json:"reference_id,omitempty"`
	CreatedAt       string  `json:"created_at"`
}

// CreateStoreCreditInput configures issuing a new store credit.
type CreateStoreCreditInput struct {
	CustomerID  string `json:"customer_id"`
	Amount      string `json:"amount"`
	Currency    string `json:"currency,omitempty"`
	Reason      string `json:"reason,omitempty"`
	ReferenceID string `json:"reference_id,omitempty"`
	Note        string `json:"note,omitempty"`
	ExpiresAt   string `json:"expires_at,omitempty"`
}

// Promotion represents a configured discount promotion.
type Promotion struct {
	ID                string  `json:"id"`
	Code              string  `json:"code"`
	Name              string  `json:"name"`
	Description       *string `json:"description,omitempty"`
	PromotionType     string  `json:"promotion_type"`
	Status            string  `json:"status"`
	Trigger           string  `json:"trigger"`
	Target            string  `json:"target"`
	Stacking          string  `json:"stacking"`
	PercentageOff     *string `json:"percentage_off,omitempty"`
	FixedAmountOff    *string `json:"fixed_amount_off,omitempty"`
	MaxDiscountAmount *string `json:"max_discount_amount,omitempty"`
	Currency          *string `json:"currency,omitempty"`
	TotalUsageLimit   *int32  `json:"total_usage_limit,omitempty"`
	UsageCount        int32   `json:"usage_count"`
	CreatedAt         string  `json:"created_at"`
	UpdatedAt         string  `json:"updated_at"`
}

// CreatePromotionInput configures a new promotion.
type CreatePromotionInput struct {
	Code              string `json:"code,omitempty"`
	Name              string `json:"name"`
	Description       string `json:"description,omitempty"`
	PromotionType     string `json:"promotion_type,omitempty"`
	Trigger           string `json:"trigger,omitempty"`
	Target            string `json:"target,omitempty"`
	Stacking          string `json:"stacking,omitempty"`
	PercentageOff     string `json:"percentage_off,omitempty"`
	FixedAmountOff    string `json:"fixed_amount_off,omitempty"`
	MaxDiscountAmount string `json:"max_discount_amount,omitempty"`
	Currency          string `json:"currency,omitempty"`
	TotalUsageLimit   *int32 `json:"total_usage_limit,omitempty"`
	PerCustomerLimit  *int32 `json:"per_customer_limit,omitempty"`
	Priority          *int32 `json:"priority,omitempty"`
}

// CouponCode represents a customer-facing coupon code linked to a promotion.
type CouponCode struct {
	ID               string  `json:"id"`
	PromotionID      string  `json:"promotion_id"`
	Code             string  `json:"code"`
	Status           string  `json:"status"`
	UsageLimit       *int32  `json:"usage_limit,omitempty"`
	PerCustomerLimit *int32  `json:"per_customer_limit,omitempty"`
	UsageCount       int32   `json:"usage_count"`
	StartsAt         *string `json:"starts_at,omitempty"`
	EndsAt           *string `json:"ends_at,omitempty"`
	CreatedAt        string  `json:"created_at"`
	UpdatedAt        string  `json:"updated_at"`
}

// CreateCouponCodeInput configures a new coupon code.
type CreateCouponCodeInput struct {
	PromotionID      string `json:"promotion_id"`
	Code             string `json:"code"`
	UsageLimit       *int32 `json:"usage_limit,omitempty"`
	PerCustomerLimit *int32 `json:"per_customer_limit,omitempty"`
}

// SubscriptionPlan represents a recurring billing plan.
type SubscriptionPlan struct {
	ID                 string  `json:"id"`
	Code               string  `json:"code"`
	Name               string  `json:"name"`
	Description        *string `json:"description,omitempty"`
	Status             string  `json:"status"`
	BillingInterval    string  `json:"billing_interval"`
	CustomIntervalDays *int32  `json:"custom_interval_days,omitempty"`
	Price              string  `json:"price"`
	SetupFee           *string `json:"setup_fee,omitempty"`
	Currency           string  `json:"currency"`
	TrialDays          int32   `json:"trial_days"`
	CreatedAt          string  `json:"created_at"`
	UpdatedAt          string  `json:"updated_at"`
}

// CreateSubscriptionPlanInput configures a new subscription plan.
type CreateSubscriptionPlanInput struct {
	Code               string `json:"code,omitempty"`
	Name               string `json:"name"`
	Description        string `json:"description,omitempty"`
	BillingInterval    string `json:"billing_interval,omitempty"`
	CustomIntervalDays *int32 `json:"custom_interval_days,omitempty"`
	Price              string `json:"price"`
	SetupFee           string `json:"setup_fee,omitempty"`
	Currency           string `json:"currency,omitempty"`
	TrialDays          *int32 `json:"trial_days,omitempty"`
	MinCycles          *int32 `json:"min_cycles,omitempty"`
	MaxCycles          *int32 `json:"max_cycles,omitempty"`
}

// Subscription represents an active or historical customer subscription.
type Subscription struct {
	ID                 string  `json:"id"`
	SubscriptionNumber string  `json:"subscription_number"`
	CustomerID         string  `json:"customer_id"`
	PlanID             string  `json:"plan_id"`
	PlanName           string  `json:"plan_name"`
	Status             string  `json:"status"`
	BillingInterval    string  `json:"billing_interval"`
	Price              string  `json:"price"`
	Currency           string  `json:"currency"`
	PaymentMethodID    *string `json:"payment_method_id,omitempty"`
	CurrentPeriodStart string  `json:"current_period_start"`
	CurrentPeriodEnd   string  `json:"current_period_end"`
	NextBillingDate    *string `json:"next_billing_date,omitempty"`
	PausedAt           *string `json:"paused_at,omitempty"`
	CancelledAt        *string `json:"cancelled_at,omitempty"`
	CreatedAt          string  `json:"created_at"`
	UpdatedAt          string  `json:"updated_at"`
}

// CreateSubscriptionInput configures subscribing a customer to a plan.
type CreateSubscriptionInput struct {
	CustomerID      string `json:"customer_id"`
	PlanID          string `json:"plan_id"`
	Price           string `json:"price,omitempty"`
	PaymentMethodID string `json:"payment_method_id,omitempty"`
	SkipTrial       *bool  `json:"skip_trial,omitempty"`
	CouponCode      string `json:"coupon_code,omitempty"`
}

// PauseSubscriptionInput configures pausing a subscription.
type PauseSubscriptionInput struct {
	ResumeAt string `json:"resume_at,omitempty"`
	Reason   string `json:"reason,omitempty"`
}

// CancelSubscriptionInput configures cancelling a subscription.
type CancelSubscriptionInput struct {
	Immediate *bool  `json:"immediate,omitempty"`
	Reason    string `json:"reason,omitempty"`
	Feedback  string `json:"feedback,omitempty"`
}

// =============================================================================
// Carts Lifecycle Methods (extensions on CartsAPI)
// =============================================================================

// List lists carts matching an optional filter map (pass nil for all carts).
func (api *CartsAPI) List(filter map[string]any) ([]Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterJSON, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterJSON)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[Cart](C.stateset_cart_list(api.commerce.handle, cFilter))
}

// GetItems retrieves all line items in a cart.
func (api *CartsAPI) GetItems(cartID string) ([]CartItem, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[CartItem](C.stateset_cart_get_items(api.commerce.handle, cID))
}

// ClearItems removes all line items from a cart.
func (api *CartsAPI) ClearItems(cartID string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_cart_clear_items(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

// AddCartItemInput configures adding an exact-decimal line item to a cart.
type AddCartItemInput struct {
	ProductID string `json:"product_id,omitempty"`
	VariantID string `json:"variant_id,omitempty"`
	SKU       string `json:"sku"`
	Name      string `json:"name"`
	Quantity  int32  `json:"quantity"`
	UnitPrice string `json:"unit_price"`
}

// AddLineItem adds a catalog line item with an exact decimal unit price to a cart.
func (api *CartsAPI) AddLineItem(cartID string, input AddCartItemInput) (*CartItem, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(cartID)
	cItem := C.CString(string(raw))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cItem))
	return parseStorefrontJSON[CartItem](C.stateset_cart_add_line_item(api.commerce.handle, cID, cItem))
}

// SetShippingAddress sets the shipping address on a cart.
func (api *CartsAPI) SetShippingAddress(cartID string, address CartAddress) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	addrBytes, err := json.Marshal(address)
	if err != nil {
		return nil, err
	}
	cID := C.CString(cartID)
	cAddr := C.CString(string(addrBytes))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAddr))
	return parseStorefrontJSON[Cart](C.stateset_cart_set_shipping_address(api.commerce.handle, cID, cAddr))
}

// ApplyDiscount redeems a coupon/discount code on a cart.
func (api *CartsAPI) ApplyDiscount(cartID, couponCode string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	cCode := C.CString(couponCode)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cCode))
	return parseStorefrontJSON[Cart](C.stateset_cart_apply_discount(api.commerce.handle, cID, cCode))
}

// RemoveDiscount removes any applied discount/coupon from a cart.
func (api *CartsAPI) RemoveDiscount(cartID string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Cart](C.stateset_cart_remove_discount(api.commerce.handle, cID))
}

// SetTax sets an exact decimal tax amount string (e.g., "8.25") on a cart.
func (api *CartsAPI) SetTax(cartID, taxAmount string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	cTax := C.CString(taxAmount)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cTax))
	return parseStorefrontJSON[Cart](C.stateset_cart_set_tax(api.commerce.handle, cID, cTax))
}

// Recalculate recomputes cart totals from line items, shipping, tax, and discount.
func (api *CartsAPI) Recalculate(cartID string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Cart](C.stateset_cart_recalculate(api.commerce.handle, cID))
}

// MarkReadyForPayment marks a cart as ready for payment.
func (api *CartsAPI) MarkReadyForPayment(cartID string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Cart](C.stateset_cart_mark_ready_for_payment(api.commerce.handle, cID))
}

// BeginCheckout transitions a cart into checkout payment-pending state.
func (api *CartsAPI) BeginCheckout(cartID string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Cart](C.stateset_cart_begin_checkout(api.commerce.handle, cID))
}

// ReserveInventory reserves inventory for all items in a cart.
func (api *CartsAPI) ReserveInventory(cartID string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Cart](C.stateset_cart_reserve_inventory(api.commerce.handle, cID))
}

// ReleaseInventory releases inventory reservations held for a cart.
func (api *CartsAPI) ReleaseInventory(cartID string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Cart](C.stateset_cart_release_inventory(api.commerce.handle, cID))
}

// Complete completes checkout and mints a confirmed order.
func (api *CartsAPI) Complete(cartID string) (*CheckoutResult, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[CheckoutResult](C.stateset_cart_complete(api.commerce.handle, cID))
}

// Cancel cancels an active cart.
func (api *CartsAPI) Cancel(cartID string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Cart](C.stateset_cart_cancel(api.commerce.handle, cID))
}

// Abandon marks a cart as abandoned.
func (api *CartsAPI) Abandon(cartID string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Cart](C.stateset_cart_abandon(api.commerce.handle, cID))
}

// Expire marks a cart as expired.
func (api *CartsAPI) Expire(cartID string) (*Cart, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(cartID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Cart](C.stateset_cart_expire(api.commerce.handle, cID))
}

// =============================================================================
// GiftCardsAPI
// =============================================================================

// GiftCardsAPI provides exact-decimal gift card issuance and redemption operations.
type GiftCardsAPI struct {
	commerce *Commerce
}

// Create issues a new gift card.
func (api *GiftCardsAPI) Create(input CreateGiftCardInput) (*GiftCard, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cInput := C.CString(string(raw))
	defer C.free(unsafe.Pointer(cInput))
	return parseStorefrontJSON[GiftCard](C.stateset_gift_card_create(api.commerce.handle, cInput))
}

// Get retrieves a gift card by ID (returns nil, nil if not found).
func (api *GiftCardsAPI) Get(id string) (*GiftCard, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[GiftCard](C.stateset_gift_card_get(api.commerce.handle, cID))
}

// GetByCode retrieves a gift card by its redemption code (returns nil, nil if not found).
func (api *GiftCardsAPI) GetByCode(code string) (*GiftCard, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[GiftCard](C.stateset_gift_card_get_by_code(api.commerce.handle, cCode))
}

// List lists gift cards matching an optional filter map.
func (api *GiftCardsAPI) List(filter map[string]any) ([]GiftCard, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterJSON, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterJSON)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[GiftCard](C.stateset_gift_card_list(api.commerce.handle, cFilter))
}

// Charge debits an exact decimal amount from a gift card.
func (api *GiftCardsAPI) Charge(id, amount, referenceID string) (*GiftCardTransaction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	cAmount := C.CString(amount)
	cRef := C.CString(referenceID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAmount))
	defer C.free(unsafe.Pointer(cRef))
	return parseStorefrontJSON[GiftCardTransaction](C.stateset_gift_card_charge(api.commerce.handle, cID, cAmount, cRef))
}

// Refund credits an exact decimal amount back onto a gift card.
func (api *GiftCardsAPI) Refund(id, amount, referenceID string) (*GiftCardTransaction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	cAmount := C.CString(amount)
	cRef := C.CString(referenceID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAmount))
	defer C.free(unsafe.Pointer(cRef))
	return parseStorefrontJSON[GiftCardTransaction](C.stateset_gift_card_refund(api.commerce.handle, cID, cAmount, cRef))
}

// Disable administratively disables a gift card.
func (api *GiftCardsAPI) Disable(id string) (*GiftCard, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[GiftCard](C.stateset_gift_card_disable(api.commerce.handle, cID))
}

// GetTransactions retrieves the transaction history for a gift card.
func (api *GiftCardsAPI) GetTransactions(id string) ([]GiftCardTransaction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[GiftCardTransaction](C.stateset_gift_card_get_transactions(api.commerce.handle, cID))
}

// =============================================================================
// StoreCreditsAPI
// =============================================================================

// StoreCreditsAPI provides exact-decimal customer store credit operations.
type StoreCreditsAPI struct {
	commerce *Commerce
}

// Create issues a new store credit for a customer.
func (api *StoreCreditsAPI) Create(input CreateStoreCreditInput) (*StoreCredit, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cInput := C.CString(string(raw))
	defer C.free(unsafe.Pointer(cInput))
	return parseStorefrontJSON[StoreCredit](C.stateset_store_credit_create(api.commerce.handle, cInput))
}

// Get retrieves a store credit by ID (returns nil, nil if not found).
func (api *StoreCreditsAPI) Get(id string) (*StoreCredit, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[StoreCredit](C.stateset_store_credit_get(api.commerce.handle, cID))
}

// List lists store credits matching an optional filter map.
func (api *StoreCreditsAPI) List(filter map[string]any) ([]StoreCredit, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterJSON, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterJSON)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[StoreCredit](C.stateset_store_credit_list(api.commerce.handle, cFilter))
}

// Adjust applies a signed exact-decimal balance adjustment to a store credit.
func (api *StoreCreditsAPI) Adjust(id, amount, note, referenceID string) (*StoreCredit, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	cAmount := C.CString(amount)
	cNote := C.CString(note)
	cRef := C.CString(referenceID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAmount))
	defer C.free(unsafe.Pointer(cNote))
	defer C.free(unsafe.Pointer(cRef))
	return parseStorefrontJSON[StoreCredit](C.stateset_store_credit_adjust(api.commerce.handle, cID, cAmount, cNote, cRef))
}

// Apply debits an exact-decimal amount from a store credit.
func (api *StoreCreditsAPI) Apply(id, amount, referenceID string) (*StoreCreditTransaction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	cAmount := C.CString(amount)
	cRef := C.CString(referenceID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAmount))
	defer C.free(unsafe.Pointer(cRef))
	return parseStorefrontJSON[StoreCreditTransaction](C.stateset_store_credit_apply(api.commerce.handle, cID, cAmount, cRef))
}

// GetTransactions retrieves the transaction history for a store credit.
func (api *StoreCreditsAPI) GetTransactions(id string) ([]StoreCreditTransaction, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[StoreCreditTransaction](C.stateset_store_credit_get_transactions(api.commerce.handle, cID))
}

// =============================================================================
// PromotionsAPI
// =============================================================================

// PromotionsAPI provides promotion and coupon code management operations.
type PromotionsAPI struct {
	commerce *Commerce
}

// Create creates a new promotion.
func (api *PromotionsAPI) Create(input CreatePromotionInput) (*Promotion, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cInput := C.CString(string(raw))
	defer C.free(unsafe.Pointer(cInput))
	return parseStorefrontJSON[Promotion](C.stateset_promotion_create(api.commerce.handle, cInput))
}

// Get retrieves a promotion by ID.
func (api *PromotionsAPI) Get(id string) (*Promotion, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Promotion](C.stateset_promotion_get(api.commerce.handle, cID))
}

// GetByCode retrieves a promotion by internal code.
func (api *PromotionsAPI) GetByCode(code string) (*Promotion, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[Promotion](C.stateset_promotion_get_by_code(api.commerce.handle, cCode))
}

// List lists promotions matching an optional filter map.
func (api *PromotionsAPI) List(filter map[string]any) ([]Promotion, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterJSON, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterJSON)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[Promotion](C.stateset_promotion_list(api.commerce.handle, cFilter))
}

// Activate activates a promotion.
func (api *PromotionsAPI) Activate(id string) (*Promotion, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Promotion](C.stateset_promotion_activate(api.commerce.handle, cID))
}

// Deactivate pauses/deactivates a promotion.
func (api *PromotionsAPI) Deactivate(id string) (*Promotion, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Promotion](C.stateset_promotion_deactivate(api.commerce.handle, cID))
}

// Delete deletes a promotion.
func (api *PromotionsAPI) Delete(id string) error {
	if api.commerce.handle == nil {
		return ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	if C.stateset_promotion_delete(api.commerce.handle, cID) != 0 {
		return lastKernelError()
	}
	return nil
}

// CreateCoupon creates a coupon code bound to a promotion.
func (api *PromotionsAPI) CreateCoupon(input CreateCouponCodeInput) (*CouponCode, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cInput := C.CString(string(raw))
	defer C.free(unsafe.Pointer(cInput))
	return parseStorefrontJSON[CouponCode](C.stateset_promotion_create_coupon(api.commerce.handle, cInput))
}

// GetCoupon retrieves a coupon by ID.
func (api *PromotionsAPI) GetCoupon(id string) (*CouponCode, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CouponCode](C.stateset_promotion_get_coupon(api.commerce.handle, cID))
}

// GetCouponByCode retrieves a coupon by its customer-facing code.
func (api *PromotionsAPI) GetCouponByCode(code string) (*CouponCode, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[CouponCode](C.stateset_promotion_get_coupon_by_code(api.commerce.handle, cCode))
}

// ListCoupons lists coupon codes matching an optional filter map.
func (api *PromotionsAPI) ListCoupons(filter map[string]any) ([]CouponCode, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterJSON, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterJSON)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[CouponCode](C.stateset_promotion_list_coupons(api.commerce.handle, cFilter))
}

// =============================================================================
// SubscriptionsAPI
// =============================================================================

// SubscriptionsAPI provides subscription plan and recurring membership operations.
type SubscriptionsAPI struct {
	commerce *Commerce
}

// CreatePlan creates a new subscription plan.
func (api *SubscriptionsAPI) CreatePlan(input CreateSubscriptionPlanInput) (*SubscriptionPlan, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cInput := C.CString(string(raw))
	defer C.free(unsafe.Pointer(cInput))
	return parseStorefrontJSON[SubscriptionPlan](C.stateset_subscription_create_plan(api.commerce.handle, cInput))
}

// GetPlan retrieves a subscription plan by ID.
func (api *SubscriptionsAPI) GetPlan(id string) (*SubscriptionPlan, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[SubscriptionPlan](C.stateset_subscription_get_plan(api.commerce.handle, cID))
}

// GetPlanByCode retrieves a subscription plan by its code.
func (api *SubscriptionsAPI) GetPlanByCode(code string) (*SubscriptionPlan, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[SubscriptionPlan](C.stateset_subscription_get_plan_by_code(api.commerce.handle, cCode))
}

// ListPlans lists subscription plans matching an optional filter map.
func (api *SubscriptionsAPI) ListPlans(filter map[string]any) ([]SubscriptionPlan, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterJSON, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterJSON)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[SubscriptionPlan](C.stateset_subscription_list_plans(api.commerce.handle, cFilter))
}

// ActivatePlan activates a subscription plan.
func (api *SubscriptionsAPI) ActivatePlan(id string) (*SubscriptionPlan, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[SubscriptionPlan](C.stateset_subscription_activate_plan(api.commerce.handle, cID))
}

// ArchivePlan archives a subscription plan.
func (api *SubscriptionsAPI) ArchivePlan(id string) (*SubscriptionPlan, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[SubscriptionPlan](C.stateset_subscription_archive_plan(api.commerce.handle, cID))
}

// Subscribe enrolls a customer on an active subscription plan.
func (api *SubscriptionsAPI) Subscribe(input CreateSubscriptionInput) (*Subscription, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cInput := C.CString(string(raw))
	defer C.free(unsafe.Pointer(cInput))
	return parseStorefrontJSON[Subscription](C.stateset_subscription_subscribe(api.commerce.handle, cInput))
}

// Get retrieves a subscription by ID.
func (api *SubscriptionsAPI) Get(id string) (*Subscription, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Subscription](C.stateset_subscription_get(api.commerce.handle, cID))
}

// GetByNumber retrieves a subscription by its subscription number.
func (api *SubscriptionsAPI) GetByNumber(number string) (*Subscription, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cNum := C.CString(number)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Subscription](C.stateset_subscription_get_by_number(api.commerce.handle, cNum))
}

// List lists subscriptions matching an optional filter map.
func (api *SubscriptionsAPI) List(filter map[string]any) ([]Subscription, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	filterJSON, err := marshalOptionalFilter(filter)
	if err != nil {
		return nil, err
	}
	cFilter := C.CString(filterJSON)
	defer C.free(unsafe.Pointer(cFilter))
	return parseStorefrontJSONArray[Subscription](C.stateset_subscription_list(api.commerce.handle, cFilter))
}

// Pause pauses a subscription.
func (api *SubscriptionsAPI) Pause(id string, input PauseSubscriptionInput) (*Subscription, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cInput := C.CString(string(raw))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cInput))
	return parseStorefrontJSON[Subscription](C.stateset_subscription_pause(api.commerce.handle, cID, cInput))
}

// Resume resumes a paused subscription.
func (api *SubscriptionsAPI) Resume(id string) (*Subscription, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Subscription](C.stateset_subscription_resume(api.commerce.handle, cID))
}

// Cancel cancels a subscription (immediately or at period end).
func (api *SubscriptionsAPI) Cancel(id string, input CancelSubscriptionInput) (*Subscription, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	raw, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cInput := C.CString(string(raw))
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cInput))
	return parseStorefrontJSON[Subscription](C.stateset_subscription_cancel(api.commerce.handle, cID, cInput))
}

// SkipNextCycle pushes the next billing date forward by one interval.
func (api *SubscriptionsAPI) SkipNextCycle(id, reason string) (*Subscription, error) {
	if api.commerce.handle == nil {
		return nil, ErrNullHandle
	}
	cID := C.CString(id)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[Subscription](C.stateset_subscription_skip_next_cycle(api.commerce.handle, cID, cReason))
}
