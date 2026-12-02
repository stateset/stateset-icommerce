package stateset

/*
#include <stdlib.h>
#include <stdint.h>

typedef void* StateSetHandle;

// Orders v2 API
extern char* stateset_orders_v2_create_from_cart(StateSetHandle handle, const char* cart_id, const char* input_json);
extern char* stateset_orders_v2_create_from_cart_with_coupon(StateSetHandle handle, const char* cart_id, const char* input_json, const char* coupon);
extern char* stateset_orders_v2_get_by_number(StateSetHandle handle, const char* order_number);
extern char* stateset_orders_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_orders_v2_list_for_customer(StateSetHandle handle, const char* customer_id);
extern int stateset_orders_v2_delete(StateSetHandle handle, const char* id);
extern char* stateset_orders_v2_add_item(StateSetHandle handle, const char* order_id, const char* item_json);
extern int stateset_orders_v2_remove_item(StateSetHandle handle, const char* order_id, const char* item_id);
extern int stateset_orders_v2_remove_item_with(StateSetHandle handle, const char* order_id, const char* item_id, const char* input_json);
extern char* stateset_orders_v2_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_orders_v2_cancel_with(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_orders_v2_ship(StateSetHandle handle, const char* id, const char* tracking_number);
extern char* stateset_orders_v2_ship_lines(StateSetHandle handle, const char* id, const char* tracking_number, const char* lines_json);
extern char* stateset_orders_v2_deliver(StateSetHandle handle, const char* id);

// Payments v2 API
extern char* stateset_payments_v2_get_by_number(StateSetHandle handle, const char* payment_number);
extern char* stateset_payments_v2_get_by_external_id(StateSetHandle handle, const char* external_id);
extern char* stateset_payments_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_payments_v2_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_payments_v2_for_invoice(StateSetHandle handle, const char* invoice_id);
extern char* stateset_payments_v2_open_captures_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_payments_v2_mark_processing(StateSetHandle handle, const char* id);
extern char* stateset_payments_v2_cancel(StateSetHandle handle, const char* id);
extern char* stateset_payments_v2_get_refund(StateSetHandle handle, const char* id);
extern char* stateset_payments_v2_get_refunds(StateSetHandle handle, const char* payment_id);
extern char* stateset_payments_v2_complete_refund(StateSetHandle handle, const char* id);
extern char* stateset_payments_v2_fail_refund(StateSetHandle handle, const char* id, const char* reason);
extern char* stateset_payments_v2_create_payment_method(StateSetHandle handle, const char* input_json);
extern char* stateset_payments_v2_get_payment_methods(StateSetHandle handle, const char* customer_id);
extern int stateset_payments_v2_delete_payment_method(StateSetHandle handle, const char* id);
extern int stateset_payments_v2_set_default_payment_method(StateSetHandle handle, const char* customer_id, const char* method_id);
extern char* stateset_payments_v2_count(StateSetHandle handle, const char* filter_json);
extern int stateset_payments_v2_expire_unstarted_authorization(StateSetHandle handle, const char* id);
extern char* stateset_payments_v2_selected_processor(StateSetHandle handle, const char* id);

// Products v2 API
extern char* stateset_products_v2_get_by_slug(StateSetHandle handle, const char* slug);
extern char* stateset_products_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_products_v2_list_active(StateSetHandle handle);
extern int stateset_products_v2_delete(StateSetHandle handle, const char* id);
extern char* stateset_products_v2_add_variant(StateSetHandle handle, const char* product_id, const char* variant_json);
extern char* stateset_products_v2_get_variant(StateSetHandle handle, const char* id);
extern char* stateset_products_v2_get_variant_by_sku(StateSetHandle handle, const char* sku);
extern char* stateset_products_v2_update_variant(StateSetHandle handle, const char* id, const char* variant_json);
extern int stateset_products_v2_delete_variant(StateSetHandle handle, const char* id);
extern char* stateset_products_v2_get_variants(StateSetHandle handle, const char* product_id);
extern char* stateset_products_v2_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_products_v2_activate(StateSetHandle handle, const char* id);
extern char* stateset_products_v2_archive(StateSetHandle handle, const char* id);
extern char* stateset_products_v2_search(StateSetHandle handle, const char* query);

// Customers v2 API
extern char* stateset_customers_v2_get_by_email(StateSetHandle handle, const char* email);
extern char* stateset_customers_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_customers_v2_anonymize(StateSetHandle handle, const char* id);
extern char* stateset_customers_v2_add_address(StateSetHandle handle, const char* input_json);
extern char* stateset_customers_v2_get_addresses(StateSetHandle handle, const char* customer_id);
extern char* stateset_customers_v2_update_address(StateSetHandle handle, const char* address_id, const char* input_json);
extern int stateset_customers_v2_delete_address(StateSetHandle handle, const char* address_id);
extern int stateset_customers_v2_set_default_address(StateSetHandle handle, const char* customer_id, const char* address_id, const char* address_type);
extern char* stateset_customers_v2_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_customers_v2_find_or_create(StateSetHandle handle, const char* input_json);

// Inventory v2 API
extern char* stateset_inventory_v2_get_item(StateSetHandle handle, int64_t id);
extern char* stateset_inventory_v2_get_item_by_sku(StateSetHandle handle, const char* sku);
extern char* stateset_inventory_v2_adjust_at_location(StateSetHandle handle, const char* sku, int location_id, const char* quantity, const char* reason);
extern char* stateset_inventory_v2_reserve(StateSetHandle handle, const char* sku, const char* quantity, const char* reference_type, const char* reference_id, int64_t expires_in_seconds);
extern int stateset_inventory_v2_release_reservation(StateSetHandle handle, const char* reservation_id);
extern int stateset_inventory_v2_confirm_reservation(StateSetHandle handle, const char* reservation_id);
extern int stateset_inventory_v2_fulfill_order_stock(StateSetHandle handle, const char* order_id);
extern char* stateset_inventory_v2_get_reservation(StateSetHandle handle, const char* reservation_id);
extern char* stateset_inventory_v2_list_reservations_by_reference(StateSetHandle handle, const char* reference_type, const char* reference_id);
extern char* stateset_inventory_v2_expire_reservations(StateSetHandle handle, const char* now_rfc3339, int limit);
extern char* stateset_inventory_v2_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_inventory_v2_get_reorder_needed(StateSetHandle handle);
extern char* stateset_inventory_v2_get_transactions(StateSetHandle handle, int64_t item_id, int limit);
extern int stateset_inventory_v2_has_stock(StateSetHandle handle, const char* sku, const char* quantity);

// Carts v2 API
extern char* stateset_carts_v2_get_by_number(StateSetHandle handle, const char* cart_number);
extern char* stateset_carts_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_carts_v2_for_customer(StateSetHandle handle, const char* customer_id);
extern int stateset_carts_v2_delete(StateSetHandle handle, const char* id);
extern char* stateset_carts_v2_update_item(StateSetHandle handle, const char* item_id, const char* input_json);
extern int stateset_carts_v2_remove_item(StateSetHandle handle, const char* item_id);
extern char* stateset_carts_v2_set_billing_address(StateSetHandle handle, const char* id, const char* address_json);
extern char* stateset_carts_v2_set_shipping(StateSetHandle handle, const char* id, const char* shipping_json);
extern char* stateset_carts_v2_get_shipping_rates(StateSetHandle handle, const char* id);
extern char* stateset_carts_v2_set_payment(StateSetHandle handle, const char* id, const char* payment_json);
extern char* stateset_carts_v2_complete_settled_externally(StateSetHandle handle, const char* id);
extern char* stateset_carts_v2_get_abandoned(StateSetHandle handle);
extern char* stateset_carts_v2_get_expired(StateSetHandle handle);
extern char* stateset_carts_v2_count(StateSetHandle handle, const char* filter_json);

// Shipments v2 API
extern char* stateset_shipments_v2_get_by_number(StateSetHandle handle, const char* shipment_number);
extern char* stateset_shipments_v2_get_by_tracking(StateSetHandle handle, const char* tracking_number);
extern char* stateset_shipments_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_shipments_v2_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_shipments_v2_mark_processing(StateSetHandle handle, const char* id);
extern char* stateset_shipments_v2_mark_ready(StateSetHandle handle, const char* id);
extern char* stateset_shipments_v2_mark_in_transit(StateSetHandle handle, const char* id);
extern char* stateset_shipments_v2_mark_out_for_delivery(StateSetHandle handle, const char* id);
extern char* stateset_shipments_v2_mark_failed(StateSetHandle handle, const char* id);
extern char* stateset_shipments_v2_hold(StateSetHandle handle, const char* id);
extern char* stateset_shipments_v2_add_item(StateSetHandle handle, const char* shipment_id, const char* item_json);
extern int stateset_shipments_v2_remove_item(StateSetHandle handle, const char* item_id);
extern char* stateset_shipments_v2_add_item_with_version(StateSetHandle handle, const char* shipment_id, const char* item_json, int expected_version, int has_expected_version);
extern int stateset_shipments_v2_remove_item_with_version(StateSetHandle handle, const char* item_id, int expected_version, int has_expected_version);
extern char* stateset_shipments_v2_get_items(StateSetHandle handle, const char* shipment_id);
extern char* stateset_shipments_v2_add_event(StateSetHandle handle, const char* shipment_id, const char* event_json);
extern char* stateset_shipments_v2_get_events(StateSetHandle handle, const char* shipment_id);
extern char* stateset_shipments_v2_count(StateSetHandle handle, const char* filter_json);

// Returns v2 API
extern char* stateset_returns_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_returns_v2_list_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_returns_v2_list_for_customer(StateSetHandle handle, const char* customer_id);
extern char* stateset_returns_v2_mark_received(StateSetHandle handle, const char* id);
extern char* stateset_returns_v2_cancel(StateSetHandle handle, const char* id);
extern char* stateset_returns_v2_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_returns_v2_add_tracking(StateSetHandle handle, const char* id, const char* tracking_number);
extern char* stateset_returns_v2_list_pending(StateSetHandle handle);
extern char* stateset_returns_v2_set_item_disposition(StateSetHandle handle, const char* return_id, const char* item_id, const char* input_json);

// Invoices v2 API
extern char* stateset_invoices_v2_get_by_number(StateSetHandle handle, const char* invoice_number);
extern char* stateset_invoices_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_invoices_v2_for_customer(StateSetHandle handle, const char* customer_id);
extern char* stateset_invoices_v2_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_invoices_v2_mark_viewed(StateSetHandle handle, const char* id);
extern char* stateset_invoices_v2_write_off(StateSetHandle handle, const char* id);
extern char* stateset_invoices_v2_dispute(StateSetHandle handle, const char* id);
extern char* stateset_invoices_v2_add_item(StateSetHandle handle, const char* invoice_id, const char* item_json);
extern char* stateset_invoices_v2_update_item(StateSetHandle handle, const char* item_id, const char* item_json);
extern int stateset_invoices_v2_remove_item(StateSetHandle handle, const char* item_id);
extern char* stateset_invoices_v2_get_items(StateSetHandle handle, const char* invoice_id);
extern char* stateset_invoices_v2_recalculate(StateSetHandle handle, const char* id);
extern char* stateset_invoices_v2_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_invoices_v2_customer_balance(StateSetHandle handle, const char* customer_id);
*/
import "C"

import (
	"encoding/json"
	"unsafe"
)

func parseCoreV2Unit(rc C.int) error {
	if rc == 0 {
		return nil
	}
	return lastKernelError()
}

func parseCoreV2Bool(rc C.int) (bool, error) {
	if rc == 1 {
		return true, nil
	}
	if rc == 0 {
		return false, nil
	}
	return false, lastKernelError()
}

func parseCoreV2Uint64(cstr *C.char) (uint64, error) {
	if cstr == nil {
		return 0, lastKernelError()
	}
	raw := goStringFree(cstr)
	var out uint64
	if err := json.Unmarshal([]byte(raw), &out); err != nil {
		return 0, err
	}
	return out, nil
}

func parseCoreV2String(cstr *C.char) (string, error) {
	if cstr == nil {
		return "", lastKernelError()
	}
	raw := goStringFree(cstr)
	var out string
	if err := json.Unmarshal([]byte(raw), &out); err != nil {
		return "", err
	}
	return out, nil
}

func marshalCoreV2JSON(v any) (string, error) {
	b, err := json.Marshal(v)
	if err != nil {
		return "", err
	}
	return string(b), nil
}

func marshalCoreV2OptionalJSON(v any) (string, error) {
	if v == nil {
		return "", nil
	}
	b, err := json.Marshal(v)
	if err != nil {
		return "", err
	}
	if string(b) == "null" {
		return "", nil
	}
	return string(b), nil
}

// =============================================================================
// Core Commerce v2 Models (Exact-Decimal Money & Quantities)
// =============================================================================

// CreateOrderInput configures creating an order from a cart or directly.
type CreateOrderInput struct {
	CustomerID      string      `json:"customer_id"`
	Items           []OrderItem `json:"items"`
	Currency        *string     `json:"currency,omitempty"`
	ShippingAddress *Address    `json:"shipping_address,omitempty"`
	BillingAddress  *Address    `json:"billing_address,omitempty"`
	Notes           *string     `json:"notes,omitempty"`
	PaymentMethod   *string     `json:"payment_method,omitempty"`
	ShippingMethod  *string     `json:"shipping_method,omitempty"`
	TaxAmount       *string     `json:"tax_amount,omitempty"`
	ShippingCost    *string     `json:"shipping_cost,omitempty"`
	DiscountAmount  *string     `json:"discount_amount,omitempty"`
	CouponCode      *string     `json:"coupon_code,omitempty"`
	StockPolicy     *string     `json:"stock_policy,omitempty"`
}

// Address represents a postal address used on orders.
type Address struct {
	Line1      string  `json:"line1"`
	Line2      *string `json:"line2,omitempty"`
	City       string  `json:"city"`
	State      *string `json:"state,omitempty"`
	PostalCode string  `json:"postal_code"`
	Country    string  `json:"country"`
}

// UpdateOrderInput configures updating an existing order.
type UpdateOrderInput struct {
	Status            *string  `json:"status,omitempty"`
	PaymentStatus     *string  `json:"payment_status,omitempty"`
	FulfillmentStatus *string  `json:"fulfillment_status,omitempty"`
	TrackingNumber    *string  `json:"tracking_number,omitempty"`
	Notes             *string  `json:"notes,omitempty"`
	ShippingAddress   *Address `json:"shipping_address,omitempty"`
	BillingAddress    *Address `json:"billing_address,omitempty"`
	VoidPayments      *bool    `json:"void_payments,omitempty"`
}

// OrderLineItem represents a persisted line item on an order.
type OrderLineItem struct {
	ID              string  `json:"id"`
	OrderID         string  `json:"order_id"`
	ProductID       string  `json:"product_id"`
	VariantID       *string `json:"variant_id,omitempty"`
	SKU             string  `json:"sku"`
	Name            string  `json:"name"`
	Quantity        int32   `json:"quantity"`
	ShippedQuantity int32   `json:"shipped_quantity,omitempty"`
	UnitPrice       string  `json:"unit_price"`
	Discount        string  `json:"discount"`
	TaxAmount       string  `json:"tax_amount"`
	Total           string  `json:"total"`
}

// CancelOrderInput configures payment voiding behavior when cancelling an order.
type CancelOrderInput struct {
	VoidPayments bool `json:"void_payments,omitempty"`
}

// RemoveOrderItemInput configures overpayment handling when removing an order item.
type RemoveOrderItemInput struct {
	AllowOverpayment bool `json:"allow_overpayment,omitempty"`
}

// ShipmentLineInput specifies a line item and quantity to ship on an order.
type ShipmentLineInput struct {
	OrderItemID string `json:"order_item_id"`
	Quantity    int32  `json:"quantity"`
}

// OrderFilter filters order queries and counts.
type OrderFilter struct {
	CustomerID        *string `json:"customer_id,omitempty"`
	Status            *string `json:"status,omitempty"`
	PaymentStatus     *string `json:"payment_status,omitempty"`
	FulfillmentStatus *string `json:"fulfillment_status,omitempty"`
	Limit             *uint32 `json:"limit,omitempty"`
	Offset            *uint32 `json:"offset,omitempty"`
}

// UpdatePaymentInput configures updating an existing payment.
type UpdatePaymentInput struct {
	Status          *string `json:"status,omitempty"`
	ExternalID      *string `json:"external_id,omitempty"`
	Processor       *string `json:"processor,omitempty"`
	FailureReason   *string `json:"failure_reason,omitempty"`
	FailureCode     *string `json:"failure_code,omitempty"`
	Metadata        *string `json:"metadata,omitempty"`
	ExpectedVersion *int32  `json:"expected_version,omitempty"`
}

// PaymentFilter filters payment queries and counts.
type PaymentFilter struct {
	OrderID       *string `json:"order_id,omitempty"`
	InvoiceID     *string `json:"invoice_id,omitempty"`
	CustomerID    *string `json:"customer_id,omitempty"`
	Status        *string `json:"status,omitempty"`
	PaymentMethod *string `json:"payment_method,omitempty"`
	Limit         *uint32 `json:"limit,omitempty"`
	Offset        *uint32 `json:"offset,omitempty"`
}

// CreatePaymentMethodInput configures storing a reusable customer payment method.
type CreatePaymentMethodInput struct {
	CustomerID     string  `json:"customer_id"`
	MethodType     string  `json:"method_type"`
	IsDefault      *bool   `json:"is_default,omitempty"`
	CardBrand      *string `json:"card_brand,omitempty"`
	CardLast4      *string `json:"card_last4,omitempty"`
	CardExpMonth   *int32  `json:"card_exp_month,omitempty"`
	CardExpYear    *int32  `json:"card_exp_year,omitempty"`
	CardholderName *string `json:"cardholder_name,omitempty"`
	BankName       *string `json:"bank_name,omitempty"`
	AccountLast4   *string `json:"account_last4,omitempty"`
	ExternalID     *string `json:"external_id,omitempty"`
	BillingAddress *string `json:"billing_address,omitempty"`
}

// StoredPaymentMethod represents a customer's saved payment method.
type StoredPaymentMethod struct {
	ID             string  `json:"id"`
	CustomerID     string  `json:"customer_id"`
	MethodType     string  `json:"method_type"`
	IsDefault      bool    `json:"is_default"`
	CardBrand      *string `json:"card_brand,omitempty"`
	CardLast4      *string `json:"card_last4,omitempty"`
	CardExpMonth   *int32  `json:"card_exp_month,omitempty"`
	CardExpYear    *int32  `json:"card_exp_year,omitempty"`
	CardholderName *string `json:"cardholder_name,omitempty"`
	ExternalID     *string `json:"external_id,omitempty"`
	CreatedAt      string  `json:"created_at"`
}

// SelectedProcessor identifies the payment processor route selected for an authorization.
type SelectedProcessor struct {
	Account   string `json:"account"`
	Provider  string `json:"provider"`
	Reference string `json:"reference"`
}

// UpdateProductInput configures updating a product.
type UpdateProductInput struct {
	Name        *string `json:"name,omitempty"`
	Slug        *string `json:"slug,omitempty"`
	Description *string `json:"description,omitempty"`
	Status      *string `json:"status,omitempty"`
}

// CreateProductVariantInput configures creating or updating a product variant (exact-decimal pricing).
type CreateProductVariantInput struct {
	SKU            string  `json:"sku"`
	Name           *string `json:"name,omitempty"`
	Price          string  `json:"price"`
	CompareAtPrice *string `json:"compare_at_price,omitempty"`
	Cost           *string `json:"cost,omitempty"`
	Barcode        *string `json:"barcode,omitempty"`
	Weight         *string `json:"weight,omitempty"`
	IsDefault      *bool   `json:"is_default,omitempty"`
}

// ProductFilter filters product queries and counts.
type ProductFilter struct {
	Status      *string `json:"status,omitempty"`
	ProductType *string `json:"product_type,omitempty"`
	Search      *string `json:"search,omitempty"`
	Category    *string `json:"category,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// CreateCustomerInput configures creating or finding a customer.
type CreateCustomerInput struct {
	Email            string   `json:"email"`
	FirstName        string   `json:"first_name"`
	LastName         string   `json:"last_name"`
	Phone            *string  `json:"phone,omitempty"`
	AcceptsMarketing *bool    `json:"accepts_marketing,omitempty"`
	Tags             []string `json:"tags,omitempty"`
}

// UpdateCustomerInput configures updating a customer profile.
type UpdateCustomerInput struct {
	Email            *string  `json:"email,omitempty"`
	FirstName        *string  `json:"first_name,omitempty"`
	LastName         *string  `json:"last_name,omitempty"`
	Phone            *string  `json:"phone,omitempty"`
	Status           *string  `json:"status,omitempty"`
	AcceptsMarketing *bool    `json:"accepts_marketing,omitempty"`
	Tags             []string `json:"tags,omitempty"`
}

// CreateCustomerAddressInput configures adding or updating a customer address.
type CreateCustomerAddressInput struct {
	CustomerID  string  `json:"customer_id"`
	AddressType *string `json:"address_type,omitempty"`
	FirstName   string  `json:"first_name"`
	LastName    string  `json:"last_name"`
	Company     *string `json:"company,omitempty"`
	Line1       string  `json:"line1"`
	Line2       *string `json:"line2,omitempty"`
	City        string  `json:"city"`
	State       *string `json:"state,omitempty"`
	PostalCode  string  `json:"postal_code"`
	Country     string  `json:"country"`
	Phone       *string `json:"phone,omitempty"`
	IsDefault   *bool   `json:"is_default,omitempty"`
}

// CustomerAddress represents a saved address for a customer.
type CustomerAddress struct {
	ID          string  `json:"id"`
	CustomerID  string  `json:"customer_id"`
	AddressType string  `json:"address_type"`
	FirstName   string  `json:"first_name"`
	LastName    string  `json:"last_name"`
	Company     *string `json:"company,omitempty"`
	Line1       string  `json:"line1"`
	Line2       *string `json:"line2,omitempty"`
	City        string  `json:"city"`
	State       *string `json:"state,omitempty"`
	PostalCode  string  `json:"postal_code"`
	Country     string  `json:"country"`
	Phone       *string `json:"phone,omitempty"`
	IsDefault   bool    `json:"is_default"`
	CreatedAt   string  `json:"created_at"`
	UpdatedAt   string  `json:"updated_at"`
}

// CustomerFilter filters customer queries and counts.
type CustomerFilter struct {
	Email            *string `json:"email,omitempty"`
	Status           *string `json:"status,omitempty"`
	AcceptsMarketing *bool   `json:"accepts_marketing,omitempty"`
	Search           *string `json:"search,omitempty"`
	Limit            *uint32 `json:"limit,omitempty"`
	Offset           *uint32 `json:"offset,omitempty"`
}

// InventoryTransaction represents a recorded inventory ledger movement.
type InventoryTransaction struct {
	ID              int64   `json:"id"`
	ItemID          int64   `json:"item_id"`
	LocationID      int32   `json:"location_id"`
	TransactionType string  `json:"transaction_type"`
	Quantity        string  `json:"quantity"`
	ReferenceType   *string `json:"reference_type,omitempty"`
	ReferenceID     *string `json:"reference_id,omitempty"`
	Reason          *string `json:"reason,omitempty"`
	CreatedAt       string  `json:"created_at"`
}

// InventoryFilter filters inventory item queries.
type InventoryFilter struct {
	SKU        *string `json:"sku,omitempty"`
	LocationID *int32  `json:"location_id,omitempty"`
	BelowPoint *bool   `json:"below_reorder_point,omitempty"`
	IsActive   *bool   `json:"is_active,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// UpdateCartInput configures updating cart metadata and customer fields.
type UpdateCartInput struct {
	CustomerID      *string      `json:"customer_id,omitempty"`
	CustomerEmail   *string      `json:"customer_email,omitempty"`
	CustomerPhone   *string      `json:"customer_phone,omitempty"`
	CustomerName    *string      `json:"customer_name,omitempty"`
	ShippingAddress *CartAddress `json:"shipping_address,omitempty"`
	BillingAddress  *CartAddress `json:"billing_address,omitempty"`
	ShippingMethod  *string      `json:"shipping_method,omitempty"`
	ShippingCarrier *string      `json:"shipping_carrier,omitempty"`
	ShippingAmount  *string      `json:"shipping_amount,omitempty"`
	CouponCode      *string      `json:"coupon_code,omitempty"`
	DiscountAmount  *string      `json:"discount_amount,omitempty"`
	TaxAmount       *string      `json:"tax_amount,omitempty"`
	Notes           *string      `json:"notes,omitempty"`
}

// UpdateCartItemInput configures updating quantity or pricing on a cart item.
type UpdateCartItemInput struct {
	Quantity       *int32  `json:"quantity,omitempty"`
	UnitPrice      *string `json:"unit_price,omitempty"`
	DiscountAmount *string `json:"discount_amount,omitempty"`
	TaxAmount      *string `json:"tax_amount,omitempty"`
}

// SetCartShippingInput configures shipping method and address on a cart.
type SetCartShippingInput struct {
	ShippingAddress CartAddress `json:"shipping_address"`
	ShippingMethod  *string     `json:"shipping_method,omitempty"`
	ShippingCarrier *string     `json:"shipping_carrier,omitempty"`
	ShippingAmount  *string     `json:"shipping_amount,omitempty"`
}

// SetCartPaymentInput configures payment details on a cart.
type SetCartPaymentInput struct {
	PaymentMethod  string       `json:"payment_method"`
	PaymentToken   *string      `json:"payment_token,omitempty"`
	BillingAddress *CartAddress `json:"billing_address,omitempty"`
}

// ShippingRate represents an available shipping rate option for a cart.
type ShippingRate struct {
	ID            string  `json:"id"`
	Carrier       string  `json:"carrier"`
	Service       string  `json:"service"`
	Description   *string `json:"description,omitempty"`
	Price         string  `json:"price"`
	Currency      string  `json:"currency"`
	EstimatedDays *int32  `json:"estimated_days,omitempty"`
}

// CartFilter filters cart queries and counts.
type CartFilter struct {
	CustomerID    *string `json:"customer_id,omitempty"`
	CustomerEmail *string `json:"customer_email,omitempty"`
	Status        *string `json:"status,omitempty"`
	Limit         *uint32 `json:"limit,omitempty"`
	Offset        *uint32 `json:"offset,omitempty"`
}

// UpdateShipmentInput configures updating a shipment with optional optimistic locking.
type UpdateShipmentInput struct {
	ExpectedVersion   *int32  `json:"expected_version,omitempty"`
	Status            *string `json:"status,omitempty"`
	Carrier           *string `json:"carrier,omitempty"`
	TrackingNumber    *string `json:"tracking_number,omitempty"`
	RecipientName     *string `json:"recipient_name,omitempty"`
	RecipientEmail    *string `json:"recipient_email,omitempty"`
	RecipientPhone    *string `json:"recipient_phone,omitempty"`
	ShippingAddress   *string `json:"shipping_address,omitempty"`
	WeightKg          *string `json:"weight_kg,omitempty"`
	Dimensions        *string `json:"dimensions,omitempty"`
	ShippingCost      *string `json:"shipping_cost,omitempty"`
	EstimatedDelivery *string `json:"estimated_delivery,omitempty"`
	Notes             *string `json:"notes,omitempty"`
}

// CreateShipmentItemInput configures adding an item to a shipment.
type CreateShipmentItemInput struct {
	OrderItemID *string `json:"order_item_id,omitempty"`
	ProductID   *string `json:"product_id,omitempty"`
	SKU         string  `json:"sku"`
	Name        string  `json:"name"`
	Quantity    int32   `json:"quantity"`
}

// AddShipmentEventInput configures appending a tracking event to a shipment.
type AddShipmentEventInput struct {
	EventType   string  `json:"event_type"`
	Location    *string `json:"location,omitempty"`
	Description *string `json:"description,omitempty"`
	EventTime   *string `json:"event_time,omitempty"`
}

// ShipmentFilter filters shipment queries and counts.
type ShipmentFilter struct {
	OrderID        *string `json:"order_id,omitempty"`
	Status         *string `json:"status,omitempty"`
	Carrier        *string `json:"carrier,omitempty"`
	TrackingNumber *string `json:"tracking_number,omitempty"`
	Limit          *uint32 `json:"limit,omitempty"`
	Offset         *uint32 `json:"offset,omitempty"`
}

// UpdateReturnInput configures updating a return request.
type UpdateReturnInput struct {
	Status                  *string `json:"status,omitempty"`
	TrackingNumber          *string `json:"tracking_number,omitempty"`
	RefundAmount            *string `json:"refund_amount,omitempty"`
	RefundMethod            *string `json:"refund_method,omitempty"`
	Notes                   *string `json:"notes,omitempty"`
	WriteOffUndispositioned *bool   `json:"write_off_undispositioned,omitempty"`
}

// ReturnFilter filters return queries and counts.
type ReturnFilter struct {
	OrderID    *string `json:"order_id,omitempty"`
	CustomerID *string `json:"customer_id,omitempty"`
	Status     *string `json:"status,omitempty"`
	Reason     *string `json:"reason,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// ReturnItem represents a line item within a return request.
type ReturnItem struct {
	ID            string  `json:"id"`
	ReturnID      string  `json:"return_id"`
	OrderItemID   string  `json:"order_item_id"`
	SKU           string  `json:"sku"`
	Name          string  `json:"name"`
	Quantity      int32   `json:"quantity"`
	Condition     string  `json:"condition"`
	RefundAmount  string  `json:"refund_amount"`
	Disposition   *string `json:"disposition,omitempty"`
	DispositionAt *string `json:"disposition_at,omitempty"`
}

// SetReturnDispositionInput configures warehouse disposition on a received return item.
type SetReturnDispositionInput struct {
	Disposition   string  `json:"disposition"`
	WarehouseID   *int32  `json:"warehouse_id,omitempty"`
	LocationID    *int32  `json:"location_id,omitempty"`
	BinID         *int32  `json:"bin_id,omitempty"`
	LotID         *string `json:"lot_id,omitempty"`
	SerialNumber  *string `json:"serial_number,omitempty"`
	DispositionBy *string `json:"disposition_by,omitempty"`
	Notes         *string `json:"notes,omitempty"`
}

// UpdateInvoiceInput configures updating an invoice.
type UpdateInvoiceInput struct {
	BillingEmail   *string `json:"billing_email,omitempty"`
	BillingName    *string `json:"billing_name,omitempty"`
	BillingAddress *string `json:"billing_address,omitempty"`
	DueDate        *string `json:"due_date,omitempty"`
	TaxAmount      *string `json:"tax_amount,omitempty"`
	ShippingAmount *string `json:"shipping_amount,omitempty"`
	DiscountAmount *string `json:"discount_amount,omitempty"`
	Notes          *string `json:"notes,omitempty"`
	Terms          *string `json:"terms,omitempty"`
}

// CreateInvoiceItemInput configures adding or updating an invoice line item.
type CreateInvoiceItemInput struct {
	OrderItemID    *string `json:"order_item_id,omitempty"`
	ProductID      *string `json:"product_id,omitempty"`
	SKU            *string `json:"sku,omitempty"`
	Description    string  `json:"description"`
	Quantity       string  `json:"quantity"`
	UnitPrice      string  `json:"unit_price"`
	DiscountAmount *string `json:"discount_amount,omitempty"`
	TaxRate        *string `json:"tax_rate,omitempty"`
	SortOrder      *int32  `json:"sort_order,omitempty"`
}

// InvoiceFilter filters invoice queries and counts.
type InvoiceFilter struct {
	CustomerID  *string `json:"customer_id,omitempty"`
	OrderID     *string `json:"order_id,omitempty"`
	Status      *string `json:"status,omitempty"`
	InvoiceType *string `json:"invoice_type,omitempty"`
	OverdueOnly *bool   `json:"overdue_only,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// =============================================================================
// OrdersAPI v2 Methods (14 methods -> 19/19 = 100%)
// =============================================================================

// CreateFromCart creates an order idempotently bound to a cart.
func (api *OrdersAPI) CreateFromCart(cartID string, input CreateOrderInput) (*Order, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cCartID := C.CString(cartID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cCartID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Order](C.stateset_orders_v2_create_from_cart(api.commerce.handle, cCartID, cJSON))
}

// CreateFromCartWithCoupon creates an order from a cart and atomically redeems a coupon.
func (api *OrdersAPI) CreateFromCartWithCoupon(cartID string, input CreateOrderInput, coupon string) (*Order, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cCartID := C.CString(cartID)
	cJSON := C.CString(payload)
	cCoupon := C.CString(coupon)
	defer C.free(unsafe.Pointer(cCartID))
	defer C.free(unsafe.Pointer(cJSON))
	defer C.free(unsafe.Pointer(cCoupon))
	return parseStorefrontJSON[Order](C.stateset_orders_v2_create_from_cart_with_coupon(api.commerce.handle, cCartID, cJSON, cCoupon))
}

// GetByNumber retrieves an order by its human-readable order number.
func (api *OrdersAPI) GetByNumber(orderNumber string) (*Order, error) {
	cNum := C.CString(orderNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Order](C.stateset_orders_v2_get_by_number(api.commerce.handle, cNum))
}

// Update updates fields on an existing order.
func (api *OrdersAPI) Update(id string, input UpdateOrderInput) (*Order, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Order](C.stateset_orders_v2_update(api.commerce.handle, cID, cJSON))
}

// ListForCustomer lists all orders belonging to a customer.
func (api *OrdersAPI) ListForCustomer(customerID string) ([]Order, error) {
	cCust := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCust))
	return parseStorefrontJSONArray[Order](C.stateset_orders_v2_list_for_customer(api.commerce.handle, cCust))
}

// Delete deletes a pre-fulfillment order and releases its stock reservations.
func (api *OrdersAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_orders_v2_delete(api.commerce.handle, cID))
}

// AddItem appends a line item to an editable order.
func (api *OrdersAPI) AddItem(orderID string, item OrderItem) (*OrderLineItem, error) {
	payload, err := marshalCoreV2JSON(item)
	if err != nil {
		return nil, err
	}
	cOrderID := C.CString(orderID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cOrderID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[OrderLineItem](C.stateset_orders_v2_add_item(api.commerce.handle, cOrderID, cJSON))
}

// RemoveItem removes a line item from an editable order.
func (api *OrdersAPI) RemoveItem(orderID, itemID string) error {
	cOrderID := C.CString(orderID)
	cItemID := C.CString(itemID)
	defer C.free(unsafe.Pointer(cOrderID))
	defer C.free(unsafe.Pointer(cItemID))
	return parseCoreV2Unit(C.stateset_orders_v2_remove_item(api.commerce.handle, cOrderID, cItemID))
}

// RemoveItemWith removes a line item with explicit captured-payment policy.
func (api *OrdersAPI) RemoveItemWith(orderID, itemID string, input RemoveOrderItemInput) error {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return err
	}
	cOrderID := C.CString(orderID)
	cItemID := C.CString(itemID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cOrderID))
	defer C.free(unsafe.Pointer(cItemID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Unit(C.stateset_orders_v2_remove_item_with(api.commerce.handle, cOrderID, cItemID, cJSON))
}

// Count returns the number of orders matching filter (nil for all orders).
func (api *OrdersAPI) Count(filter *OrderFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_orders_v2_count(api.commerce.handle, cJSON))
}

// CancelWith cancels an order with explicit payment-voiding behavior.
func (api *OrdersAPI) CancelWith(id string, input CancelOrderInput) (*Order, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Order](C.stateset_orders_v2_cancel_with(api.commerce.handle, cID, cJSON))
}

// ShipWithTracking ships all remaining order units with an optional tracking number.
func (api *OrdersAPI) ShipWithTracking(id string, trackingNumber *string) (*Order, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	tracking := ""
	if trackingNumber != nil {
		tracking = *trackingNumber
	}
	cTrack := C.CString(tracking)
	defer C.free(unsafe.Pointer(cTrack))
	return parseStorefrontJSON[Order](C.stateset_orders_v2_ship(api.commerce.handle, cID, cTrack))
}

// ShipLines ships specific quantities on specific order lines (partial or full shipment).
func (api *OrdersAPI) ShipLines(id string, trackingNumber *string, lines []ShipmentLineInput) (*Order, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	tracking := ""
	if trackingNumber != nil {
		tracking = *trackingNumber
	}
	cTrack := C.CString(tracking)
	defer C.free(unsafe.Pointer(cTrack))
	linesPayload := ""
	if len(lines) > 0 {
		var err error
		linesPayload, err = marshalCoreV2JSON(lines)
		if err != nil {
			return nil, err
		}
	}
	cLines := C.CString(linesPayload)
	defer C.free(unsafe.Pointer(cLines))
	return parseStorefrontJSON[Order](C.stateset_orders_v2_ship_lines(api.commerce.handle, cID, cTrack, cLines))
}

// Deliver marks an order as delivered.
func (api *OrdersAPI) Deliver(id string) (*Order, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Order](C.stateset_orders_v2_deliver(api.commerce.handle, cID))
}

// =============================================================================
// PaymentsAPI v2 Methods (19 methods -> 25/33, 100% of non-provider-trait methods)
// =============================================================================

// GetByNumber retrieves a payment by its payment number.
func (api *PaymentsAPI) GetByNumber(paymentNumber string) (*Payment, error) {
	cNum := C.CString(paymentNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Payment](C.stateset_payments_v2_get_by_number(api.commerce.handle, cNum))
}

// GetByExternalID retrieves a payment by external processor reference.
func (api *PaymentsAPI) GetByExternalID(externalID string) (*Payment, error) {
	cExt := C.CString(externalID)
	defer C.free(unsafe.Pointer(cExt))
	return parseOptionalStorefrontJSON[Payment](C.stateset_payments_v2_get_by_external_id(api.commerce.handle, cExt))
}

// Update updates fields on a payment.
func (api *PaymentsAPI) Update(id string, input UpdatePaymentInput) (*Payment, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Payment](C.stateset_payments_v2_update(api.commerce.handle, cID, cJSON))
}

// ForOrder returns all payments linked to an order.
func (api *PaymentsAPI) ForOrder(orderID string) ([]Payment, error) {
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Payment](C.stateset_payments_v2_for_order(api.commerce.handle, cID))
}

// ForInvoice returns all payments linked to an invoice.
func (api *PaymentsAPI) ForInvoice(invoiceID string) ([]Payment, error) {
	cID := C.CString(invoiceID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Payment](C.stateset_payments_v2_for_invoice(api.commerce.handle, cID))
}

// OpenCapturesForOrder returns payments still holding unrefunded captured money for an order.
func (api *PaymentsAPI) OpenCapturesForOrder(orderID string) ([]Payment, error) {
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Payment](C.stateset_payments_v2_open_captures_for_order(api.commerce.handle, cID))
}

// MarkProcessing marks a payment as processing.
func (api *PaymentsAPI) MarkProcessing(id string) (*Payment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Payment](C.stateset_payments_v2_mark_processing(api.commerce.handle, cID))
}

// Cancel cancels an uncaptured payment.
func (api *PaymentsAPI) Cancel(id string) (*Payment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Payment](C.stateset_payments_v2_cancel(api.commerce.handle, cID))
}

// GetRefund retrieves a refund by ID.
func (api *PaymentsAPI) GetRefund(id string) (*Refund, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Refund](C.stateset_payments_v2_get_refund(api.commerce.handle, cID))
}

// GetRefunds lists all refunds associated with a payment.
func (api *PaymentsAPI) GetRefunds(paymentID string) ([]Refund, error) {
	cID := C.CString(paymentID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Refund](C.stateset_payments_v2_get_refunds(api.commerce.handle, cID))
}

// CompleteRefund settles a pending refund and updates payment balances atomically.
func (api *PaymentsAPI) CompleteRefund(id string) (*Refund, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Refund](C.stateset_payments_v2_complete_refund(api.commerce.handle, cID))
}

// FailRefund marks a pending refund as failed.
func (api *PaymentsAPI) FailRefund(id, reason string) (*Refund, error) {
	cID := C.CString(id)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[Refund](C.stateset_payments_v2_fail_refund(api.commerce.handle, cID, cReason))
}

// CreatePaymentMethod stores a payment method for a customer.
func (api *PaymentsAPI) CreatePaymentMethod(input CreatePaymentMethodInput) (*StoredPaymentMethod, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[StoredPaymentMethod](C.stateset_payments_v2_create_payment_method(api.commerce.handle, cJSON))
}

// GetPaymentMethods lists all stored payment methods for a customer.
func (api *PaymentsAPI) GetPaymentMethods(customerID string) ([]StoredPaymentMethod, error) {
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[StoredPaymentMethod](C.stateset_payments_v2_get_payment_methods(api.commerce.handle, cID))
}

// DeletePaymentMethod deletes a stored payment method.
func (api *PaymentsAPI) DeletePaymentMethod(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_payments_v2_delete_payment_method(api.commerce.handle, cID))
}

// SetDefaultPaymentMethod sets a stored payment method as the default for a customer.
func (api *PaymentsAPI) SetDefaultPaymentMethod(customerID, methodID string) error {
	cCust := C.CString(customerID)
	cMethod := C.CString(methodID)
	defer C.free(unsafe.Pointer(cCust))
	defer C.free(unsafe.Pointer(cMethod))
	return parseCoreV2Unit(C.stateset_payments_v2_set_default_payment_method(api.commerce.handle, cCust, cMethod))
}

// Count counts payments matching filter (nil for all payments).
func (api *PaymentsAPI) Count(filter *PaymentFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_payments_v2_count(api.commerce.handle, cJSON))
}

// ExpireUnstartedAuthorization atomically expires an authorization older than one hour before processor dispatch.
func (api *PaymentsAPI) ExpireUnstartedAuthorization(id string) (bool, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Bool(C.stateset_payments_v2_expire_unstarted_authorization(api.commerce.handle, cID))
}

// SelectedProcessor returns the processor route selected for a payment, if any.
func (api *PaymentsAPI) SelectedProcessor(id string) (*SelectedProcessor, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[SelectedProcessor](C.stateset_payments_v2_selected_processor(api.commerce.handle, cID))
}

// =============================================================================
// ProductsAPI v2 Methods (14 methods -> 17/17 = 100%)
// =============================================================================

// GetBySlug retrieves a product by its URL slug.
func (api *ProductsAPI) GetBySlug(slug string) (*Product, error) {
	cSlug := C.CString(slug)
	defer C.free(unsafe.Pointer(cSlug))
	return parseOptionalStorefrontJSON[Product](C.stateset_products_v2_get_by_slug(api.commerce.handle, cSlug))
}

// Update updates a product's metadata or status.
func (api *ProductsAPI) Update(id string, input UpdateProductInput) (*Product, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Product](C.stateset_products_v2_update(api.commerce.handle, cID, cJSON))
}

// ListActive returns all active catalog products.
func (api *ProductsAPI) ListActive() ([]Product, error) {
	return parseStorefrontJSONArray[Product](C.stateset_products_v2_list_active(api.commerce.handle))
}

// Delete archives/deletes a product.
func (api *ProductsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_products_v2_delete(api.commerce.handle, cID))
}

// AddVariant adds a new variant (SKU) to a product using exact-decimal pricing.
func (api *ProductsAPI) AddVariant(productID string, variant CreateProductVariantInput) (*ProductVariant, error) {
	payload, err := marshalCoreV2JSON(variant)
	if err != nil {
		return nil, err
	}
	cProdID := C.CString(productID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cProdID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ProductVariant](C.stateset_products_v2_add_variant(api.commerce.handle, cProdID, cJSON))
}

// GetVariant retrieves a product variant by ID.
func (api *ProductsAPI) GetVariant(id string) (*ProductVariant, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ProductVariant](C.stateset_products_v2_get_variant(api.commerce.handle, cID))
}

// GetVariantBySKU retrieves a product variant by SKU.
func (api *ProductsAPI) GetVariantBySKU(sku string) (*ProductVariant, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseOptionalStorefrontJSON[ProductVariant](C.stateset_products_v2_get_variant_by_sku(api.commerce.handle, cSKU))
}

// UpdateVariant updates an existing product variant.
func (api *ProductsAPI) UpdateVariant(id string, variant CreateProductVariantInput) (*ProductVariant, error) {
	payload, err := marshalCoreV2JSON(variant)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ProductVariant](C.stateset_products_v2_update_variant(api.commerce.handle, cID, cJSON))
}

// DeleteVariant deletes a product variant.
func (api *ProductsAPI) DeleteVariant(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_products_v2_delete_variant(api.commerce.handle, cID))
}

// GetVariants lists all variants belonging to a product.
func (api *ProductsAPI) GetVariants(productID string) ([]ProductVariant, error) {
	cProdID := C.CString(productID)
	defer C.free(unsafe.Pointer(cProdID))
	return parseStorefrontJSONArray[ProductVariant](C.stateset_products_v2_get_variants(api.commerce.handle, cProdID))
}

// Count counts products matching filter (nil for all products).
func (api *ProductsAPI) Count(filter *ProductFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_products_v2_count(api.commerce.handle, cJSON))
}

// Activate activates a product so its SKUs are purchasable.
func (api *ProductsAPI) Activate(id string) (*Product, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Product](C.stateset_products_v2_activate(api.commerce.handle, cID))
}

// Archive archives a product.
func (api *ProductsAPI) Archive(id string) (*Product, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Product](C.stateset_products_v2_archive(api.commerce.handle, cID))
}

// Search searches active products by name or description.
func (api *ProductsAPI) Search(query string) ([]Product, error) {
	cQuery := C.CString(query)
	defer C.free(unsafe.Pointer(cQuery))
	return parseStorefrontJSONArray[Product](C.stateset_products_v2_search(api.commerce.handle, cQuery))
}

// =============================================================================
// CustomersAPI v2 Methods (10 methods -> 14/14 = 100%)
// =============================================================================

// GetByEmail retrieves a customer by email address.
func (api *CustomersAPI) GetByEmail(email string) (*Customer, error) {
	cEmail := C.CString(email)
	defer C.free(unsafe.Pointer(cEmail))
	return parseOptionalStorefrontJSON[Customer](C.stateset_customers_v2_get_by_email(api.commerce.handle, cEmail))
}

// Update updates a customer's profile.
func (api *CustomersAPI) Update(id string, input UpdateCustomerInput) (*Customer, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Customer](C.stateset_customers_v2_update(api.commerce.handle, cID, cJSON))
}

// Anonymize performs GDPR erasure on a customer account and removes all addresses.
func (api *CustomersAPI) Anonymize(id string) (*Customer, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Customer](C.stateset_customers_v2_anonymize(api.commerce.handle, cID))
}

// AddAddress adds a new address for a customer.
func (api *CustomersAPI) AddAddress(input CreateCustomerAddressInput) (*CustomerAddress, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CustomerAddress](C.stateset_customers_v2_add_address(api.commerce.handle, cJSON))
}

// GetAddresses lists all saved addresses for a customer.
func (api *CustomersAPI) GetAddresses(customerID string) ([]CustomerAddress, error) {
	cCust := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCust))
	return parseStorefrontJSONArray[CustomerAddress](C.stateset_customers_v2_get_addresses(api.commerce.handle, cCust))
}

// UpdateAddress updates a customer address.
func (api *CustomersAPI) UpdateAddress(addressID string, input CreateCustomerAddressInput) (*CustomerAddress, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cAddrID := C.CString(addressID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cAddrID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CustomerAddress](C.stateset_customers_v2_update_address(api.commerce.handle, cAddrID, cJSON))
}

// DeleteAddress deletes a customer address.
func (api *CustomersAPI) DeleteAddress(addressID string) error {
	cAddrID := C.CString(addressID)
	defer C.free(unsafe.Pointer(cAddrID))
	return parseCoreV2Unit(C.stateset_customers_v2_delete_address(api.commerce.handle, cAddrID))
}

// SetDefaultAddress sets a customer's default shipping or billing address ("shipping", "billing", or "both").
func (api *CustomersAPI) SetDefaultAddress(customerID, addressID, addressType string) error {
	cCust := C.CString(customerID)
	cAddr := C.CString(addressID)
	cType := C.CString(addressType)
	defer C.free(unsafe.Pointer(cCust))
	defer C.free(unsafe.Pointer(cAddr))
	defer C.free(unsafe.Pointer(cType))
	return parseCoreV2Unit(C.stateset_customers_v2_set_default_address(api.commerce.handle, cCust, cAddr, cType))
}

// Count counts customers matching filter (nil for all customers).
func (api *CustomersAPI) Count(filter *CustomerFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_customers_v2_count(api.commerce.handle, cJSON))
}

// FindOrCreate atomically finds an existing active customer by email or creates a new one.
func (api *CustomersAPI) FindOrCreate(input CreateCustomerInput) (*Customer, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Customer](C.stateset_customers_v2_find_or_create(api.commerce.handle, cJSON))
}

// =============================================================================
// InventoryAPI v2 Methods (14 methods -> 17/17 = 100%, exact-decimal)
// =============================================================================

// GetItem retrieves an inventory item by numeric ID.
func (api *InventoryAPI) GetItem(id int64) (*InventoryItem, error) {
	return parseOptionalStorefrontJSON[InventoryItem](C.stateset_inventory_v2_get_item(api.commerce.handle, C.int64_t(id)))
}

// GetItemBySKU retrieves an inventory item by SKU.
func (api *InventoryAPI) GetItemBySKU(sku string) (*InventoryItem, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseOptionalStorefrontJSON[InventoryItem](C.stateset_inventory_v2_get_item_by_sku(api.commerce.handle, cSKU))
}

// AdjustAtLocation adjusts inventory at a specific location using an exact-decimal quantity string.
func (api *InventoryAPI) AdjustAtLocation(sku string, locationID int32, quantity, reason string) (*InventoryTransaction, error) {
	cSKU := C.CString(sku)
	cQty := C.CString(quantity)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cSKU))
	defer C.free(unsafe.Pointer(cQty))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[InventoryTransaction](C.stateset_inventory_v2_adjust_at_location(api.commerce.handle, cSKU, C.int(locationID), cQty, cReason))
}

// Reserve reserves inventory for a reference using an exact-decimal quantity string.
func (api *InventoryAPI) Reserve(sku, quantity, referenceType, referenceID string, expiresInSeconds *int64) (*InventoryReservation, error) {
	cSKU := C.CString(sku)
	cQty := C.CString(quantity)
	cRefType := C.CString(referenceType)
	cRefID := C.CString(referenceID)
	defer C.free(unsafe.Pointer(cSKU))
	defer C.free(unsafe.Pointer(cQty))
	defer C.free(unsafe.Pointer(cRefType))
	defer C.free(unsafe.Pointer(cRefID))
	var exp int64
	if expiresInSeconds != nil {
		exp = *expiresInSeconds
	}
	return parseStorefrontJSON[InventoryReservation](C.stateset_inventory_v2_reserve(api.commerce.handle, cSKU, cQty, cRefType, cRefID, C.int64_t(exp)))
}

// ReleaseReservation releases an inventory reservation back to available stock.
func (api *InventoryAPI) ReleaseReservation(reservationID string) error {
	cID := C.CString(reservationID)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_inventory_v2_release_reservation(api.commerce.handle, cID))
}

// ConfirmReservation confirms a pending inventory reservation.
func (api *InventoryAPI) ConfirmReservation(reservationID string) error {
	cID := C.CString(reservationID)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_inventory_v2_confirm_reservation(api.commerce.handle, cID))
}

// FulfillOrderStock deducts confirmed holds for a shipped order from physical inventory.
func (api *InventoryAPI) FulfillOrderStock(orderID string) error {
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_inventory_v2_fulfill_order_stock(api.commerce.handle, cID))
}

// GetReservation retrieves a single inventory reservation by ID.
func (api *InventoryAPI) GetReservation(reservationID string) (*InventoryReservation, error) {
	cID := C.CString(reservationID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[InventoryReservation](C.stateset_inventory_v2_get_reservation(api.commerce.handle, cID))
}

// ListReservationsByReference lists inventory reservations for a reference type and ID.
func (api *InventoryAPI) ListReservationsByReference(referenceType, referenceID string) ([]InventoryReservation, error) {
	cRefType := C.CString(referenceType)
	cRefID := C.CString(referenceID)
	defer C.free(unsafe.Pointer(cRefType))
	defer C.free(unsafe.Pointer(cRefID))
	return parseStorefrontJSONArray[InventoryReservation](C.stateset_inventory_v2_list_reservations_by_reference(api.commerce.handle, cRefType, cRefID))
}

// ExpireReservations sweeps up to limit stale reservations expired before nowRFC3339 (empty string uses current UTC time).
func (api *InventoryAPI) ExpireReservations(nowRFC3339 string, limit int) (uint64, error) {
	cNow := C.CString(nowRFC3339)
	defer C.free(unsafe.Pointer(cNow))
	return parseCoreV2Uint64(C.stateset_inventory_v2_expire_reservations(api.commerce.handle, cNow, C.int(limit)))
}

// List lists inventory items matching filter (nil for all items).
func (api *InventoryAPI) List(filter *InventoryFilter) ([]InventoryItem, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[InventoryItem](C.stateset_inventory_v2_list(api.commerce.handle, cJSON))
}

// GetReorderNeeded lists stock levels for items below their reorder point.
func (api *InventoryAPI) GetReorderNeeded() ([]StockLevel, error) {
	return parseStorefrontJSONArray[StockLevel](C.stateset_inventory_v2_get_reorder_needed(api.commerce.handle))
}

// GetTransactions retrieves transaction history for an inventory item.
func (api *InventoryAPI) GetTransactions(itemID int64, limit int) ([]InventoryTransaction, error) {
	return parseStorefrontJSONArray[InventoryTransaction](C.stateset_inventory_v2_get_transactions(api.commerce.handle, C.int64_t(itemID), C.int(limit)))
}

// HasStock checks whether a SKU has at least the requested exact-decimal available quantity.
func (api *InventoryAPI) HasStock(sku, quantity string) (bool, error) {
	cSKU := C.CString(sku)
	cQty := C.CString(quantity)
	defer C.free(unsafe.Pointer(cSKU))
	defer C.free(unsafe.Pointer(cQty))
	return parseCoreV2Bool(C.stateset_inventory_v2_has_stock(api.commerce.handle, cSKU, cQty))
}

// =============================================================================
// CartsAPI v2 Methods (14 methods -> 33/33 = 100%)
// =============================================================================

// GetByNumber retrieves a cart by cart number.
func (api *CartsAPI) GetByNumber(cartNumber string) (*Cart, error) {
	cNum := C.CString(cartNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Cart](C.stateset_carts_v2_get_by_number(api.commerce.handle, cNum))
}

// Update updates fields on an active cart.
func (api *CartsAPI) Update(id string, input UpdateCartInput) (*Cart, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Cart](C.stateset_carts_v2_update(api.commerce.handle, cID, cJSON))
}

// ForCustomer lists all carts belonging to a customer.
func (api *CartsAPI) ForCustomer(customerID string) ([]Cart, error) {
	cCust := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCust))
	return parseStorefrontJSONArray[Cart](C.stateset_carts_v2_for_customer(api.commerce.handle, cCust))
}

// Delete deletes a cart by ID.
func (api *CartsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_carts_v2_delete(api.commerce.handle, cID))
}

// UpdateItem updates quantity or exact-decimal pricing on a cart item.
func (api *CartsAPI) UpdateItem(itemID string, input UpdateCartItemInput) (*CartItem, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cItemID := C.CString(itemID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cItemID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CartItem](C.stateset_carts_v2_update_item(api.commerce.handle, cItemID, cJSON))
}

// RemoveItem removes a single item from a cart.
func (api *CartsAPI) RemoveItem(itemID string) error {
	cItemID := C.CString(itemID)
	defer C.free(unsafe.Pointer(cItemID))
	return parseCoreV2Unit(C.stateset_carts_v2_remove_item(api.commerce.handle, cItemID))
}

// SetBillingAddress sets the billing address on a cart.
func (api *CartsAPI) SetBillingAddress(id string, address CartAddress) (*Cart, error) {
	payload, err := marshalCoreV2JSON(address)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Cart](C.stateset_carts_v2_set_billing_address(api.commerce.handle, cID, cJSON))
}

// SetShipping sets shipping method, carrier, address, and optional exact amount on a cart.
func (api *CartsAPI) SetShipping(id string, shipping SetCartShippingInput) (*Cart, error) {
	payload, err := marshalCoreV2JSON(shipping)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Cart](C.stateset_carts_v2_set_shipping(api.commerce.handle, cID, cJSON))
}

// GetShippingRates retrieves available shipping rate options for a cart.
func (api *CartsAPI) GetShippingRates(id string) ([]ShippingRate, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ShippingRate](C.stateset_carts_v2_get_shipping_rates(api.commerce.handle, cID))
}

// SetPayment attaches a payment method and token to a cart.
func (api *CartsAPI) SetPayment(id string, payment SetCartPaymentInput) (*Cart, error) {
	payload, err := marshalCoreV2JSON(payment)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Cart](C.stateset_carts_v2_set_payment(api.commerce.handle, cID, cJSON))
}

// CompleteSettledExternally completes checkout for a cart already settled by an external PSP.
func (api *CartsAPI) CompleteSettledExternally(id string) (*CheckoutResult, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[CheckoutResult](C.stateset_carts_v2_complete_settled_externally(api.commerce.handle, cID))
}

// GetAbandoned returns abandoned carts for recovery workflows.
func (api *CartsAPI) GetAbandoned() ([]Cart, error) {
	return parseStorefrontJSONArray[Cart](C.stateset_carts_v2_get_abandoned(api.commerce.handle))
}

// GetExpired returns expired carts.
func (api *CartsAPI) GetExpired() ([]Cart, error) {
	return parseStorefrontJSONArray[Cart](C.stateset_carts_v2_get_expired(api.commerce.handle))
}

// Count counts carts matching filter (nil for all carts).
func (api *CartsAPI) Count(filter *CartFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_carts_v2_count(api.commerce.handle, cJSON))
}

// =============================================================================
// ShipmentsAPI v2 Methods (18 methods -> 24/25, 100% of non-provider methods)
// =============================================================================

// GetByNumber retrieves a shipment by shipment number.
func (api *ShipmentsAPI) GetByNumber(shipmentNumber string) (*Shipment, error) {
	cNum := C.CString(shipmentNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Shipment](C.stateset_shipments_v2_get_by_number(api.commerce.handle, cNum))
}

// GetByTracking retrieves a shipment by carrier tracking number.
func (api *ShipmentsAPI) GetByTracking(trackingNumber string) (*Shipment, error) {
	cTrack := C.CString(trackingNumber)
	defer C.free(unsafe.Pointer(cTrack))
	return parseOptionalStorefrontJSON[Shipment](C.stateset_shipments_v2_get_by_tracking(api.commerce.handle, cTrack))
}

// Update updates a shipment with optional optimistic-concurrency version check.
func (api *ShipmentsAPI) Update(id string, input UpdateShipmentInput) (*Shipment, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Shipment](C.stateset_shipments_v2_update(api.commerce.handle, cID, cJSON))
}

// ForOrder lists all shipments belonging to an order.
func (api *ShipmentsAPI) ForOrder(orderID string) ([]Shipment, error) {
	cOrderID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cOrderID))
	return parseStorefrontJSONArray[Shipment](C.stateset_shipments_v2_for_order(api.commerce.handle, cOrderID))
}

// MarkProcessing marks a shipment as processing.
func (api *ShipmentsAPI) MarkProcessing(id string) (*Shipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Shipment](C.stateset_shipments_v2_mark_processing(api.commerce.handle, cID))
}

// MarkReady marks a shipment as ready to ship.
func (api *ShipmentsAPI) MarkReady(id string) (*Shipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Shipment](C.stateset_shipments_v2_mark_ready(api.commerce.handle, cID))
}

// MarkInTransit marks a shipment as in transit.
func (api *ShipmentsAPI) MarkInTransit(id string) (*Shipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Shipment](C.stateset_shipments_v2_mark_in_transit(api.commerce.handle, cID))
}

// MarkOutForDelivery marks a shipment as out for delivery.
func (api *ShipmentsAPI) MarkOutForDelivery(id string) (*Shipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Shipment](C.stateset_shipments_v2_mark_out_for_delivery(api.commerce.handle, cID))
}

// MarkFailed marks a shipment as failed delivery.
func (api *ShipmentsAPI) MarkFailed(id string) (*Shipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Shipment](C.stateset_shipments_v2_mark_failed(api.commerce.handle, cID))
}

// Hold places a shipment on hold.
func (api *ShipmentsAPI) Hold(id string) (*Shipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Shipment](C.stateset_shipments_v2_hold(api.commerce.handle, cID))
}

// AddItem adds an item to a shipment.
func (api *ShipmentsAPI) AddItem(shipmentID string, item CreateShipmentItemInput) (*ShipmentItem, error) {
	payload, err := marshalCoreV2JSON(item)
	if err != nil {
		return nil, err
	}
	cShipID := C.CString(shipmentID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cShipID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ShipmentItem](C.stateset_shipments_v2_add_item(api.commerce.handle, cShipID, cJSON))
}

// RemoveItem removes an item from a shipment.
func (api *ShipmentsAPI) RemoveItem(itemID string) error {
	cItemID := C.CString(itemID)
	defer C.free(unsafe.Pointer(cItemID))
	return parseCoreV2Unit(C.stateset_shipments_v2_remove_item(api.commerce.handle, cItemID))
}

// AddItemWithVersion adds an item to a shipment guarded by an optional parent version precondition.
func (api *ShipmentsAPI) AddItemWithVersion(shipmentID string, item CreateShipmentItemInput, expectedVersion *int32) (*ShipmentItem, error) {
	payload, err := marshalCoreV2JSON(item)
	if err != nil {
		return nil, err
	}
	cShipID := C.CString(shipmentID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cShipID))
	defer C.free(unsafe.Pointer(cJSON))
	ver := C.int(0)
	hasVer := C.int(0)
	if expectedVersion != nil {
		ver = C.int(*expectedVersion)
		hasVer = C.int(1)
	}
	return parseStorefrontJSON[ShipmentItem](C.stateset_shipments_v2_add_item_with_version(api.commerce.handle, cShipID, cJSON, ver, hasVer))
}

// RemoveItemWithVersion removes an item guarded by an optional parent version precondition.
func (api *ShipmentsAPI) RemoveItemWithVersion(itemID string, expectedVersion *int32) error {
	cItemID := C.CString(itemID)
	defer C.free(unsafe.Pointer(cItemID))
	ver := C.int(0)
	hasVer := C.int(0)
	if expectedVersion != nil {
		ver = C.int(*expectedVersion)
		hasVer = C.int(1)
	}
	return parseCoreV2Unit(C.stateset_shipments_v2_remove_item_with_version(api.commerce.handle, cItemID, ver, hasVer))
}

// GetItems retrieves all items packed in a shipment.
func (api *ShipmentsAPI) GetItems(shipmentID string) ([]ShipmentItem, error) {
	cShipID := C.CString(shipmentID)
	defer C.free(unsafe.Pointer(cShipID))
	return parseStorefrontJSONArray[ShipmentItem](C.stateset_shipments_v2_get_items(api.commerce.handle, cShipID))
}

// AddEvent appends a tracking event to a shipment's history.
func (api *ShipmentsAPI) AddEvent(shipmentID string, event AddShipmentEventInput) (*ShipmentEvent, error) {
	payload, err := marshalCoreV2JSON(event)
	if err != nil {
		return nil, err
	}
	cShipID := C.CString(shipmentID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cShipID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ShipmentEvent](C.stateset_shipments_v2_add_event(api.commerce.handle, cShipID, cJSON))
}

// GetEvents lists tracking events recorded for a shipment.
func (api *ShipmentsAPI) GetEvents(shipmentID string) ([]ShipmentEvent, error) {
	cShipID := C.CString(shipmentID)
	defer C.free(unsafe.Pointer(cShipID))
	return parseStorefrontJSONArray[ShipmentEvent](C.stateset_shipments_v2_get_events(api.commerce.handle, cShipID))
}

// Count counts shipments matching filter (nil for all shipments).
func (api *ShipmentsAPI) Count(filter *ShipmentFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_shipments_v2_count(api.commerce.handle, cJSON))
}

// =============================================================================
// ReturnsAPI v2 Methods (9 methods -> 15/15 = 100%)
// =============================================================================

// Update updates a return request.
func (api *ReturnsAPI) Update(id string, input UpdateReturnInput) (*Return, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Return](C.stateset_returns_v2_update(api.commerce.handle, cID, cJSON))
}

// ListForOrder lists all returns for an order.
func (api *ReturnsAPI) ListForOrder(orderID string) ([]Return, error) {
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Return](C.stateset_returns_v2_list_for_order(api.commerce.handle, cID))
}

// ListForCustomer lists all returns for a customer.
func (api *ReturnsAPI) ListForCustomer(customerID string) ([]Return, error) {
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Return](C.stateset_returns_v2_list_for_customer(api.commerce.handle, cID))
}

// MarkReceived marks a return as physically received at the warehouse.
func (api *ReturnsAPI) MarkReceived(id string) (*Return, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Return](C.stateset_returns_v2_mark_received(api.commerce.handle, cID))
}

// Cancel cancels a return request.
func (api *ReturnsAPI) Cancel(id string) (*Return, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Return](C.stateset_returns_v2_cancel(api.commerce.handle, cID))
}

// Count counts returns matching filter (nil for all returns).
func (api *ReturnsAPI) Count(filter *ReturnFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_returns_v2_count(api.commerce.handle, cJSON))
}

// AddTracking attaches a return shipping tracking number and moves the return to in_transit.
func (api *ReturnsAPI) AddTracking(id, trackingNumber string) (*Return, error) {
	cID := C.CString(id)
	cTrack := C.CString(trackingNumber)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cTrack))
	return parseStorefrontJSON[Return](C.stateset_returns_v2_add_tracking(api.commerce.handle, cID, cTrack))
}

// ListPending returns all return requests awaiting approval.
func (api *ReturnsAPI) ListPending() ([]Return, error) {
	return parseStorefrontJSONArray[Return](C.stateset_returns_v2_list_pending(api.commerce.handle))
}

// SetItemDisposition records the warehouse disposition for a received return item atomically.
func (api *ReturnsAPI) SetItemDisposition(returnID, itemID string, input SetReturnDispositionInput) (*ReturnItem, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cRetID := C.CString(returnID)
	cItemID := C.CString(itemID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cRetID))
	defer C.free(unsafe.Pointer(cItemID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ReturnItem](C.stateset_returns_v2_set_item_disposition(api.commerce.handle, cRetID, cItemID, cJSON))
}

// =============================================================================
// InvoicesAPI v2 Methods (14 methods -> 21/21 = 100%, exact-decimal)
// =============================================================================

// GetByNumber retrieves an invoice by invoice number.
func (api *InvoicesAPI) GetByNumber(invoiceNumber string) (*Invoice, error) {
	cNum := C.CString(invoiceNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Invoice](C.stateset_invoices_v2_get_by_number(api.commerce.handle, cNum))
}

// Update updates fields on an invoice.
func (api *InvoicesAPI) Update(id string, input UpdateInvoiceInput) (*Invoice, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Invoice](C.stateset_invoices_v2_update(api.commerce.handle, cID, cJSON))
}

// ForCustomer lists all invoices for a customer.
func (api *InvoicesAPI) ForCustomer(customerID string) ([]Invoice, error) {
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Invoice](C.stateset_invoices_v2_for_customer(api.commerce.handle, cID))
}

// ForOrder lists all invoices linked to an order.
func (api *InvoicesAPI) ForOrder(orderID string) ([]Invoice, error) {
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Invoice](C.stateset_invoices_v2_for_order(api.commerce.handle, cID))
}

// MarkViewed marks an invoice as viewed by the customer.
func (api *InvoicesAPI) MarkViewed(id string) (*Invoice, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Invoice](C.stateset_invoices_v2_mark_viewed(api.commerce.handle, cID))
}

// WriteOff marks an uncollectible invoice as written off.
func (api *InvoicesAPI) WriteOff(id string) (*Invoice, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Invoice](C.stateset_invoices_v2_write_off(api.commerce.handle, cID))
}

// Dispute marks an invoice as disputed.
func (api *InvoicesAPI) Dispute(id string) (*Invoice, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Invoice](C.stateset_invoices_v2_dispute(api.commerce.handle, cID))
}

// AddItem appends an exact-decimal line item to an invoice.
func (api *InvoicesAPI) AddItem(invoiceID string, item CreateInvoiceItemInput) (*InvoiceItem, error) {
	payload, err := marshalCoreV2JSON(item)
	if err != nil {
		return nil, err
	}
	cInvID := C.CString(invoiceID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cInvID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[InvoiceItem](C.stateset_invoices_v2_add_item(api.commerce.handle, cInvID, cJSON))
}

// UpdateItem updates an existing invoice line item.
func (api *InvoicesAPI) UpdateItem(itemID string, item CreateInvoiceItemInput) (*InvoiceItem, error) {
	payload, err := marshalCoreV2JSON(item)
	if err != nil {
		return nil, err
	}
	cItemID := C.CString(itemID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cItemID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[InvoiceItem](C.stateset_invoices_v2_update_item(api.commerce.handle, cItemID, cJSON))
}

// RemoveItem removes a line item from an invoice.
func (api *InvoicesAPI) RemoveItem(itemID string) error {
	cItemID := C.CString(itemID)
	defer C.free(unsafe.Pointer(cItemID))
	return parseCoreV2Unit(C.stateset_invoices_v2_remove_item(api.commerce.handle, cItemID))
}

// GetItems lists all line items on an invoice.
func (api *InvoicesAPI) GetItems(invoiceID string) ([]InvoiceItem, error) {
	cInvID := C.CString(invoiceID)
	defer C.free(unsafe.Pointer(cInvID))
	return parseStorefrontJSONArray[InvoiceItem](C.stateset_invoices_v2_get_items(api.commerce.handle, cInvID))
}

// Recalculate recomputes subtotal, tax, and total for an invoice.
func (api *InvoicesAPI) Recalculate(id string) (*Invoice, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Invoice](C.stateset_invoices_v2_recalculate(api.commerce.handle, cID))
}

// Count counts invoices matching filter (nil for all invoices).
func (api *InvoicesAPI) Count(filter *InvoiceFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_invoices_v2_count(api.commerce.handle, cJSON))
}

// CustomerBalance returns the exact-decimal outstanding invoice balance for a customer.
func (api *InvoicesAPI) CustomerBalance(customerID string) (string, error) {
	cCust := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCust))
	return parseCoreV2String(C.stateset_invoices_v2_customer_balance(api.commerce.handle, cCust))
}
