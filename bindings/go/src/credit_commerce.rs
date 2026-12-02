//! B2B Credit Management, Fixed Assets, Shipping Zones, Reviews, Wishlists,
//! Customer Segments, and exact-decimal Currency & Analytics completion C FFI
//! bindings for Go.
//!
//! All monetary amounts and rates cross the FFI boundary as exact base-10
//! decimal strings (never floating-point). Symbol namespaces
//! (`stateset_b2b_credit_*`, `stateset_asset_*`, `stateset_shipzone_*`,
//! `stateset_review_*`, `stateset_wishlist_*`, `stateset_segment_*`,
//! `stateset_fx_*`, `stateset_analytics_v2_*`) are intentionally disjoint from
//! legacy `v1.x` exports in `lib.rs` to preserve strict C ABI compatibility.

use super::finance_tax::{
    bool_result, optional_json_result, parse_date_cstr, parse_decimal_str, parse_json,
    parse_json_or_default, parse_uuid, unit_result,
};
use super::*;
use crate::kernel::json_result;
use serde::Serialize;
use stateset_core::{
    AddWishlistItem, AnalyticsQuery, ConvertCurrency, CreateCreditAccount, CreateFixedAsset,
    CreateReview, CreateSegment, CreateShippingZone, CreateWishlist, CreateZoneShippingMethod,
    CreditAccountFilter, CreditAgingBucket, CreditApplicationFilter, CreditHoldFilter, CreditId,
    CreditTransactionFilter, Currency, CustomerId, ExchangeRateFilter, FixedAssetFilter, OrderId,
    PlaceCreditHold, ProductId, RecordCreditTransaction, ReleaseCreditHold,
    ReviewCreditApplication, ReviewFilter, ReviewId, SegmentFilter, SegmentId, SetExchangeRate,
    ShippingMethodId, ShippingZoneFilter, ShippingZoneId, StoreCurrencySettings,
    SubmitCreditApplication, TimeGranularity, UpdateCreditAccount, UpdateFixedAsset, UpdateReview,
    UpdateSegment, UpdateShippingZone, UpdateWishlist, WishlistFilter, WishlistId,
    ZoneShippingMethodFilter, ZoneShippingRateRequest,
};
use std::str::FromStr;

#[derive(Serialize)]
struct CreditAgingReportRow {
    customer_id: CustomerId,
    bucket: CreditAgingBucket,
}

fn parse_currency(raw: *const c_char, label: &str) -> Result<Currency, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    Currency::from_str(&text).map_err(|e| format!("Invalid {label} '{text}': {e}"))
}

fn parse_decimal_cstr(raw: *const c_char, label: &str) -> Result<rust_decimal::Decimal, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    parse_decimal_str(&text, label)
}

fn parse_non_negative_u32(val: c_int, label: &str) -> Result<u32, String> {
    u32::try_from(val).map_err(|_| format!("{label} must be non-negative"))
}

fn parse_optional_positive_u32(val: c_int) -> Option<u32> {
    if val > 0 { u32::try_from(val).ok() } else { None }
}

fn parse_granularity(raw: *const c_char) -> Result<TimeGranularity, String> {
    let text = cstr_to_string(raw).ok_or_else(|| "Missing granularity".to_string())?;
    let normalized = text.trim().to_ascii_lowercase();
    serde_json::from_value(serde_json::Value::String(normalized))
        .map_err(|e| format!("Invalid granularity '{text}': {e}"))
}

// =============================================================================
// B2B Credit Management API (29 methods, exact-decimal)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_create_account(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateCreditAccount = parse_json(input_json, "create credit account")?;
        use_handle(handle, |commerce| {
            commerce.credit().create_credit_account(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_get_account(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CreditId::from(parse_uuid(id, "credit account id")?);
        use_handle(handle, |commerce| {
            commerce.credit().get_credit_account(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_get_account_by_customer(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.credit().get_credit_account_by_customer(customer_id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_update_account(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = CreditId::from(parse_uuid(id, "credit account id")?);
        let input: UpdateCreditAccount = parse_json(input_json, "update credit account")?;
        use_handle(handle, |commerce| {
            commerce.credit().update_credit_account(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_list_accounts(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CreditAccountFilter =
            parse_json_or_default(filter_json, "credit account filter")?;
        use_handle(handle, |commerce| {
            commerce.credit().list_credit_accounts(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_adjust_limit(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    new_limit: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        let new_limit = parse_decimal_cstr(new_limit, "new limit")?;
        let reason = cstr_to_string(reason).ok_or_else(|| "Missing reason".to_string())?;
        use_handle(handle, |commerce| {
            commerce
                .credit()
                .adjust_credit_limit(customer_id, new_limit, &reason)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_suspend_account(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        let reason = cstr_to_string(reason).ok_or_else(|| "Missing reason".to_string())?;
        use_handle(handle, |commerce| {
            commerce
                .credit()
                .suspend_credit_account(customer_id, &reason)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_reactivate_account(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.credit().reactivate_credit_account(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_check(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    order_amount: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        let order_amount = parse_decimal_cstr(order_amount, "order amount")?;
        use_handle(handle, |commerce| {
            commerce.credit().check_credit(customer_id, order_amount).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_reserve(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    order_id: *const c_char,
    amount: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        let amount = parse_decimal_cstr(amount, "reserve amount")?;
        use_handle(handle, |commerce| {
            commerce
                .credit()
                .reserve_credit(customer_id, order_id, amount)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_release_reservation(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        use_handle(handle, |commerce| {
            commerce
                .credit()
                .release_credit_reservation(customer_id, order_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_charge(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    order_id: *const c_char,
    amount: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        let amount = parse_decimal_cstr(amount, "charge amount")?;
        use_handle(handle, |commerce| {
            commerce
                .credit()
                .charge_credit(customer_id, order_id, amount)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_place_hold(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: PlaceCreditHold = parse_json(input_json, "place credit hold")?;
        use_handle(handle, |commerce| {
            commerce.credit().place_hold(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_get_hold(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "hold id")?;
        use_handle(handle, |commerce| commerce.credit().get_hold(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_list_holds(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CreditHoldFilter = parse_json_or_default(filter_json, "credit hold filter")?;
        use_handle(handle, |commerce| {
            commerce.credit().list_holds(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_release_hold(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: ReleaseCreditHold = parse_json(input_json, "release credit hold")?;
        use_handle(handle, |commerce| {
            commerce.credit().release_hold(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_get_active_holds(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.credit().get_active_holds(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_get_holds_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order id")?);
        use_handle(handle, |commerce| {
            commerce.credit().get_holds_for_order(order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_submit_application(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: SubmitCreditApplication = parse_json(input_json, "submit credit application")?;
        use_handle(handle, |commerce| {
            commerce.credit().submit_application(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_get_application(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "application id")?;
        use_handle(handle, |commerce| {
            commerce.credit().get_application(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_list_applications(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CreditApplicationFilter =
            parse_json_or_default(filter_json, "credit application filter")?;
        use_handle(handle, |commerce| {
            commerce.credit().list_applications(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_review_application(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: ReviewCreditApplication = parse_json(input_json, "review credit application")?;
        use_handle(handle, |commerce| {
            commerce.credit().review_application(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_withdraw_application(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "application id")?;
        use_handle(handle, |commerce| {
            commerce.credit().withdraw_application(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_record_transaction(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: RecordCreditTransaction = parse_json(input_json, "record credit transaction")?;
        use_handle(handle, |commerce| {
            commerce.credit().record_transaction(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_list_transactions(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CreditTransactionFilter =
            parse_json_or_default(filter_json, "credit transaction filter")?;
        use_handle(handle, |commerce| {
            commerce.credit().list_transactions(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_apply_payment(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
    amount: *const c_char,
    reference_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        let amount = parse_decimal_cstr(amount, "payment amount")?;
        let reference_id = match cstr_to_opt_string(reference_id) {
            Some(text) => Some(
                uuid::Uuid::parse_str(text.trim())
                    .map_err(|e| format!("Invalid reference_id UUID '{text}': {e}"))?,
            ),
            None => None,
        };
        use_handle(handle, |commerce| {
            commerce
                .credit()
                .apply_payment(customer_id, amount, reference_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_get_customer_summary(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.credit().get_customer_summary(customer_id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_get_aging_report(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        let rows = commerce.credit().get_aging_report().map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .map(|(customer_id, bucket)| CreditAgingReportRow { customer_id, bucket })
            .collect::<Vec<_>>())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_b2b_credit_get_over_limit_customers(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.credit().get_over_limit_customers().map_err(|e| e.to_string())
    });
    json_result(result)
}

// =============================================================================
// Fixed Assets API (11 methods, exact-decimal)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |commerce| Ok(commerce.fixed_assets().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateFixedAsset = parse_json(input_json, "create fixed asset")?;
        use_handle(handle, |commerce| {
            commerce.fixed_assets().create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "fixed asset id")?;
        use_handle(handle, |commerce| commerce.fixed_assets().get(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: FixedAssetFilter = parse_json_or_default(filter_json, "fixed asset filter")?;
        use_handle(handle, |commerce| {
            commerce.fixed_assets().list(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "fixed asset id")?;
        let input: UpdateFixedAsset = parse_json(input_json, "update fixed asset")?;
        use_handle(handle, |commerce| {
            commerce.fixed_assets().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_place_in_service(
    handle: *mut CommerceHandle,
    id: *const c_char,
    date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "fixed asset id")?;
        let date = parse_date_cstr(date, "in_service_date")?;
        use_handle(handle, |commerce| {
            commerce.fixed_assets().place_in_service(id, date).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_dispose(
    handle: *mut CommerceHandle,
    id: *const c_char,
    date: *const c_char,
    proceeds: *const c_char,
    notes: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "fixed asset id")?;
        let date = parse_date_cstr(date, "disposal_date")?;
        let proceeds = parse_decimal_cstr(proceeds, "proceeds")?;
        let notes = cstr_to_opt_string(notes);
        use_handle(handle, |commerce| {
            commerce.fixed_assets().dispose(id, date, proceeds, notes).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_write_off(
    handle: *mut CommerceHandle,
    id: *const c_char,
    date: *const c_char,
    notes: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "fixed asset id")?;
        let date = parse_date_cstr(date, "write_off_date")?;
        let notes = cstr_to_opt_string(notes);
        use_handle(handle, |commerce| {
            commerce.fixed_assets().write_off(id, date, notes).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_generate_schedule(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "fixed asset id")?;
        use_handle(handle, |commerce| {
            commerce.fixed_assets().generate_schedule(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_get_schedule(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "fixed asset id")?;
        use_handle(handle, |commerce| {
            commerce.fixed_assets().get_schedule(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_asset_post_depreciation(
    handle: *mut CommerceHandle,
    id: *const c_char,
    periods: c_int,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "fixed asset id")?;
        let periods = parse_non_negative_u32(periods, "periods")?;
        use_handle(handle, |commerce| {
            commerce.fixed_assets().post_depreciation(id, periods).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Shipping Zones & Methods API (12 methods, exact-decimal)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |commerce| Ok(commerce.shipping_zones().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateShippingZone = parse_json(input_json, "create shipping zone")?;
        use_handle(handle, |commerce| {
            commerce.shipping_zones().create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShippingZoneId::from(parse_uuid(id, "shipping zone id")?);
        use_handle(handle, |commerce| commerce.shipping_zones().get(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShippingZoneId::from(parse_uuid(id, "shipping zone id")?);
        let input: UpdateShippingZone = parse_json(input_json, "update shipping zone")?;
        use_handle(handle, |commerce| {
            commerce.shipping_zones().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ShippingZoneFilter =
            parse_json_or_default(filter_json, "shipping zone filter")?;
        use_handle(handle, |commerce| {
            commerce.shipping_zones().list(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_delete(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = ShippingZoneId::from(parse_uuid(id, "shipping zone id")?);
        use_handle(handle, |commerce| {
            commerce.shipping_zones().delete(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_find_matching(
    handle: *mut CommerceHandle,
    country: *const c_char,
    region: *const c_char,
    postal_code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let country = cstr_to_string(country).ok_or_else(|| "Missing country".to_string())?;
        let region = cstr_to_opt_string(region);
        let postal_code = cstr_to_opt_string(postal_code);
        use_handle(handle, |commerce| {
            commerce
                .shipping_zones()
                .find_matching_zones(&country, region.as_deref(), postal_code.as_deref())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_create_method(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateZoneShippingMethod =
            parse_json(input_json, "create zone shipping method")?;
        use_handle(handle, |commerce| {
            commerce.shipping_zones().create_method(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_get_method(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ShippingMethodId::from(parse_uuid(id, "shipping method id")?);
        use_handle(handle, |commerce| {
            commerce.shipping_zones().get_method(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_list_methods(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ZoneShippingMethodFilter =
            parse_json_or_default(filter_json, "zone shipping method filter")?;
        use_handle(handle, |commerce| {
            commerce.shipping_zones().list_methods(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_delete_method(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = ShippingMethodId::from(parse_uuid(id, "shipping method id")?);
        use_handle(handle, |commerce| {
            commerce.shipping_zones().delete_method(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_shipzone_calculate_rates(
    handle: *mut CommerceHandle,
    request_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let request: ZoneShippingRateRequest =
            parse_json(request_json, "zone shipping rate request")?;
        use_handle(handle, |commerce| {
            commerce.shipping_zones().calculate_rates(request).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Reviews API (9 methods)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_review_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |commerce| Ok(commerce.reviews().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_review_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateReview = parse_json(input_json, "create review")?;
        use_handle(handle, |commerce| commerce.reviews().create(input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_review_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ReviewId::from(parse_uuid(id, "review id")?);
        use_handle(handle, |commerce| commerce.reviews().get(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_review_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ReviewId::from(parse_uuid(id, "review id")?);
        let input: UpdateReview = parse_json(input_json, "update review")?;
        use_handle(handle, |commerce| {
            commerce.reviews().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_review_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ReviewFilter = parse_json_or_default(filter_json, "review filter")?;
        use_handle(handle, |commerce| commerce.reviews().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_review_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    let result = (|| {
        let id = ReviewId::from(parse_uuid(id, "review id")?);
        use_handle(handle, |commerce| commerce.reviews().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_review_get_summary(
    handle: *mut CommerceHandle,
    product_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let product_id = ProductId::from(parse_uuid(product_id, "product id")?);
        use_handle(handle, |commerce| {
            commerce.reviews().get_summary(product_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_review_mark_helpful(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = ReviewId::from(parse_uuid(id, "review id")?);
        use_handle(handle, |commerce| {
            commerce.reviews().mark_helpful(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_review_mark_reported(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = ReviewId::from(parse_uuid(id, "review id")?);
        use_handle(handle, |commerce| {
            commerce.reviews().mark_reported(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

// =============================================================================
// Wishlists API (8 methods)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wishlist_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |commerce| Ok(commerce.wishlists().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wishlist_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateWishlist = parse_json(input_json, "create wishlist")?;
        use_handle(handle, |commerce| commerce.wishlists().create(input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wishlist_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = WishlistId::from(parse_uuid(id, "wishlist id")?);
        use_handle(handle, |commerce| commerce.wishlists().get(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wishlist_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = WishlistId::from(parse_uuid(id, "wishlist id")?);
        let input: UpdateWishlist = parse_json(input_json, "update wishlist")?;
        use_handle(handle, |commerce| {
            commerce.wishlists().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wishlist_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WishlistFilter = parse_json_or_default(filter_json, "wishlist filter")?;
        use_handle(handle, |commerce| commerce.wishlists().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wishlist_delete(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = WishlistId::from(parse_uuid(id, "wishlist id")?);
        use_handle(handle, |commerce| commerce.wishlists().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wishlist_add_item(
    handle: *mut CommerceHandle,
    wishlist_id: *const c_char,
    item_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let wishlist_id = WishlistId::from(parse_uuid(wishlist_id, "wishlist id")?);
        let item: AddWishlistItem = parse_json(item_json, "add wishlist item")?;
        use_handle(handle, |commerce| {
            commerce.wishlists().add_item(wishlist_id, item).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wishlist_remove_item(
    handle: *mut CommerceHandle,
    wishlist_id: *const c_char,
    product_id: *const c_char,
) -> c_int {
    let result = (|| {
        let wishlist_id = WishlistId::from(parse_uuid(wishlist_id, "wishlist id")?);
        let product_id = ProductId::from(parse_uuid(product_id, "product id")?);
        use_handle(handle, |commerce| {
            commerce.wishlists().remove_item(wishlist_id, product_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

// =============================================================================
// Customer Segments API (11 methods)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |commerce| Ok(commerce.segments().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateSegment = parse_json(input_json, "create segment")?;
        use_handle(handle, |commerce| commerce.segments().create(input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = SegmentId::from(parse_uuid(id, "segment id")?);
        use_handle(handle, |commerce| commerce.segments().get(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = SegmentId::from(parse_uuid(id, "segment id")?);
        let input: UpdateSegment = parse_json(input_json, "update segment")?;
        use_handle(handle, |commerce| {
            commerce.segments().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: SegmentFilter = parse_json_or_default(filter_json, "segment filter")?;
        use_handle(handle, |commerce| commerce.segments().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    let result = (|| {
        let id = SegmentId::from(parse_uuid(id, "segment id")?);
        use_handle(handle, |commerce| commerce.segments().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_add_member(
    handle: *mut CommerceHandle,
    segment_id: *const c_char,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let segment_id = SegmentId::from(parse_uuid(segment_id, "segment id")?);
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.segments().add_member(segment_id, customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_remove_member(
    handle: *mut CommerceHandle,
    segment_id: *const c_char,
    customer_id: *const c_char,
) -> c_int {
    let result = (|| {
        let segment_id = SegmentId::from(parse_uuid(segment_id, "segment id")?);
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.segments().remove_member(segment_id, customer_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_list_members(
    handle: *mut CommerceHandle,
    segment_id: *const c_char,
    limit: c_int,
    offset: c_int,
) -> *mut c_char {
    let result = (|| {
        let segment_id = SegmentId::from(parse_uuid(segment_id, "segment id")?);
        let limit = parse_optional_positive_u32(limit);
        let offset = if offset >= 0 { u32::try_from(offset).ok() } else { None };
        use_handle(handle, |commerce| {
            commerce.segments().list_members(segment_id, limit, offset).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_is_member(
    handle: *mut CommerceHandle,
    segment_id: *const c_char,
    customer_id: *const c_char,
) -> c_int {
    let result = (|| {
        let segment_id = SegmentId::from(parse_uuid(segment_id, "segment id")?);
        let customer_id = CustomerId::from(parse_uuid(customer_id, "customer id")?);
        use_handle(handle, |commerce| {
            commerce.segments().is_member(segment_id, customer_id).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_segment_count_members(
    handle: *mut CommerceHandle,
    segment_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let segment_id = SegmentId::from(parse_uuid(segment_id, "segment id")?);
        use_handle(handle, |commerce| {
            commerce.segments().count_members(segment_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Currency & FX Completion API (exact-decimal, 14 exports -> 16/16 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_set_rate(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: SetExchangeRate = parse_json(input_json, "set exchange rate")?;
        use_handle(handle, |commerce| {
            commerce.currency().set_rate(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_set_rates(
    handle: *mut CommerceHandle,
    inputs_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let inputs: Vec<SetExchangeRate> = parse_json(inputs_json, "set exchange rates")?;
        use_handle(handle, |commerce| {
            commerce.currency().set_rates(inputs).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_get_rates_for(
    handle: *mut CommerceHandle,
    base_currency: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let base = parse_currency(base_currency, "base currency")?;
        use_handle(handle, |commerce| {
            commerce.currency().get_rates_for(base).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_list_rates(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ExchangeRateFilter =
            parse_json_or_default(filter_json, "exchange rate filter")?;
        use_handle(handle, |commerce| {
            commerce.currency().list_rates(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_delete_rate(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "exchange rate id")?;
        use_handle(handle, |commerce| {
            commerce.currency().delete_rate(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_convert(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: ConvertCurrency = parse_json(input_json, "convert currency")?;
        use_handle(handle, |commerce| commerce.currency().convert(input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_convert_amount(
    handle: *mut CommerceHandle,
    amount: *const c_char,
    from_currency: *const c_char,
    to_currency: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let amount = parse_decimal_cstr(amount, "amount")?;
        let from = parse_currency(from_currency, "from currency")?;
        let to = parse_currency(to_currency, "to currency")?;
        use_handle(handle, |commerce| {
            commerce
                .currency()
                .convert_amount(amount, from, to)
                .map(|v| v.to_string())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_update_settings(
    handle: *mut CommerceHandle,
    settings_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let settings: StoreCurrencySettings = parse_json(settings_json, "store currency settings")?;
        use_handle(handle, |commerce| {
            commerce.currency().update_settings(settings).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_set_base_currency(
    handle: *mut CommerceHandle,
    currency: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let currency = parse_currency(currency, "base currency")?;
        use_handle(handle, |commerce| {
            commerce.currency().set_base_currency(currency).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_enable_currencies(
    handle: *mut CommerceHandle,
    currencies_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let currencies: Vec<Currency> = parse_json(currencies_json, "enabled currencies")?;
        use_handle(handle, |commerce| {
            commerce.currency().enable_currencies(currencies).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_is_enabled(
    handle: *mut CommerceHandle,
    currency: *const c_char,
) -> c_int {
    let result = (|| {
        let currency = parse_currency(currency, "currency")?;
        use_handle(handle, |commerce| {
            commerce.currency().is_enabled(currency).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_base_currency(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.currency().base_currency().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_enabled_currencies(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.currency().enabled_currencies().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fx_format(
    handle: *mut CommerceHandle,
    amount: *const c_char,
    currency: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let amount = parse_decimal_cstr(amount, "amount")?;
        let currency = parse_currency(currency, "currency")?;
        use_handle(handle, |commerce| Ok(commerce.currency().format(amount, currency)))
    })();
    json_result(result)
}

// =============================================================================
// Analytics & Forecasting Completion API (11 exports -> 14/14 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_revenue_by_period(
    handle: *mut CommerceHandle,
    query_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let query: AnalyticsQuery = parse_json_or_default(query_json, "analytics query")?;
        use_handle(handle, |commerce| {
            commerce.analytics().revenue_by_period(query).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_product_performance(
    handle: *mut CommerceHandle,
    query_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let query: AnalyticsQuery = parse_json_or_default(query_json, "analytics query")?;
        use_handle(handle, |commerce| {
            commerce.analytics().product_performance(query).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_customer_metrics(
    handle: *mut CommerceHandle,
    query_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let query: AnalyticsQuery = parse_json_or_default(query_json, "analytics query")?;
        use_handle(handle, |commerce| {
            commerce.analytics().customer_metrics(query).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_inventory_health(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.analytics().inventory_health().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_low_stock_items(
    handle: *mut CommerceHandle,
    threshold: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let threshold = match cstr_to_opt_string(threshold) {
            Some(text) => Some(
                Decimal::from_str(text.trim())
                    .map_err(|e| format!("Invalid threshold '{text}': {e}"))?,
            ),
            None => None,
        };
        use_handle(handle, |commerce| {
            commerce.analytics().low_stock_items(threshold).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_inventory_movement(
    handle: *mut CommerceHandle,
    query_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let query: AnalyticsQuery = parse_json_or_default(query_json, "analytics query")?;
        use_handle(handle, |commerce| {
            commerce.analytics().inventory_movement(query).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_order_status_breakdown(
    handle: *mut CommerceHandle,
    query_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let query: AnalyticsQuery = parse_json_or_default(query_json, "analytics query")?;
        use_handle(handle, |commerce| {
            commerce.analytics().order_status_breakdown(query).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_fulfillment_metrics(
    handle: *mut CommerceHandle,
    query_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let query: AnalyticsQuery = parse_json_or_default(query_json, "analytics query")?;
        use_handle(handle, |commerce| {
            commerce.analytics().fulfillment_metrics(query).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_return_metrics(
    handle: *mut CommerceHandle,
    query_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let query: AnalyticsQuery = parse_json_or_default(query_json, "analytics query")?;
        use_handle(handle, |commerce| {
            commerce.analytics().return_metrics(query).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_demand_forecast(
    handle: *mut CommerceHandle,
    skus_json: *const c_char,
    days_ahead: c_int,
) -> *mut c_char {
    let result = (|| {
        let skus: Option<Vec<String>> = match cstr_to_opt_string(skus_json) {
            Some(raw) if raw.trim() != "null" => {
                let parsed: Vec<String> =
                    serde_json::from_str(&raw).map_err(|e| format!("Invalid skus JSON: {e}"))?;
                if parsed.is_empty() { None } else { Some(parsed) }
            }
            _ => None,
        };
        let days = parse_non_negative_u32(days_ahead, "days_ahead")?;
        use_handle(handle, |commerce| {
            commerce.analytics().demand_forecast(skus, days).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_analytics_v2_revenue_forecast(
    handle: *mut CommerceHandle,
    periods_ahead: c_int,
    granularity: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let periods = parse_non_negative_u32(periods_ahead, "periods_ahead")?;
        let granularity = parse_granularity(granularity)?;
        use_handle(handle, |commerce| {
            commerce.analytics().revenue_forecast(periods, granularity).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}
