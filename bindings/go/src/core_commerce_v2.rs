//! Core Commerce v2 C FFI bindings for Go — completing full engine parity across
//! Orders, Payments, Products, Customers, Inventory, Carts, Shipments, Returns,
//! and Invoices.
//!
//! All monetary amounts and exact quantities cross the FFI boundary as exact
//! base-10 decimal strings (never floating-point). Symbol namespaces
//! (`stateset_orders_v2_*`, `stateset_payments_v2_*`, `stateset_products_v2_*`,
//! `stateset_customers_v2_*`, `stateset_inventory_v2_*`, `stateset_carts_v2_*`,
//! `stateset_shipments_v2_*`, `stateset_returns_v2_*`, `stateset_invoices_v2_*`)
//! are intentionally disjoint from legacy `v1.x` exports in `lib.rs` to preserve
//! strict C ABI compatibility.

use super::finance_tax::{
    bool_result, optional_json_result, parse_decimal_str, parse_json, parse_json_or_default,
    parse_uuid, unit_result,
};
use super::*;
use crate::kernel::json_result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use stateset_core::{
    AddShipmentEvent, AddressType, CancelOrder, CartAddress, CartFilter, CartId, CreateCustomer,
    CreateCustomerAddress, CreateInvoiceItem, CreateOrder, CreateOrderItem, CreatePaymentMethod,
    CreateProductVariant, CreateShipmentItem, CustomerFilter, CustomerId, InventoryFilter,
    InvoiceFilter, OrderFilter, OrderId, OrderItemId, PaymentFilter, PaymentId, ProductFilter,
    ProductId, RemoveOrderItem, ReturnFilter, ReturnId, SetCartPayment, SetCartShipping,
    SetReturnDisposition, ShipmentFilter, ShipmentId, ShipmentLineInput, ShipmentStatus,
    ShippingCarrier, UpdateCart, UpdateCartItem, UpdateCustomer, UpdateInvoice, UpdateOrder,
    UpdatePayment, UpdateProduct, UpdateReturn, UpdateShipment,
};
use std::str::FromStr;
use uuid::Uuid;

fn parse_decimal_cstr(raw: *const c_char, label: &str) -> Result<rust_decimal::Decimal, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    parse_decimal_str(&text, label)
}

fn parse_non_negative_u32(val: c_int, label: &str) -> Result<u32, String> {
    u32::try_from(val).map_err(|_| format!("{label} must be non-negative"))
}

fn parse_required_string(raw: *const c_char, label: &str) -> Result<String, String> {
    cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))
}

fn parse_optional_nonempty(raw: *const c_char) -> Option<String> {
    cstr_to_string(raw).filter(|s| !s.is_empty())
}

fn parse_datetime_or_now(raw: *const c_char) -> Result<DateTime<Utc>, String> {
    match parse_optional_nonempty(raw) {
        Some(text) => DateTime::parse_from_rfc3339(&text)
            .map(|dt| dt.with_timezone(&Utc))
            .map_err(|e| format!("Invalid RFC3339 timestamp '{text}': {e}")),
        None => Ok(Utc::now()),
    }
}

fn parse_address_type(raw: *const c_char) -> Result<AddressType, String> {
    let text = parse_required_string(raw, "address type")?;
    AddressType::from_str(&text).map_err(|e| format!("Invalid address type '{text}': {e}"))
}

#[derive(Serialize)]
struct SelectedProcessorResponse {
    account: String,
    provider: String,
    reference: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UpdateShipmentDto {
    expected_version: Option<i32>,
    status: Option<ShipmentStatus>,
    carrier: Option<ShippingCarrier>,
    tracking_number: Option<String>,
    recipient_name: Option<String>,
    recipient_email: Option<String>,
    recipient_phone: Option<String>,
    shipping_address: Option<String>,
    weight_kg: Option<rust_decimal::Decimal>,
    dimensions: Option<String>,
    shipping_cost: Option<rust_decimal::Decimal>,
    estimated_delivery: Option<DateTime<Utc>>,
    notes: Option<String>,
}

impl From<UpdateShipmentDto> for UpdateShipment {
    fn from(dto: UpdateShipmentDto) -> Self {
        Self {
            expected_version: dto.expected_version,
            status: dto.status,
            carrier: dto.carrier,
            tracking_number: dto.tracking_number,
            recipient_name: dto.recipient_name,
            recipient_email: dto.recipient_email,
            recipient_phone: dto.recipient_phone,
            shipping_address: dto.shipping_address,
            weight_kg: dto.weight_kg,
            dimensions: dto.dimensions,
            shipping_cost: dto.shipping_cost,
            estimated_delivery: dto.estimated_delivery,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize)]
struct AddShipmentEventDto {
    event_type: String,
    location: Option<String>,
    description: Option<String>,
    event_time: Option<DateTime<Utc>>,
}

impl From<AddShipmentEventDto> for AddShipmentEvent {
    fn from(dto: AddShipmentEventDto) -> Self {
        Self {
            event_type: dto.event_type,
            location: dto.location,
            description: dto.description,
            event_time: dto.event_time,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ShipmentFilterDto {
    order_id: Option<OrderId>,
    status: Option<ShipmentStatus>,
    carrier: Option<ShippingCarrier>,
    tracking_number: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
}

impl From<ShipmentFilterDto> for ShipmentFilter {
    fn from(dto: ShipmentFilterDto) -> Self {
        Self {
            order_id: dto.order_id,
            status: dto.status,
            carrier: dto.carrier,
            tracking_number: dto.tracking_number,
            limit: dto.limit,
            offset: dto.offset,
        }
    }
}

// =============================================================================
// Orders v2 API (14 methods -> 19/19 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_create_from_cart(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let cart_id = CartId::from(parse_uuid(cart_id, "cart id")?);
        let input: CreateOrder = parse_json(input_json, "create order")?;
        use_handle(handle, |commerce| {
            commerce.orders().create_from_cart(cart_id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_create_from_cart_with_coupon(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
    input_json: *const c_char,
    coupon: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let cart_id = CartId::from(parse_uuid(cart_id, "cart id")?);
        let input: CreateOrder = parse_json(input_json, "create order")?;
        let coupon = parse_required_string(coupon, "coupon")?;
        use_handle(handle, |commerce| {
            commerce
                .orders()
                .create_from_cart_with_coupon(cart_id, input, &coupon)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_get_by_number(
    handle: *mut CommerceHandle,
    order_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_number = parse_required_string(order_number, "order number")?;
        use_handle(handle, |commerce| {
            commerce.orders().get_by_number(&order_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = OrderId::from(parse_uuid(id, "order id")?);
        let input: UpdateOrder = parse_json(input_json, "update order")?;
        use_handle(handle, |commerce| {
            commerce.orders().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_list_for_customer(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.orders().list_for_customer(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_delete(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = OrderId::from(parse_uuid(id, "order id")?);
        use_handle(handle, |commerce| commerce.orders().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_add_item(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
    item_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        let item: CreateOrderItem = parse_json(item_json, "create order item")?;
        use_handle(handle, |commerce| {
            commerce.orders().add_item(order_id, item).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_remove_item(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
    item_id: *const c_char,
) -> c_int {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        let item_id = OrderItemId::from(parse_uuid(item_id, "order item id")?);
        use_handle(handle, |commerce| {
            commerce.orders().remove_item(order_id, item_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_remove_item_with(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
    item_id: *const c_char,
    input_json: *const c_char,
) -> c_int {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        let item_id = OrderItemId::from(parse_uuid(item_id, "order item id")?);
        let input: RemoveOrderItem = parse_json_or_default(input_json, "remove order item")?;
        use_handle(handle, |commerce| {
            commerce.orders().remove_item_with(order_id, item_id, input).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: OrderFilter = parse_json_or_default(filter_json, "order filter")?;
        use_handle(handle, |commerce| commerce.orders().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_cancel_with(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = OrderId::from(parse_uuid(id, "order id")?);
        let input: CancelOrder = parse_json_or_default(input_json, "cancel order")?;
        use_handle(handle, |commerce| {
            commerce.orders().cancel_with(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_ship(
    handle: *mut CommerceHandle,
    id: *const c_char,
    tracking_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = OrderId::from(parse_uuid(id, "order id")?);
        let tracking = parse_optional_nonempty(tracking_number);
        use_handle(handle, |commerce| {
            commerce.orders().ship(id, tracking.as_deref()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_ship_lines(
    handle: *mut CommerceHandle,
    id: *const c_char,
    tracking_number: *const c_char,
    lines_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = OrderId::from(parse_uuid(id, "order id")?);
        let tracking = parse_optional_nonempty(tracking_number);
        let lines: Option<Vec<ShipmentLineInput>> = match parse_optional_nonempty(lines_json) {
            Some(raw) => Some(
                serde_json::from_str(&raw).map_err(|e| format!("Invalid shipment lines: {e}"))?,
            ),
            None => None,
        };
        use_handle(handle, |commerce| {
            commerce.orders().ship_lines(id, tracking.as_deref(), lines).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_orders_v2_deliver(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = OrderId::from(parse_uuid(id, "order id")?);
        use_handle(handle, |commerce| commerce.orders().deliver(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

// =============================================================================
// Payments v2 API (19 methods -> 25/33, 100% of all non-provider-trait methods)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_get_by_number(
    handle: *mut CommerceHandle,
    payment_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let payment_number = parse_required_string(payment_number, "payment number")?;
        use_handle(handle, |commerce| {
            commerce.payments().get_by_number(&payment_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_get_by_external_id(
    handle: *mut CommerceHandle,
    external_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let external_id = parse_required_string(external_id, "external id")?;
        use_handle(handle, |commerce| {
            commerce.payments().get_by_external_id(&external_id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = PaymentId::from(parse_uuid(id, "payment id")?);
        let input: UpdatePayment = parse_json(input_json, "update payment")?;
        use_handle(handle, |commerce| {
            commerce.payments().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        use_handle(handle, |commerce| {
            commerce.payments().for_order(order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_for_invoice(
    handle: *mut CommerceHandle,
    invoice_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let invoice_id = parse_uuid(invoice_id, "invoice id")?;
        use_handle(handle, |commerce| {
            commerce.payments().for_invoice(invoice_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_open_captures_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        use_handle(handle, |commerce| {
            commerce.payments().open_captures_for_order(order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_mark_processing(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = PaymentId::from(parse_uuid(id, "payment id")?);
        use_handle(handle, |commerce| {
            commerce.payments().mark_processing(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_cancel(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = PaymentId::from(parse_uuid(id, "payment id")?);
        use_handle(handle, |commerce| commerce.payments().cancel(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_get_refund(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "refund id")?;
        use_handle(handle, |commerce| commerce.payments().get_refund(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_get_refunds(
    handle: *mut CommerceHandle,
    payment_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let payment_id = PaymentId::from(parse_uuid(payment_id, "payment id")?);
        use_handle(handle, |commerce| {
            commerce.payments().get_refunds(payment_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_complete_refund(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "refund id")?;
        use_handle(handle, |commerce| {
            commerce.payments().complete_refund(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_fail_refund(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "refund id")?;
        let reason = parse_required_string(reason, "failure reason")?;
        use_handle(handle, |commerce| {
            commerce.payments().fail_refund(id, &reason).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_create_payment_method(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreatePaymentMethod = parse_json(input_json, "create payment method")?;
        use_handle(handle, |commerce| {
            commerce.payments().create_payment_method(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_get_payment_methods(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.payments().get_payment_methods(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_delete_payment_method(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "payment method id")?;
        use_handle(handle, |commerce| {
            commerce.payments().delete_payment_method(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_set_default_payment_method(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    method_id: *const c_char,
) -> c_int {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        let method_id = parse_uuid(method_id, "payment method id")?;
        use_handle(handle, |commerce| {
            commerce
                .payments()
                .set_default_payment_method(customer_id, method_id)
                .map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PaymentFilter = parse_json_or_default(filter_json, "payment filter")?;
        use_handle(handle, |commerce| commerce.payments().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_expire_unstarted_authorization(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = PaymentId::from(parse_uuid(id, "payment id")?);
        use_handle(handle, |commerce| {
            commerce.payments().expire_unstarted_authorization(id).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_payments_v2_selected_processor(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = PaymentId::from(parse_uuid(id, "payment id")?);
        use_handle(handle, |commerce| {
            commerce
                .payments()
                .selected_processor(id)
                .map(|opt| {
                    opt.map(|(account, provider, reference)| SelectedProcessorResponse {
                        account,
                        provider,
                        reference,
                    })
                })
                .map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

// =============================================================================
// Products v2 API (14 methods -> 17/17 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_get_by_slug(
    handle: *mut CommerceHandle,
    slug: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let slug = parse_required_string(slug, "slug")?;
        use_handle(handle, |commerce| {
            commerce.products().get_by_slug(&slug).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ProductId::from(parse_uuid(id, "product id")?);
        let input: UpdateProduct = parse_json(input_json, "update product")?;
        use_handle(handle, |commerce| {
            commerce.products().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_list_active(handle: *mut CommerceHandle) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.products().list_active().map_err(|e| e.to_string()));
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_delete(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = ProductId::from(parse_uuid(id, "product id")?);
        use_handle(handle, |commerce| commerce.products().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_add_variant(
    handle: *mut CommerceHandle,
    product_id: *const c_char,
    variant_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let product_id = ProductId::from(parse_uuid(product_id, "product id")?);
        let variant: CreateProductVariant = parse_json(variant_json, "create product variant")?;
        use_handle(handle, |commerce| {
            commerce.products().add_variant(product_id, variant).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_get_variant(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "variant id")?;
        use_handle(handle, |commerce| {
            commerce.products().get_variant(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_get_variant_by_sku(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "sku")?;
        use_handle(handle, |commerce| {
            commerce.products().get_variant_by_sku(&sku).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_update_variant(
    handle: *mut CommerceHandle,
    id: *const c_char,
    variant_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "variant id")?;
        let variant: CreateProductVariant = parse_json(variant_json, "update product variant")?;
        use_handle(handle, |commerce| {
            commerce.products().update_variant(id, variant).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_delete_variant(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "variant id")?;
        use_handle(handle, |commerce| {
            commerce.products().delete_variant(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_get_variants(
    handle: *mut CommerceHandle,
    product_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let product_id = ProductId::from(parse_uuid(product_id, "product id")?);
        use_handle(handle, |commerce| {
            commerce.products().get_variants(product_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ProductFilter = parse_json_or_default(filter_json, "product filter")?;
        use_handle(handle, |commerce| commerce.products().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_activate(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ProductId::from(parse_uuid(id, "product id")?);
        use_handle(handle, |commerce| commerce.products().activate(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_archive(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ProductId::from(parse_uuid(id, "product id")?);
        use_handle(handle, |commerce| commerce.products().archive(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_products_v2_search(
    handle: *mut CommerceHandle,
    query: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let query = parse_required_string(query, "search query")?;
        use_handle(handle, |commerce| commerce.products().search(&query).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

// =============================================================================
// Customers v2 API (10 methods -> 14/14 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_get_by_email(
    handle: *mut CommerceHandle,
    email: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let email = parse_required_string(email, "email")?;
        use_handle(handle, |commerce| {
            commerce.customers().get_by_email(&email).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CustomerId::from(parse_uuid(id, "customer id")?);
        let input: UpdateCustomer = parse_json(input_json, "update customer")?;
        use_handle(handle, |commerce| {
            commerce.customers().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_anonymize(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CustomerId::from(parse_uuid(id, "customer id")?);
        use_handle(handle, |commerce| commerce.customers().anonymize(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_add_address(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateCustomerAddress = parse_json(input_json, "create customer address")?;
        use_handle(handle, |commerce| {
            commerce.customers().add_address(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_get_addresses(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.customers().get_addresses(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_update_address(
    handle: *mut CommerceHandle,
    address_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let address_id = parse_uuid(address_id, "address id")?;
        let input: CreateCustomerAddress = parse_json(input_json, "update customer address")?;
        use_handle(handle, |commerce| {
            commerce.customers().update_address(address_id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_delete_address(
    handle: *mut CommerceHandle,
    address_id: *const c_char,
) -> c_int {
    let result = (|| {
        let address_id = parse_uuid(address_id, "address id")?;
        use_handle(handle, |commerce| {
            commerce.customers().delete_address(address_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_set_default_address(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    address_id: *const c_char,
    address_type: *const c_char,
) -> c_int {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        let address_id = parse_uuid(address_id, "address id")?;
        let address_type = parse_address_type(address_type)?;
        use_handle(handle, |commerce| {
            commerce
                .customers()
                .set_default_address(customer_id, address_id, address_type)
                .map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CustomerFilter = parse_json_or_default(filter_json, "customer filter")?;
        use_handle(handle, |commerce| commerce.customers().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_customers_v2_find_or_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateCustomer = parse_json(input_json, "find or create customer")?;
        use_handle(handle, |commerce| {
            commerce.customers().find_or_create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Inventory v2 API (14 methods -> 17/17 = 100%, exact-decimal)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_get_item(
    handle: *mut CommerceHandle,
    id: i64,
) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.inventory().get_item(id).map_err(|e| e.to_string()));
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_get_item_by_sku(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "sku")?;
        use_handle(handle, |commerce| {
            commerce.inventory().get_item_by_sku(&sku).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_adjust_at_location(
    handle: *mut CommerceHandle,
    sku: *const c_char,
    location_id: c_int,
    quantity: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "sku")?;
        let qty = parse_decimal_cstr(quantity, "quantity")?;
        let reason = parse_required_string(reason, "reason")?;
        use_handle(handle, |commerce| {
            commerce
                .inventory()
                .adjust_at_location(&sku, location_id, qty, &reason)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_reserve(
    handle: *mut CommerceHandle,
    sku: *const c_char,
    quantity: *const c_char,
    reference_type: *const c_char,
    reference_id: *const c_char,
    expires_in_seconds: i64,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "sku")?;
        let qty = parse_decimal_cstr(quantity, "quantity")?;
        let ref_type = parse_required_string(reference_type, "reference type")?;
        let ref_id = parse_required_string(reference_id, "reference id")?;
        let expires = if expires_in_seconds > 0 { Some(expires_in_seconds) } else { None };
        use_handle(handle, |commerce| {
            commerce
                .inventory()
                .reserve(&sku, qty, &ref_type, &ref_id, expires)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_release_reservation(
    handle: *mut CommerceHandle,
    reservation_id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(reservation_id, "reservation id")?;
        use_handle(handle, |commerce| {
            commerce.inventory().release_reservation(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_confirm_reservation(
    handle: *mut CommerceHandle,
    reservation_id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(reservation_id, "reservation id")?;
        use_handle(handle, |commerce| {
            commerce.inventory().confirm_reservation(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_fulfill_order_stock(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(order_id, "order id")?;
        use_handle(handle, |commerce| {
            commerce.inventory().fulfill_order_stock(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_get_reservation(
    handle: *mut CommerceHandle,
    reservation_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(reservation_id, "reservation id")?;
        use_handle(handle, |commerce| {
            commerce.inventory().get_reservation(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_list_reservations_by_reference(
    handle: *mut CommerceHandle,
    reference_type: *const c_char,
    reference_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let ref_type = parse_required_string(reference_type, "reference type")?;
        let ref_id = parse_required_string(reference_id, "reference id")?;
        use_handle(handle, |commerce| {
            commerce
                .inventory()
                .list_reservations_by_reference(&ref_type, &ref_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_expire_reservations(
    handle: *mut CommerceHandle,
    now_rfc3339: *const c_char,
    limit: c_int,
) -> *mut c_char {
    let result = (|| {
        let now = parse_datetime_or_now(now_rfc3339)?;
        let limit = parse_non_negative_u32(limit, "limit")?;
        use_handle(handle, |commerce| {
            commerce.inventory().expire_reservations(now, limit).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: InventoryFilter = parse_json_or_default(filter_json, "inventory filter")?;
        use_handle(handle, |commerce| commerce.inventory().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_get_reorder_needed(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.inventory().get_reorder_needed().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_get_transactions(
    handle: *mut CommerceHandle,
    item_id: i64,
    limit: c_int,
) -> *mut c_char {
    let result = (|| {
        let limit = parse_non_negative_u32(limit, "limit")?;
        use_handle(handle, |commerce| {
            commerce.inventory().get_transactions(item_id, limit).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inventory_v2_has_stock(
    handle: *mut CommerceHandle,
    sku: *const c_char,
    quantity: *const c_char,
) -> c_int {
    let result = (|| {
        let sku = parse_required_string(sku, "sku")?;
        let qty = parse_decimal_cstr(quantity, "quantity")?;
        use_handle(handle, |commerce| {
            commerce.inventory().has_stock(&sku, qty).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

// =============================================================================
// Carts v2 API (14 methods -> 33/33 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_get_by_number(
    handle: *mut CommerceHandle,
    cart_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let cart_number = parse_required_string(cart_number, "cart number")?;
        use_handle(handle, |commerce| {
            commerce.carts().get_by_number(&cart_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CartId::from(parse_uuid(id, "cart id")?);
        let input: UpdateCart = parse_json(input_json, "update cart")?;
        use_handle(handle, |commerce| commerce.carts().update(id, input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_for_customer(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.carts().for_customer(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_delete(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = CartId::from(parse_uuid(id, "cart id")?);
        use_handle(handle, |commerce| commerce.carts().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_update_item(
    handle: *mut CommerceHandle,
    item_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let item_id = parse_uuid(item_id, "cart item id")?;
        let input: UpdateCartItem = parse_json(input_json, "update cart item")?;
        use_handle(handle, |commerce| {
            commerce.carts().update_item(item_id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_remove_item(
    handle: *mut CommerceHandle,
    item_id: *const c_char,
) -> c_int {
    let result = (|| {
        let item_id = parse_uuid(item_id, "cart item id")?;
        use_handle(handle, |commerce| {
            commerce.carts().remove_item(item_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_set_billing_address(
    handle: *mut CommerceHandle,
    id: *const c_char,
    address_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CartId::from(parse_uuid(id, "cart id")?);
        let address: CartAddress = parse_json(address_json, "billing address")?;
        use_handle(handle, |commerce| {
            commerce.carts().set_billing_address(id, address).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_set_shipping(
    handle: *mut CommerceHandle,
    id: *const c_char,
    shipping_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CartId::from(parse_uuid(id, "cart id")?);
        let shipping: SetCartShipping = parse_json(shipping_json, "set cart shipping")?;
        use_handle(handle, |commerce| {
            commerce.carts().set_shipping(id, shipping).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_get_shipping_rates(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CartId::from(parse_uuid(id, "cart id")?);
        use_handle(handle, |commerce| {
            commerce.carts().get_shipping_rates(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_set_payment(
    handle: *mut CommerceHandle,
    id: *const c_char,
    payment_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CartId::from(parse_uuid(id, "cart id")?);
        let payment: SetCartPayment = parse_json(payment_json, "set cart payment")?;
        use_handle(handle, |commerce| {
            commerce.carts().set_payment(id, payment).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_complete_settled_externally(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CartId::from(parse_uuid(id, "cart id")?);
        use_handle(handle, |commerce| {
            commerce.carts().complete_settled_externally(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_get_abandoned(handle: *mut CommerceHandle) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.carts().get_abandoned().map_err(|e| e.to_string()));
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_get_expired(handle: *mut CommerceHandle) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.carts().get_expired().map_err(|e| e.to_string()));
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_carts_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CartFilter = parse_json_or_default(filter_json, "cart filter")?;
        use_handle(handle, |commerce| commerce.carts().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

// =============================================================================
// Shipments v2 API (18 methods -> 24/25, 100% of non-provider methods)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_get_by_number(
    handle: *mut CommerceHandle,
    shipment_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let shipment_number = parse_required_string(shipment_number, "shipment number")?;
        use_handle(handle, |commerce| {
            commerce.shipments().get_by_number(&shipment_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_get_by_tracking(
    handle: *mut CommerceHandle,
    tracking_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let tracking_number = parse_required_string(tracking_number, "tracking number")?;
        use_handle(handle, |commerce| {
            commerce.shipments().get_by_tracking(&tracking_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShipmentId::from(parse_uuid(id, "shipment id")?);
        let dto: UpdateShipmentDto = parse_json(input_json, "update shipment")?;
        use_handle(handle, |commerce| {
            commerce.shipments().update(id, dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        use_handle(handle, |commerce| {
            commerce.shipments().for_order(order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_mark_processing(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShipmentId::from(parse_uuid(id, "shipment id")?);
        use_handle(handle, |commerce| {
            commerce.shipments().mark_processing(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_mark_ready(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShipmentId::from(parse_uuid(id, "shipment id")?);
        use_handle(handle, |commerce| {
            commerce.shipments().mark_ready(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_mark_in_transit(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShipmentId::from(parse_uuid(id, "shipment id")?);
        use_handle(handle, |commerce| {
            commerce.shipments().mark_in_transit(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_mark_out_for_delivery(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShipmentId::from(parse_uuid(id, "shipment id")?);
        use_handle(handle, |commerce| {
            commerce.shipments().mark_out_for_delivery(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_mark_failed(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShipmentId::from(parse_uuid(id, "shipment id")?);
        use_handle(handle, |commerce| {
            commerce.shipments().mark_failed(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_hold(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShipmentId::from(parse_uuid(id, "shipment id")?);
        use_handle(handle, |commerce| commerce.shipments().hold(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_add_item(
    handle: *mut CommerceHandle,
    shipment_id: *const c_char,
    item_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let shipment_id = ShipmentId::from(parse_uuid(shipment_id, "shipment id")?);
        let item: CreateShipmentItem = parse_json(item_json, "create shipment item")?;
        use_handle(handle, |commerce| {
            commerce.shipments().add_item(shipment_id, item).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_remove_item(
    handle: *mut CommerceHandle,
    item_id: *const c_char,
) -> c_int {
    let result = (|| {
        let item_id = parse_uuid(item_id, "shipment item id")?;
        use_handle(handle, |commerce| {
            commerce.shipments().remove_item(item_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_add_item_with_version(
    handle: *mut CommerceHandle,
    shipment_id: *const c_char,
    item_json: *const c_char,
    expected_version: c_int,
    has_expected_version: c_int,
) -> *mut c_char {
    let result = (|| {
        let shipment_id = ShipmentId::from(parse_uuid(shipment_id, "shipment id")?);
        let item: CreateShipmentItem = parse_json(item_json, "create shipment item")?;
        let version = if has_expected_version != 0 { Some(expected_version) } else { None };
        use_handle(handle, |commerce| {
            commerce
                .shipments()
                .add_item_with_version(shipment_id, item, version)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_remove_item_with_version(
    handle: *mut CommerceHandle,
    item_id: *const c_char,
    expected_version: c_int,
    has_expected_version: c_int,
) -> c_int {
    let result = (|| {
        let item_id = parse_uuid(item_id, "shipment item id")?;
        let version = if has_expected_version != 0 { Some(expected_version) } else { None };
        use_handle(handle, |commerce| {
            commerce
                .shipments()
                .remove_item_with_version(item_id, version)
                .map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_get_items(
    handle: *mut CommerceHandle,
    shipment_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let shipment_id = ShipmentId::from(parse_uuid(shipment_id, "shipment id")?);
        use_handle(handle, |commerce| {
            commerce.shipments().get_items(shipment_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_add_event(
    handle: *mut CommerceHandle,
    shipment_id: *const c_char,
    event_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let shipment_id = ShipmentId::from(parse_uuid(shipment_id, "shipment id")?);
        let dto: AddShipmentEventDto = parse_json(event_json, "add shipment event")?;
        use_handle(handle, |commerce| {
            commerce.shipments().add_event(shipment_id, dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_get_events(
    handle: *mut CommerceHandle,
    shipment_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let shipment_id = ShipmentId::from(parse_uuid(shipment_id, "shipment id")?);
        use_handle(handle, |commerce| {
            commerce.shipments().get_events(shipment_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipments_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: ShipmentFilterDto = parse_json_or_default(filter_json, "shipment filter")?;
        use_handle(handle, |commerce| {
            commerce.shipments().count(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Returns v2 API (9 methods -> 15/15 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_returns_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ReturnId::from(parse_uuid(id, "return id")?);
        let input: UpdateReturn = parse_json(input_json, "update return")?;
        use_handle(handle, |commerce| {
            commerce.returns().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_returns_v2_list_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        use_handle(handle, |commerce| {
            commerce.returns().list_for_order(order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_returns_v2_list_for_customer(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.returns().list_for_customer(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_returns_v2_mark_received(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ReturnId::from(parse_uuid(id, "return id")?);
        use_handle(handle, |commerce| {
            commerce.returns().mark_received(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_returns_v2_cancel(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ReturnId::from(parse_uuid(id, "return id")?);
        use_handle(handle, |commerce| commerce.returns().cancel(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_returns_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ReturnFilter = parse_json_or_default(filter_json, "return filter")?;
        use_handle(handle, |commerce| commerce.returns().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_returns_v2_add_tracking(
    handle: *mut CommerceHandle,
    id: *const c_char,
    tracking_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ReturnId::from(parse_uuid(id, "return id")?);
        let tracking = parse_required_string(tracking_number, "tracking number")?;
        use_handle(handle, |commerce| {
            commerce.returns().add_tracking(id, &tracking).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_returns_v2_list_pending(handle: *mut CommerceHandle) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.returns().list_pending().map_err(|e| e.to_string()));
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_returns_v2_set_item_disposition(
    handle: *mut CommerceHandle,
    return_id: *const c_char,
    item_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let return_id = ReturnId::from(parse_uuid(return_id, "return id")?);
        let item_id: Uuid = parse_uuid(item_id, "return item id")?;
        let input: SetReturnDisposition = parse_json(input_json, "set return disposition")?;
        use_handle(handle, |commerce| {
            commerce
                .returns()
                .set_item_disposition(return_id, item_id, input)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Invoices v2 API (14 methods -> 21/21 = 100%, exact-decimal)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_get_by_number(
    handle: *mut CommerceHandle,
    invoice_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let invoice_number = parse_required_string(invoice_number, "invoice number")?;
        use_handle(handle, |commerce| {
            commerce.invoices().get_by_number(&invoice_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "invoice id")?;
        let input: UpdateInvoice = parse_json(input_json, "update invoice")?;
        use_handle(handle, |commerce| {
            commerce.invoices().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_for_customer(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = parse_uuid(customer_id, "customer id")?;
        use_handle(handle, |commerce| {
            commerce.invoices().for_customer(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = parse_uuid(order_id, "order id")?;
        use_handle(handle, |commerce| {
            commerce.invoices().for_order(order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_mark_viewed(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "invoice id")?;
        use_handle(handle, |commerce| {
            commerce.invoices().mark_viewed(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_write_off(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "invoice id")?;
        use_handle(handle, |commerce| commerce.invoices().write_off(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_dispute(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "invoice id")?;
        use_handle(handle, |commerce| commerce.invoices().dispute(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_add_item(
    handle: *mut CommerceHandle,
    invoice_id: *const c_char,
    item_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let invoice_id = parse_uuid(invoice_id, "invoice id")?;
        let item: CreateInvoiceItem = parse_json(item_json, "create invoice item")?;
        use_handle(handle, |commerce| {
            commerce.invoices().add_item(invoice_id, item).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_update_item(
    handle: *mut CommerceHandle,
    item_id: *const c_char,
    item_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let item_id = parse_uuid(item_id, "invoice item id")?;
        let item: CreateInvoiceItem = parse_json(item_json, "update invoice item")?;
        use_handle(handle, |commerce| {
            commerce.invoices().update_item(item_id, item).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_remove_item(
    handle: *mut CommerceHandle,
    item_id: *const c_char,
) -> c_int {
    let result = (|| {
        let item_id = parse_uuid(item_id, "invoice item id")?;
        use_handle(handle, |commerce| {
            commerce.invoices().remove_item(item_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_get_items(
    handle: *mut CommerceHandle,
    invoice_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let invoice_id = parse_uuid(invoice_id, "invoice id")?;
        use_handle(handle, |commerce| {
            commerce.invoices().get_items(invoice_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_recalculate(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "invoice id")?;
        use_handle(handle, |commerce| {
            commerce.invoices().recalculate(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: InvoiceFilter = parse_json_or_default(filter_json, "invoice filter")?;
        use_handle(handle, |commerce| commerce.invoices().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_invoices_v2_customer_balance(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = parse_uuid(customer_id, "customer id")?;
        use_handle(handle, |commerce| {
            commerce
                .invoices()
                .customer_balance(customer_id)
                .map(|d| d.to_string())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}
