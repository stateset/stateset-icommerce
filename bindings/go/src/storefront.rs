//! Storefront commerce C FFI bindings for Go:
//! - Full Cart checkout lifecycle (shipping address, coupons, exact tax, checkout, cancel, lifecycle)
//! - Gift Cards (issue, lookup, charge, refund, disable, transactions)
//! - Store Credits (issue, lookup, adjust, apply, transactions)
//! - Promotions & Coupons (create, activate, deactivate, coupons)
//! - Subscriptions & Plans (plans, subscribe, pause, resume, cancel, skip)
//!
//! All monetary amounts cross the FFI boundary as exact base-10 decimal strings
//! (never floating-point).

use super::*;
use crate::kernel::{clear_last_error, json_result, set_last_error};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use stateset_core::{
    AdjustStoreCredit, BillingInterval, CancelSubscription, CartAddress, CartFilter, CouponFilter,
    CreateCouponCode, CreateGiftCard, CreatePromotion, CreateStoreCredit, CreateSubscription,
    CreateSubscriptionPlan, CurrencyCode, GiftCardFilter, PauseSubscription, PromotionFilter,
    PromotionTarget, PromotionTrigger, PromotionType, SkipBillingCycle, StackingBehavior,
    StoreCreditFilter, StoreCreditReason, SubscriptionFilter, SubscriptionPlanFilter,
};
use std::str::FromStr;

fn parse_uuid(raw: *const c_char, label: &str) -> Result<uuid::Uuid, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    uuid::Uuid::parse_str(&text).map_err(|e| format!("Invalid {label} UUID '{text}': {e}"))
}

fn parse_decimal(raw: *const c_char, label: &str) -> Result<Decimal, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    Decimal::from_str(text.trim())
        .map_err(|e| format!("Invalid exact decimal {label} '{text}': {e}"))
}

fn parse_json<T: DeserializeOwned>(raw: *const c_char, label: &str) -> Result<T, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label} JSON"))?;
    serde_json::from_str(&text).map_err(|e| format!("Invalid {label} JSON: {e}"))
}

fn parse_json_or_default<T: DeserializeOwned + Default>(
    raw: *const c_char,
    label: &str,
) -> Result<T, String> {
    match cstr_to_opt_string(raw) {
        None => Ok(T::default()),
        Some(text) if text.trim().is_empty() || text.trim() == "{}" => Ok(T::default()),
        Some(text) => serde_json::from_str(&text).map_err(|e| format!("Invalid {label} JSON: {e}")),
    }
}

fn optional_json_result<T: Serialize>(result: Result<Option<T>, String>) -> *mut c_char {
    match result {
        Ok(Some(value)) => json_result(Ok(value)),
        Ok(None) => {
            clear_last_error();
            ptr::null_mut()
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

fn unit_result(result: Result<(), String>) -> c_int {
    match result {
        Ok(()) => {
            clear_last_error();
            0
        }
        Err(error) => {
            set_last_error(error);
            -1
        }
    }
}

// =============================================================================
// Carts Lifecycle API (exact-decimal, full checkout)
// =============================================================================

/// List carts matching an optional `CartFilter` JSON (pass null or "" for all).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CartFilter = parse_json_or_default(filter_json, "cart filter")?;
        use_handle(handle, |commerce| commerce.carts().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

/// Get all line items in a cart.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_get_items(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().get_items(id.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Clear all line items from a cart. Returns 0 on success, -1 on error.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_clear_items(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().clear_items(id.into()).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[derive(Deserialize)]
struct AddCartItemFfiInput {
    product_id: Option<String>,
    variant_id: Option<String>,
    sku: String,
    name: String,
    quantity: i32,
    unit_price: String,
}

/// Add a catalog line item to a cart with an exact decimal `unit_price` string.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_add_line_item(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
    item_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        let raw: AddCartItemFfiInput = parse_json(item_json, "cart line item")?;
        let unit_price = Decimal::from_str(raw.unit_price.trim())
            .map_err(|e| format!("Invalid unit_price '{}': {e}", raw.unit_price))?;
        let product_id = match raw.product_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => Some(
                uuid::Uuid::parse_str(s)
                    .map_err(|e| format!("Invalid product_id '{s}': {e}"))?
                    .into(),
            ),
            None => None,
        };
        let variant_id = match raw.variant_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => Some(
                uuid::Uuid::parse_str(s).map_err(|e| format!("Invalid variant_id '{s}': {e}"))?,
            ),
            None => None,
        };
        let item = AddCartItem {
            product_id,
            variant_id,
            sku: raw.sku,
            name: raw.name,
            quantity: raw.quantity,
            unit_price,
            ..Default::default()
        };
        use_handle(handle, |commerce| {
            commerce.carts().add_item(id.into(), item).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Set shipping address on a cart from `CartAddress` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_set_shipping_address(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
    address_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        let address: CartAddress = parse_json(address_json, "shipping address")?;
        use_handle(handle, |commerce| {
            commerce.carts().set_shipping_address(id.into(), address).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Apply a coupon/discount code to a cart.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_apply_discount(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
    coupon_code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        let code = cstr_to_opt_string(coupon_code).ok_or("Missing coupon_code")?;
        use_handle(handle, |commerce| {
            commerce.carts().apply_discount(id.into(), &code).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Remove the discount/coupon from a cart.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_remove_discount(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().remove_discount(id.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Set exact decimal tax amount on a cart.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_set_tax(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
    tax_amount: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        let tax = parse_decimal(tax_amount, "tax_amount")?;
        use_handle(handle, |commerce| {
            commerce.carts().set_tax(id.into(), tax).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Recalculate cart totals.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_recalculate(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().recalculate(id.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Mark a cart as ready for payment.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_mark_ready_for_payment(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().mark_ready_for_payment(id.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Begin checkout on a cart.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_begin_checkout(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().begin_checkout(id.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Reserve inventory for all items in a cart.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_reserve_inventory(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().reserve_inventory(id.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Release inventory reservations for a cart.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_release_inventory(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().release_inventory(id.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Complete cart checkout and mint an order, returning `CheckoutResult` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_complete(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().complete(id.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Cancel a cart.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_cancel(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| commerce.carts().cancel(id.into()).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

/// Mark a cart as abandoned.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_abandon(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| {
            commerce.carts().abandon(id.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Expire a cart.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_cart_expire(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(cart_id, "cart_id")?;
        use_handle(handle, |commerce| commerce.carts().expire(id.into()).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

// =============================================================================
// Gift Cards API (exact-decimal)
// =============================================================================

#[derive(Deserialize)]
struct CreateGiftCardFfiInput {
    code: Option<String>,
    initial_balance: String,
    currency: Option<String>,
    recipient_email: Option<String>,
    sender_name: Option<String>,
    message: Option<String>,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Issue a new gift card from JSON input.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateGiftCardFfiInput = parse_json(input_json, "gift card input")?;
        let initial_balance = Decimal::from_str(raw.initial_balance.trim())
            .map_err(|e| format!("Invalid initial_balance '{}': {e}", raw.initial_balance))?;
        let currency = match raw.currency.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => {
                CurrencyCode::from_str(c).map_err(|e| format!("Invalid currency '{c}': {e}"))?
            }
            None => CurrencyCode::USD,
        };
        let input = CreateGiftCard {
            code: raw.code.filter(|s| !s.is_empty()),
            initial_balance,
            currency,
            recipient_email: raw.recipient_email.filter(|s| !s.is_empty()),
            sender_name: raw.sender_name.filter(|s| !s.is_empty()),
            message: raw.message.filter(|s| !s.is_empty()),
            expires_at: raw.expires_at,
        };
        use_handle(handle, |commerce| {
            commerce.gift_cards().create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Retrieve a gift card by ID (returns null with cleared error when not found).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "gift_card_id")?;
        use_handle(handle, |commerce| {
            commerce.gift_cards().get(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Retrieve a gift card by redemption code.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_get_by_code(
    handle: *mut CommerceHandle,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code_str = cstr_to_opt_string(code).ok_or("Missing gift card code")?;
        use_handle(handle, |commerce| {
            commerce.gift_cards().get_by_code(&code_str).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List gift cards matching an optional `GiftCardFilter` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: GiftCardFilter = parse_json_or_default(filter_json, "gift card filter")?;
        use_handle(handle, |commerce| commerce.gift_cards().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

/// Charge (debit) an exact decimal amount from a gift card.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_charge(
    handle: *mut CommerceHandle,
    id: *const c_char,
    amount: *const c_char,
    reference_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "gift_card_id")?;
        let dec = parse_decimal(amount, "amount")?;
        let ref_id = cstr_to_opt_string(reference_id);
        use_handle(handle, |commerce| {
            commerce.gift_cards().charge(uuid.into(), dec, ref_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Refund (credit) an exact decimal amount back onto a gift card.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_refund(
    handle: *mut CommerceHandle,
    id: *const c_char,
    amount: *const c_char,
    reference_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "gift_card_id")?;
        let dec = parse_decimal(amount, "amount")?;
        let ref_id = cstr_to_opt_string(reference_id);
        use_handle(handle, |commerce| {
            commerce.gift_cards().refund(uuid.into(), dec, ref_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Administratively disable a gift card.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_disable(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "gift_card_id")?;
        use_handle(handle, |commerce| {
            commerce.gift_cards().disable(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// List transaction history for a gift card.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_get_transactions(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "gift_card_id")?;
        use_handle(handle, |commerce| {
            commerce.gift_cards().get_transactions(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Store Credits API (exact-decimal)
// =============================================================================

#[derive(Deserialize)]
struct CreateStoreCreditFfiInput {
    customer_id: String,
    amount: String,
    currency: Option<String>,
    reason: Option<String>,
    reference_id: Option<String>,
    note: Option<String>,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Issue a new store credit from JSON input.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_store_credit_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateStoreCreditFfiInput = parse_json(input_json, "store credit input")?;
        let customer_id = uuid::Uuid::parse_str(&raw.customer_id)
            .map_err(|e| format!("Invalid customer_id '{}': {e}", raw.customer_id))?;
        let amount = Decimal::from_str(raw.amount.trim())
            .map_err(|e| format!("Invalid amount '{}': {e}", raw.amount))?;
        let currency = match raw.currency.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => {
                CurrencyCode::from_str(c).map_err(|e| format!("Invalid currency '{c}': {e}"))?
            }
            None => CurrencyCode::USD,
        };
        let reason = match raw.reason.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(r) => StoreCreditReason::from_str(r)
                .map_err(|e| format!("Invalid store credit reason '{r}': {e}"))?,
            None => StoreCreditReason::Manual,
        };
        let input = CreateStoreCredit {
            customer_id: customer_id.into(),
            amount,
            currency,
            reason,
            reference_id: raw.reference_id.filter(|s| !s.is_empty()),
            note: raw.note.filter(|s| !s.is_empty()),
            expires_at: raw.expires_at,
        };
        use_handle(handle, |commerce| {
            commerce.store_credits().create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a store credit by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_store_credit_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "store_credit_id")?;
        use_handle(handle, |commerce| {
            commerce.store_credits().get(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List store credits matching an optional `StoreCreditFilter` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_store_credit_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: StoreCreditFilter = parse_json_or_default(filter_json, "store credit filter")?;
        use_handle(handle, |commerce| {
            commerce.store_credits().list(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Adjust a store credit balance by a signed exact decimal delta.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_store_credit_adjust(
    handle: *mut CommerceHandle,
    id: *const c_char,
    amount: *const c_char,
    note: *const c_char,
    reference_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "store_credit_id")?;
        let dec = parse_decimal(amount, "amount")?;
        let input = AdjustStoreCredit {
            amount: dec,
            note: cstr_to_opt_string(note),
            reference_id: cstr_to_opt_string(reference_id),
        };
        use_handle(handle, |commerce| {
            commerce.store_credits().adjust(uuid.into(), input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Apply (debit) an exact decimal amount from a store credit.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_store_credit_apply(
    handle: *mut CommerceHandle,
    id: *const c_char,
    amount: *const c_char,
    reference_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "store_credit_id")?;
        let dec = parse_decimal(amount, "amount")?;
        let ref_id = cstr_to_opt_string(reference_id);
        use_handle(handle, |commerce| {
            commerce.store_credits().apply(uuid.into(), dec, ref_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get transaction history for a store credit.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_store_credit_get_transactions(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "store_credit_id")?;
        use_handle(handle, |commerce| {
            commerce.store_credits().get_transactions(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Promotions & Coupons API (exact-decimal)
// =============================================================================

#[derive(Deserialize)]
struct CreatePromotionFfiInput {
    code: Option<String>,
    name: String,
    description: Option<String>,
    promotion_type: Option<String>,
    trigger: Option<String>,
    target: Option<String>,
    stacking: Option<String>,
    percentage_off: Option<String>,
    fixed_amount_off: Option<String>,
    max_discount_amount: Option<String>,
    currency: Option<String>,
    total_usage_limit: Option<i32>,
    per_customer_limit: Option<i32>,
    starts_at: Option<chrono::DateTime<chrono::Utc>>,
    ends_at: Option<chrono::DateTime<chrono::Utc>>,
    priority: Option<i32>,
}

fn parse_opt_decimal(raw: Option<String>, label: &str) -> Result<Option<Decimal>, String> {
    match raw.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => {
            Decimal::from_str(s).map(Some).map_err(|e| format!("Invalid {label} '{s}': {e}"))
        }
        None => Ok(None),
    }
}

/// Create a promotion from JSON input.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreatePromotionFfiInput = parse_json(input_json, "promotion input")?;
        let promotion_type =
            match raw.promotion_type.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(v) => PromotionType::from_str(v)
                    .map_err(|e| format!("Invalid promotion_type '{v}': {e}"))?,
                None => PromotionType::PercentageOff,
            };
        let trigger = match raw.trigger.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => {
                PromotionTrigger::from_str(v).map_err(|e| format!("Invalid trigger '{v}': {e}"))?
            }
            None => PromotionTrigger::Automatic,
        };
        let target = match raw.target.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => {
                PromotionTarget::from_str(v).map_err(|e| format!("Invalid target '{v}': {e}"))?
            }
            None => PromotionTarget::Order,
        };
        let stacking = match raw.stacking.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => {
                StackingBehavior::from_str(v).map_err(|e| format!("Invalid stacking '{v}': {e}"))?
            }
            None => StackingBehavior::Stackable,
        };
        let currency = match raw.currency.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => Some(
                CurrencyCode::from_str(c).map_err(|e| format!("Invalid currency '{c}': {e}"))?,
            ),
            None => None,
        };
        let input = CreatePromotion {
            code: raw.code.filter(|s| !s.is_empty()),
            name: raw.name,
            description: raw.description.filter(|s| !s.is_empty()),
            promotion_type,
            trigger,
            target,
            stacking,
            percentage_off: parse_opt_decimal(raw.percentage_off, "percentage_off")?,
            fixed_amount_off: parse_opt_decimal(raw.fixed_amount_off, "fixed_amount_off")?,
            max_discount_amount: parse_opt_decimal(raw.max_discount_amount, "max_discount_amount")?,
            currency,
            total_usage_limit: raw.total_usage_limit,
            per_customer_limit: raw.per_customer_limit,
            starts_at: raw.starts_at,
            ends_at: raw.ends_at,
            priority: raw.priority,
            ..Default::default()
        };
        use_handle(handle, |commerce| {
            commerce.promotions().create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a promotion by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "promotion_id")?;
        use_handle(handle, |commerce| {
            commerce.promotions().get(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Get a promotion by internal code.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_get_by_code(
    handle: *mut CommerceHandle,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code_str = cstr_to_opt_string(code).ok_or("Missing promotion code")?;
        use_handle(handle, |commerce| {
            commerce.promotions().get_by_code(&code_str).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List promotions matching an optional `PromotionFilter` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PromotionFilter = parse_json_or_default(filter_json, "promotion filter")?;
        use_handle(handle, |commerce| commerce.promotions().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

/// Activate a promotion.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_activate(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "promotion_id")?;
        use_handle(handle, |commerce| {
            commerce.promotions().activate(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Deactivate (pause) a promotion.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_deactivate(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "promotion_id")?;
        use_handle(handle, |commerce| {
            commerce.promotions().deactivate(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Delete a promotion. Returns 0 on success, -1 on error.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_delete(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let uuid = parse_uuid(id, "promotion_id")?;
        use_handle(handle, |commerce| {
            commerce.promotions().delete(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[derive(Deserialize)]
struct CreateCouponCodeFfiInput {
    promotion_id: String,
    code: String,
    usage_limit: Option<i32>,
    per_customer_limit: Option<i32>,
    starts_at: Option<chrono::DateTime<chrono::Utc>>,
    ends_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Create a coupon code for an existing promotion.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_create_coupon(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateCouponCodeFfiInput = parse_json(input_json, "coupon input")?;
        let promotion_id = uuid::Uuid::parse_str(&raw.promotion_id)
            .map_err(|e| format!("Invalid promotion_id '{}': {e}", raw.promotion_id))?;
        let input = CreateCouponCode {
            promotion_id: promotion_id.into(),
            code: raw.code,
            usage_limit: raw.usage_limit,
            per_customer_limit: raw.per_customer_limit,
            starts_at: raw.starts_at,
            ends_at: raw.ends_at,
            metadata: None,
        };
        use_handle(handle, |commerce| {
            commerce.promotions().create_coupon(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a coupon by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_get_coupon(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "coupon_id")?;
        use_handle(handle, |commerce| {
            commerce.promotions().get_coupon(uuid).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Get a coupon by customer-facing code.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_get_coupon_by_code(
    handle: *mut CommerceHandle,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code_str = cstr_to_opt_string(code).ok_or("Missing coupon code")?;
        use_handle(handle, |commerce| {
            commerce.promotions().get_coupon_by_code(&code_str).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List coupon codes matching an optional `CouponFilter` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_list_coupons(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CouponFilter = parse_json_or_default(filter_json, "coupon filter")?;
        use_handle(handle, |commerce| {
            commerce.promotions().list_coupons(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Subscriptions & Plans API (exact-decimal)
// =============================================================================

#[derive(Deserialize)]
struct CreateSubscriptionPlanFfiInput {
    code: Option<String>,
    name: String,
    description: Option<String>,
    billing_interval: Option<String>,
    custom_interval_days: Option<i32>,
    price: String,
    setup_fee: Option<String>,
    currency: Option<String>,
    trial_days: Option<i32>,
    min_cycles: Option<i32>,
    max_cycles: Option<i32>,
}

/// Create a subscription plan from JSON input.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_create_plan(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateSubscriptionPlanFfiInput =
            parse_json(input_json, "subscription plan input")?;
        let price = Decimal::from_str(raw.price.trim())
            .map_err(|e| format!("Invalid plan price '{}': {e}", raw.price))?;
        let billing_interval =
            match raw.billing_interval.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(v) => BillingInterval::from_str(v)
                    .map_err(|e| format!("Invalid billing_interval '{v}': {e}"))?,
                None => BillingInterval::Monthly,
            };
        let currency = match raw.currency.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(c) => Some(
                CurrencyCode::from_str(c).map_err(|e| format!("Invalid currency '{c}': {e}"))?,
            ),
            None => None,
        };
        let input = CreateSubscriptionPlan {
            code: raw.code.filter(|s| !s.is_empty()),
            name: raw.name,
            description: raw.description.filter(|s| !s.is_empty()),
            billing_interval,
            custom_interval_days: raw.custom_interval_days,
            price,
            setup_fee: parse_opt_decimal(raw.setup_fee, "setup_fee")?,
            currency,
            trial_days: raw.trial_days,
            min_cycles: raw.min_cycles,
            max_cycles: raw.max_cycles,
            ..Default::default()
        };
        use_handle(handle, |commerce| {
            commerce.subscriptions().create_plan(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a subscription plan by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_get_plan(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "plan_id")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().get_plan(uuid).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Get a subscription plan by code.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_get_plan_by_code(
    handle: *mut CommerceHandle,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code_str = cstr_to_opt_string(code).ok_or("Missing plan code")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().get_plan_by_code(&code_str).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List subscription plans matching an optional `SubscriptionPlanFilter` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_list_plans(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: SubscriptionPlanFilter =
            parse_json_or_default(filter_json, "subscription plan filter")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().list_plans(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Activate a subscription plan.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_activate_plan(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "plan_id")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().activate_plan(uuid).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Archive a subscription plan.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_archive_plan(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "plan_id")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().archive_plan(uuid).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[derive(Deserialize)]
struct CreateSubscriptionFfiInput {
    customer_id: String,
    plan_id: String,
    price: Option<String>,
    payment_method_id: Option<String>,
    skip_trial: Option<bool>,
    coupon_code: Option<String>,
}

/// Subscribe a customer to an active subscription plan.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_subscribe(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let raw: CreateSubscriptionFfiInput = parse_json(input_json, "subscription input")?;
        let customer_id = uuid::Uuid::parse_str(&raw.customer_id)
            .map_err(|e| format!("Invalid customer_id '{}': {e}", raw.customer_id))?;
        let plan_id = uuid::Uuid::parse_str(&raw.plan_id)
            .map_err(|e| format!("Invalid plan_id '{}': {e}", raw.plan_id))?;
        let input = CreateSubscription {
            customer_id: customer_id.into(),
            plan_id,
            price: parse_opt_decimal(raw.price, "price")?,
            payment_method_id: raw.payment_method_id.filter(|s| !s.is_empty()),
            skip_trial: raw.skip_trial,
            coupon_code: raw.coupon_code.filter(|s| !s.is_empty()),
            ..Default::default()
        };
        use_handle(handle, |commerce| {
            commerce.subscriptions().subscribe(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Get a subscription by ID.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "subscription_id")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().get(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// Get a subscription by subscription number.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_get_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let num = cstr_to_opt_string(number).ok_or("Missing subscription number")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().get_by_number(&num).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

/// List subscriptions matching an optional `SubscriptionFilter` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: SubscriptionFilter = parse_json_or_default(filter_json, "subscription filter")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().list(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Pause a subscription with an optional `PauseSubscription` JSON body.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_pause(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "subscription_id")?;
        let input: PauseSubscription = parse_json_or_default(input_json, "pause subscription")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().pause(uuid.into(), input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Resume a paused subscription.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_resume(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "subscription_id")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().resume(uuid.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Cancel a subscription with an optional `CancelSubscription` JSON body.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_cancel(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "subscription_id")?;
        let input: CancelSubscription = parse_json_or_default(input_json, "cancel subscription")?;
        use_handle(handle, |commerce| {
            commerce.subscriptions().cancel(uuid.into(), input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Skip the next billing cycle of a subscription.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_subscription_skip_next_cycle(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let uuid = parse_uuid(id, "subscription_id")?;
        let input = SkipBillingCycle { reason: cstr_to_opt_string(reason) };
        use_handle(handle, |commerce| {
            commerce.subscriptions().skip_next_cycle(uuid.into(), input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}
