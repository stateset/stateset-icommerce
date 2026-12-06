//! Storefront, Finance, Routed Payments & B2B AP/Vendor Parity Finish-Off C FFI bindings for Go.
//!
//! Completes 100% engine parity across General Ledger (`46/46`), Gift Cards (`10/10`),
//! Store Credits (`7/7`), Loyalty (`14/14`), Promotions (`19/19`), Subscriptions (`35/35`),
//! Payment Obligations (`8/8`), Prepayments (`8/8`), Vendor Credits (`8/8`), and
//! Vendor Returns (`7/7`), plus server-side routed card payments (`RouteCard`).
//!
//! All monetary amounts and exact quantities cross the FFI boundary as exact
//! base-10 decimal strings (never floating-point). All C ABI prefixes are
//! disjoint from `v1.x` exports to preserve strict C ABI compatibility.

use super::finance_tax::{
    bool_result, optional_json_result, parse_date_cstr, parse_decimal_str, parse_json,
    parse_json_or_default, parse_uuid,
};
use super::*;
use crate::kernel::json_result;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use stateset_core::{
    AccountSubType, AccountType, ApplyPrepayment, ApplyPromotionsRequest, ApplyVendorCredit,
    BillingCycleFilter, BillingCycleStatus, CartId, CloseMonthOptions, ConditionOperator,
    ConditionType, CreateAutoPostingConfig, CreateGlAccount, CreateJournalEntry,
    CreateJournalEntryLine, CreatePaymentObligation, CreatePrepayment, CreatePromotionCondition,
    CreateVendorCredit, CreateVendorReturn, CreateVendorReturnItem, CurrencyCode, CustomerId,
    GiftCardId, GiftCardStatus, JournalEntryFilter, JournalEntryFx, JournalEntryType, OrderId,
    PaidMembershipRenewal, PaymentId, PaymentMethodType, PaymentObligationFilter,
    PaymentObligationId, PaymentObligationStatus, PrepaymentApplicationId, PrepaymentFilter,
    PrepaymentId, PrepaymentTargetType, ProductId, PromotionId, PromotionLineItem,
    PromotionUsageFilter, SubscriptionId, UpdateGiftCard, UpdatePromotion, UpdateSubscription,
    UpdateSubscriptionPlan, VendorCreditApplicationId, VendorCreditFilter, VendorCreditId,
    VendorCreditTargetType, VendorReturnFilter, VendorReturnId, VendorReturnReason,
};
use stateset_embedded::{
    AdyenProvider, CheckoutComProvider, PaymentProvider, ProcessorRoute, ProviderDecision,
    RoutedAuthorization, SquareProvider, StripeProvider,
};
use std::str::FromStr;
use uuid::Uuid;

fn with_commerce<F, R>(ptr: *mut CommerceHandle, f: F) -> Option<Result<R, String>>
where
    F: FnOnce(&RustCommerce) -> Result<R, String>,
{
    let shared = get_handle(ptr)?;
    let guard = match shared.lock() {
        Ok(g) => g,
        Err(e) => return Some(Err(format!("Lock failed: {e}"))),
    };
    Some(f(&guard))
}

fn parse_req_str(raw: *const c_char, label: &str) -> Result<String, String> {
    cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))
}

fn parse_opt_nonempty(raw: *const c_char) -> Option<String> {
    cstr_to_string(raw).filter(|s| !s.is_empty())
}

fn parse_dec_cstr(raw: *const c_char, label: &str) -> Result<Decimal, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    parse_decimal_str(&text, label)
}

fn parse_dt_cstr(raw: *const c_char, label: &str) -> Result<DateTime<Utc>, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    DateTime::parse_from_rfc3339(text.trim())
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| format!("Invalid {label} RFC3339 timestamp '{text}': {e}"))
}

// =============================================================================
// Serde-Safe DTO Wrappers (for Go omitempty JSON inputs)
// =============================================================================

#[derive(Deserialize)]
struct CreateGlAccountDto {
    account_number: String,
    name: String,
    #[serde(default)]
    description: Option<String>,
    account_type: AccountType,
    #[serde(default)]
    account_sub_type: Option<AccountSubType>,
    #[serde(default)]
    parent_account_id: Option<Uuid>,
    #[serde(default)]
    is_header: Option<bool>,
    #[serde(default)]
    is_posting: Option<bool>,
    #[serde(default)]
    currency: Option<CurrencyCode>,
}

impl From<CreateGlAccountDto> for CreateGlAccount {
    fn from(d: CreateGlAccountDto) -> Self {
        Self {
            account_number: d.account_number,
            name: d.name,
            description: d.description,
            account_type: d.account_type,
            account_sub_type: d.account_sub_type,
            parent_account_id: d.parent_account_id,
            is_header: d.is_header,
            is_posting: d.is_posting,
            currency: d.currency,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateJournalEntryLineDto {
    account_id: Uuid,
    description: Option<String>,
    debit_amount: Decimal,
    credit_amount: Decimal,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
}

impl From<CreateJournalEntryLineDto> for CreateJournalEntryLine {
    fn from(d: CreateJournalEntryLineDto) -> Self {
        Self {
            account_id: d.account_id,
            description: d.description,
            debit_amount: d.debit_amount,
            credit_amount: d.credit_amount,
            reference_type: d.reference_type,
            reference_id: d.reference_id,
        }
    }
}

#[derive(Deserialize)]
struct CreateJournalEntryDto {
    entry_date: NaiveDate,
    #[serde(default)]
    entry_type: Option<JournalEntryType>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    lines: Vec<CreateJournalEntryLineDto>,
    #[serde(default)]
    source_document_type: Option<String>,
    #[serde(default)]
    source_document_id: Option<Uuid>,
    #[serde(default)]
    auto_post: Option<bool>,
    #[serde(default)]
    fx: Option<JournalEntryFx>,
}

impl From<CreateJournalEntryDto> for CreateJournalEntry {
    fn from(d: CreateJournalEntryDto) -> Self {
        Self {
            entry_date: d.entry_date,
            entry_type: d.entry_type,
            description: d.description,
            lines: d.lines.into_iter().map(Into::into).collect(),
            source_document_type: d.source_document_type,
            source_document_id: d.source_document_id,
            auto_post: d.auto_post,
            fx: d.fx,
        }
    }
}

#[derive(Deserialize)]
struct CreateAutoPostingConfigDto {
    config_name: String,
    cash_account_id: Uuid,
    accounts_receivable_account_id: Uuid,
    inventory_account_id: Uuid,
    accounts_payable_account_id: Uuid,
    #[serde(default)]
    unearned_revenue_account_id: Option<Uuid>,
    sales_revenue_account_id: Uuid,
    #[serde(default)]
    shipping_revenue_account_id: Option<Uuid>,
    #[serde(default)]
    sales_tax_payable_account_id: Option<Uuid>,
    #[serde(default)]
    goods_received_not_invoiced_account_id: Option<Uuid>,
    #[serde(default)]
    inventory_adjustment_account_id: Option<Uuid>,
    #[serde(default)]
    work_in_progress_account_id: Option<Uuid>,
    cogs_account_id: Uuid,
    #[serde(default)]
    bad_debt_expense_account_id: Option<Uuid>,
    #[serde(default)]
    fx_gain_loss_account_id: Option<Uuid>,
    #[serde(default)]
    auto_post_depreciation: bool,
    #[serde(default)]
    auto_post_revenue_recognition: bool,
}

impl From<CreateAutoPostingConfigDto> for CreateAutoPostingConfig {
    fn from(d: CreateAutoPostingConfigDto) -> Self {
        Self {
            config_name: d.config_name,
            cash_account_id: d.cash_account_id,
            accounts_receivable_account_id: d.accounts_receivable_account_id,
            inventory_account_id: d.inventory_account_id,
            accounts_payable_account_id: d.accounts_payable_account_id,
            unearned_revenue_account_id: d.unearned_revenue_account_id,
            sales_revenue_account_id: d.sales_revenue_account_id,
            shipping_revenue_account_id: d.shipping_revenue_account_id,
            sales_tax_payable_account_id: d.sales_tax_payable_account_id,
            goods_received_not_invoiced_account_id: d.goods_received_not_invoiced_account_id,
            inventory_adjustment_account_id: d.inventory_adjustment_account_id,
            work_in_progress_account_id: d.work_in_progress_account_id,
            cogs_account_id: d.cogs_account_id,
            bad_debt_expense_account_id: d.bad_debt_expense_account_id,
            fx_gain_loss_account_id: d.fx_gain_loss_account_id,
            auto_post_depreciation: d.auto_post_depreciation,
            auto_post_revenue_recognition: d.auto_post_revenue_recognition,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CloseMonthOptionsDto {
    dry_run: bool,
    skip_depreciation: bool,
    skip_revenue_recognition: bool,
    skip_fx_revaluation: bool,
    skip_period_close: bool,
    fail_on_warnings: bool,
    closed_by: Option<String>,
}

impl From<CloseMonthOptionsDto> for CloseMonthOptions {
    fn from(d: CloseMonthOptionsDto) -> Self {
        Self {
            dry_run: d.dry_run,
            skip_depreciation: d.skip_depreciation,
            skip_revenue_recognition: d.skip_revenue_recognition,
            skip_fx_revaluation: d.skip_fx_revaluation,
            skip_period_close: d.skip_period_close,
            fail_on_warnings: d.fail_on_warnings,
            closed_by: d.closed_by,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UpdateGiftCardDto {
    status: Option<GiftCardStatus>,
    recipient_email: Option<String>,
    expires_at: Option<DateTime<Utc>>,
    clear_expires_at: Option<bool>,
}

impl From<UpdateGiftCardDto> for UpdateGiftCard {
    fn from(d: UpdateGiftCardDto) -> Self {
        let expires_at =
            if d.clear_expires_at == Some(true) { Some(None) } else { d.expires_at.map(Some) };
        Self { status: d.status, recipient_email: d.recipient_email, expires_at }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PromotionLineItemDto {
    id: String,
    product_id: Option<ProductId>,
    variant_id: Option<Uuid>,
    sku: Option<String>,
    category_ids: Vec<Uuid>,
    quantity: i32,
    unit_price: Decimal,
    line_total: Decimal,
}

impl From<PromotionLineItemDto> for PromotionLineItem {
    fn from(d: PromotionLineItemDto) -> Self {
        Self {
            id: d.id,
            product_id: d.product_id,
            variant_id: d.variant_id,
            sku: d.sku,
            category_ids: d.category_ids,
            quantity: d.quantity,
            unit_price: d.unit_price,
            line_total: d.line_total,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApplyPromotionsRequestDto {
    cart_id: Option<CartId>,
    customer_id: Option<CustomerId>,
    coupon_codes: Vec<String>,
    line_items: Vec<PromotionLineItemDto>,
    subtotal: Decimal,
    shipping_amount: Decimal,
    shipping_country: Option<String>,
    shipping_state: Option<String>,
    currency: CurrencyCode,
    is_first_order: bool,
}

impl From<ApplyPromotionsRequestDto> for ApplyPromotionsRequest {
    fn from(d: ApplyPromotionsRequestDto) -> Self {
        Self {
            cart_id: d.cart_id,
            customer_id: d.customer_id,
            coupon_codes: d.coupon_codes,
            line_items: d.line_items.into_iter().map(Into::into).collect(),
            subtotal: d.subtotal,
            shipping_amount: d.shipping_amount,
            shipping_country: d.shipping_country,
            shipping_state: d.shipping_state,
            currency: d.currency,
            is_first_order: d.is_first_order,
        }
    }
}

#[derive(Deserialize)]
struct RecordPromotionUsageDto {
    promotion_id: PromotionId,
    #[serde(default)]
    coupon_id: Option<Uuid>,
    #[serde(default)]
    customer_id: Option<CustomerId>,
    #[serde(default)]
    order_id: Option<OrderId>,
    #[serde(default)]
    cart_id: Option<CartId>,
    discount_amount: Decimal,
    #[serde(default = "default_usd_str")]
    currency: String,
}

fn default_usd_str() -> String {
    "USD".to_string()
}

#[derive(Deserialize)]
struct CreatePromotionConditionDto {
    condition_type: ConditionType,
    operator: ConditionOperator,
    value: String,
    #[serde(default = "default_true")]
    is_required: bool,
}

const fn default_true() -> bool {
    true
}

impl From<CreatePromotionConditionDto> for CreatePromotionCondition {
    fn from(d: CreatePromotionConditionDto) -> Self {
        Self {
            condition_type: d.condition_type,
            operator: d.operator,
            value: d.value,
            is_required: d.is_required,
        }
    }
}

#[derive(Deserialize)]
struct PaidMembershipRenewalDto {
    subscription_id: SubscriptionId,
    payment_id: PaymentId,
    invoice_key: String,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
    #[serde(default)]
    tax: Decimal,
}

impl From<PaidMembershipRenewalDto> for PaidMembershipRenewal {
    fn from(d: PaidMembershipRenewalDto) -> Self {
        Self {
            subscription_id: d.subscription_id,
            payment_id: d.payment_id,
            invoice_key: d.invoice_key,
            period_start: d.period_start,
            period_end: d.period_end,
            tax: d.tax,
        }
    }
}

#[derive(Deserialize)]
struct CreatePaymentObligationDto {
    supplier_id: Uuid,
    #[serde(default)]
    purchase_order_id: Option<Uuid>,
    amount: Decimal,
    #[serde(default)]
    currency: Option<CurrencyCode>,
    due_date: NaiveDate,
    #[serde(default)]
    notes: Option<String>,
}

impl From<CreatePaymentObligationDto> for CreatePaymentObligation {
    fn from(d: CreatePaymentObligationDto) -> Self {
        Self {
            supplier_id: d.supplier_id,
            purchase_order_id: d.purchase_order_id,
            amount: d.amount,
            currency: d.currency,
            due_date: d.due_date,
            notes: d.notes,
        }
    }
}

#[derive(Deserialize)]
struct CreatePrepaymentDto {
    supplier_id: Uuid,
    amount: Decimal,
    #[serde(default)]
    currency: Option<CurrencyCode>,
    #[serde(default)]
    method: Option<String>,
    #[serde(default)]
    reference: Option<String>,
    #[serde(default)]
    memo: Option<String>,
}

impl From<CreatePrepaymentDto> for CreatePrepayment {
    fn from(d: CreatePrepaymentDto) -> Self {
        Self {
            supplier_id: d.supplier_id,
            amount: d.amount,
            currency: d.currency,
            method: d.method,
            reference: d.reference,
            memo: d.memo,
        }
    }
}

#[derive(Deserialize)]
struct ApplyPrepaymentDto {
    #[serde(default)]
    target_type: PrepaymentTargetType,
    target_id: Uuid,
    amount: Decimal,
}

impl From<ApplyPrepaymentDto> for ApplyPrepayment {
    fn from(d: ApplyPrepaymentDto) -> Self {
        Self { target_type: d.target_type, target_id: d.target_id, amount: d.amount }
    }
}

#[derive(Deserialize)]
struct CreateVendorCreditDto {
    supplier_id: Uuid,
    #[serde(default)]
    vendor_return_id: Option<Uuid>,
    amount: Decimal,
    #[serde(default)]
    currency: Option<CurrencyCode>,
    #[serde(default)]
    memo: Option<String>,
}

impl From<CreateVendorCreditDto> for CreateVendorCredit {
    fn from(d: CreateVendorCreditDto) -> Self {
        Self {
            supplier_id: d.supplier_id,
            vendor_return_id: d.vendor_return_id,
            amount: d.amount,
            currency: d.currency,
            memo: d.memo,
        }
    }
}

#[derive(Deserialize)]
struct ApplyVendorCreditDto {
    #[serde(default)]
    target_type: VendorCreditTargetType,
    target_id: Uuid,
    amount: Decimal,
}

impl From<ApplyVendorCreditDto> for ApplyVendorCredit {
    fn from(d: ApplyVendorCreditDto) -> Self {
        Self { target_type: d.target_type, target_id: d.target_id, amount: d.amount }
    }
}

#[derive(Deserialize)]
struct CreateVendorReturnItemDto {
    product_id: ProductId,
    sku: String,
    source_location_id: i32,
    #[serde(default)]
    lot_id: Option<Uuid>,
    quantity: Decimal,
    unit_cost: Decimal,
    #[serde(default)]
    reason: VendorReturnReason,
}

impl From<CreateVendorReturnItemDto> for CreateVendorReturnItem {
    fn from(d: CreateVendorReturnItemDto) -> Self {
        Self {
            product_id: d.product_id,
            sku: d.sku,
            source_location_id: d.source_location_id,
            lot_id: d.lot_id,
            quantity: d.quantity,
            unit_cost: d.unit_cost,
            reason: d.reason,
        }
    }
}

#[derive(Deserialize)]
struct CreateVendorReturnDto {
    supplier_id: Uuid,
    warehouse_id: i32,
    #[serde(default)]
    purchase_order_id: Option<Uuid>,
    #[serde(default)]
    currency: Option<CurrencyCode>,
    #[serde(default)]
    items: Vec<CreateVendorReturnItemDto>,
    #[serde(default)]
    notes: Option<String>,
}

impl From<CreateVendorReturnDto> for CreateVendorReturn {
    fn from(d: CreateVendorReturnDto) -> Self {
        Self {
            supplier_id: d.supplier_id,
            warehouse_id: d.warehouse_id,
            purchase_order_id: d.purchase_order_id,
            currency: d.currency,
            items: d.items.into_iter().map(Into::into).collect(),
            notes: d.notes,
        }
    }
}

#[derive(Deserialize)]
struct CardProcessorAccountDto {
    account: String,
    provider: String,
    secret: String,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    merchant_account: Option<String>,
    #[serde(default)]
    live_prefix: Option<String>,
    #[serde(default)]
    processing_channel_id: Option<String>,
    #[serde(default)]
    return_url: Option<String>,
    #[serde(default)]
    sandbox: Option<bool>,
    #[serde(default)]
    currencies: Vec<String>,
    #[serde(default)]
    methods: Vec<String>,
    #[serde(default)]
    available: bool,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    customer: Option<String>,
}

#[derive(Deserialize)]
struct RouteCardInputDto {
    payment_id: PaymentId,
    action: String,
    #[serde(default)]
    accounts: Vec<CardProcessorAccountDto>,
    #[serde(default)]
    amount: Option<String>,
    #[serde(default)]
    request_key: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    account: Option<String>,
    #[serde(default)]
    reference: Option<String>,
}

#[derive(Serialize, Default)]
struct RouteCardOutputDto {
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    refund_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    amount: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    currency: Option<String>,
}

fn provider_decision_output(decision: ProviderDecision) -> RouteCardOutputDto {
    match decision {
        ProviderDecision::Authorized { reference } => RouteCardOutputDto {
            state: "authorized".to_string(),
            reference: Some(reference),
            ..Default::default()
        },
        ProviderDecision::Captured { reference } => RouteCardOutputDto {
            state: "captured".to_string(),
            reference: Some(reference),
            ..Default::default()
        },
        ProviderDecision::Pending { reference } => RouteCardOutputDto {
            state: "pending".to_string(),
            reference: Some(reference),
            ..Default::default()
        },
        ProviderDecision::RequiresAction { reference, action_url } => RouteCardOutputDto {
            state: "requires_action".to_string(),
            reference: Some(reference),
            action_url,
            ..Default::default()
        },
        ProviderDecision::Declined { code, message } => RouteCardOutputDto {
            state: "declined".to_string(),
            code: Some(code),
            message: Some(message),
            ..Default::default()
        },
    }
}

// =============================================================================
// General Ledger v2 Extensions (46/46 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_create_journal_entry_as(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
    actor: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateJournalEntryDto = parse_json(input_json, "create journal entry")?;
        let actor = parse_req_str(actor, "actor")?;
        with_commerce(handle, |c| {
            c.general_ledger()
                .create_journal_entry_as(dto.into(), &actor)
                .map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_get_auto_posting_config(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    optional_json_result(
        with_commerce(handle, |c| {
            c.general_ledger().get_auto_posting_config().map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())
        .and_then(|r| r),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_set_auto_posting_config(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateAutoPostingConfigDto = parse_json(input_json, "auto posting config")?;
        with_commerce(handle, |c| {
            c.general_ledger().set_auto_posting_config(dto.into()).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_revalue(
    handle: *mut CommerceHandle,
    as_of_date: *const c_char,
    base_currency: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let as_of = parse_date_cstr(as_of_date, "as_of_date")?;
        let currency = parse_opt_nonempty(base_currency)
            .map(|s| {
                stateset_core::Currency::from_str(s.trim())
                    .map_err(|e| format!("Invalid base_currency '{s}': {e}"))
            })
            .transpose()?;
        with_commerce(handle, |c| {
            c.general_ledger().revalue(as_of, currency).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_run_period_close(
    handle: *mut CommerceHandle,
    period_id: *const c_char,
    closed_by: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let pid = parse_uuid(period_id, "period_id")?;
        let closed_by = parse_req_str(closed_by, "closed_by")?;
        with_commerce(handle, |c| {
            c.general_ledger().run_period_close(pid, &closed_by).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_reclose_period(
    handle: *mut CommerceHandle,
    period_id: *const c_char,
    closed_by: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let pid = parse_uuid(period_id, "period_id")?;
        let closed_by = parse_req_str(closed_by, "closed_by")?;
        with_commerce(handle, |c| {
            c.general_ledger().reclose_period(pid, &closed_by).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_close_month(
    handle: *mut CommerceHandle,
    period_id: *const c_char,
    options_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let pid = parse_uuid(period_id, "period_id")?;
        let dto: CloseMonthOptionsDto = parse_json_or_default(options_json, "close month options")?;
        with_commerce(handle, |c| {
            c.general_ledger().close_month(pid, dto.into()).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_auto_post_invoice(
    handle: *mut CommerceHandle,
    invoice_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(invoice_id, "invoice_id")?;
        with_commerce(handle, |c| {
            c.general_ledger().auto_post_invoice(id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_auto_post_payment_received(
    handle: *mut CommerceHandle,
    payment_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(payment_id, "payment_id")?;
        with_commerce(handle, |c| {
            c.general_ledger().auto_post_payment_received(id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_auto_post_bill(
    handle: *mut CommerceHandle,
    bill_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(bill_id, "bill_id")?;
        with_commerce(handle, |c| c.general_ledger().auto_post_bill(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_auto_post_bill_payment(
    handle: *mut CommerceHandle,
    payment_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(payment_id, "payment_id")?;
        with_commerce(handle, |c| {
            c.general_ledger().auto_post_bill_payment(id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_auto_post_inventory_cost(
    handle: *mut CommerceHandle,
    cost_transaction_id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id = parse_uuid(cost_transaction_id, "cost_transaction_id")?;
        with_commerce(handle, |c| {
            c.general_ledger().auto_post_inventory_cost(id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_auto_post_credit_memo(
    handle: *mut CommerceHandle,
    credit_memo_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(credit_memo_id, "credit_memo_id")?;
        with_commerce(handle, |c| {
            c.general_ledger().auto_post_credit_memo(id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_auto_post_write_off(
    handle: *mut CommerceHandle,
    write_off_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(write_off_id, "write_off_id")?;
        with_commerce(handle, |c| {
            c.general_ledger().auto_post_write_off(id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_get_account_transactions(
    handle: *mut CommerceHandle,
    account_id: *const c_char,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(account_id, "account_id")?;
        let filter: JournalEntryFilter =
            parse_json_or_default(filter_json, "account transaction filter")?;
        with_commerce(handle, |c| {
            c.general_ledger().get_account_transactions(id, filter).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_create_accounts_batch(
    handle: *mut CommerceHandle,
    inputs_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dtos: Vec<CreateGlAccountDto> = parse_json(inputs_json, "create accounts batch")?;
        let inputs: Vec<CreateGlAccount> = dtos.into_iter().map(Into::into).collect();
        with_commerce(handle, |c| {
            c.general_ledger().create_accounts_batch(inputs).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ledger_v2_get_accounts_batch(
    handle: *mut CommerceHandle,
    ids_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let ids: Vec<Uuid> = parse_json(ids_json, "account ids")?;
        with_commerce(handle, |c| {
            c.general_ledger().get_accounts_batch(ids).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

// =============================================================================
// Gift Cards, Store Credits & Loyalty Finish-Off (100% each)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_v2_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(
        with_commerce(handle, |c| Ok(c.gift_cards().is_supported()))
            .ok_or_else(|| "Invalid commerce handle".to_string())
            .and_then(|r| r),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_gift_card_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let gid: GiftCardId = parse_uuid(id, "gift_card_id")?.into();
        let dto: UpdateGiftCardDto = parse_json(input_json, "update gift card")?;
        with_commerce(handle, |c| c.gift_cards().update(gid, dto.into()).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_store_credit_v2_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(
        with_commerce(handle, |c| Ok(c.store_credits().is_supported()))
            .ok_or_else(|| "Invalid commerce handle".to_string())
            .and_then(|r| r),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_loyalty_v2_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(
        with_commerce(handle, |c| Ok(c.loyalty().is_supported()))
            .ok_or_else(|| "Invalid commerce handle".to_string())
            .and_then(|r| r),
    )
}

// =============================================================================
// Promotions v2 Extensions (19/19 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let pid: PromotionId = parse_uuid(id, "promotion_id")?.into();
        let input: UpdatePromotion = parse_json(input_json, "update promotion")?;
        with_commerce(handle, |c| c.promotions().update(pid, input).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_v2_validate_coupon(
    handle: *mut CommerceHandle,
    code: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let code = parse_req_str(code, "code")?;
        with_commerce(handle, |c| c.promotions().validate_coupon(&code).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_v2_apply(
    handle: *mut CommerceHandle,
    request_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: ApplyPromotionsRequestDto = parse_json(request_json, "apply promotions request")?;
        with_commerce(handle, |c| c.promotions().apply(dto.into()).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_v2_record_usage(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: RecordPromotionUsageDto = parse_json(input_json, "record promotion usage")?;
        with_commerce(handle, |c| {
            c.promotions()
                .record_usage(
                    dto.promotion_id,
                    dto.coupon_id,
                    dto.customer_id,
                    dto.order_id,
                    dto.cart_id,
                    dto.discount_amount,
                    &dto.currency,
                )
                .map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_v2_list_usage(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: PromotionUsageFilter =
            parse_json_or_default(filter_json, "promotion usage filter")?;
        with_commerce(handle, |c| c.promotions().list_usage(filter).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_v2_get_active(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(
        with_commerce(handle, |c| c.promotions().get_active().map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())
            .and_then(|r| r),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_v2_is_valid(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    bool_result((|| {
        let pid: PromotionId = parse_uuid(id, "promotion_id")?.into();
        with_commerce(handle, |c| c.promotions().is_valid(pid).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_promotion_v2_add_condition(
    handle: *mut CommerceHandle,
    promotion_id: *const c_char,
    condition_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let pid: PromotionId = parse_uuid(promotion_id, "promotion_id")?.into();
        let dto: CreatePromotionConditionDto =
            parse_json(condition_json, "create promotion condition")?;
        with_commerce(handle, |c| {
            c.promotions().add_condition(pid, dto.into()).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

// =============================================================================
// Subscriptions v2 Extensions (35/35 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_update_plan(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "plan_id")?;
        let input: UpdateSubscriptionPlan = parse_json(input_json, "update subscription plan")?;
        with_commerce(handle, |c| {
            c.subscriptions().update_plan(id, input).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_enroll_paid_membership(
    handle: *mut CommerceHandle,
    payment_id: *const c_char,
    plan_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let payment_id: PaymentId = parse_uuid(payment_id, "payment_id")?.into();
        let plan_id = parse_uuid(plan_id, "plan_id")?;
        with_commerce(handle, |c| {
            c.subscriptions().enroll_paid_membership(payment_id, plan_id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_record_paid_renewal(
    handle: *mut CommerceHandle,
    receipt_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: PaidMembershipRenewalDto = parse_json(receipt_json, "paid membership renewal")?;
        with_commerce(handle, |c| {
            c.subscriptions().record_paid_renewal(dto.into()).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let sid: SubscriptionId = parse_uuid(id, "subscription_id")?.into();
        let input: UpdateSubscription = parse_json(input_json, "update subscription")?;
        with_commerce(handle, |c| c.subscriptions().update(sid, input).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_create_billing_cycle(
    handle: *mut CommerceHandle,
    subscription_id: *const c_char,
    cycle_number: i32,
    period_start: *const c_char,
    period_end: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let sid: SubscriptionId = parse_uuid(subscription_id, "subscription_id")?.into();
        let start = parse_dt_cstr(period_start, "period_start")?;
        let end = parse_dt_cstr(period_end, "period_end")?;
        with_commerce(handle, |c| {
            c.subscriptions()
                .create_billing_cycle(sid, cycle_number, start, end)
                .map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_create_claimed_billing_cycle(
    handle: *mut CommerceHandle,
    worker_id: *const c_char,
    subscription_id: *const c_char,
    cycle_number: i32,
    period_start: *const c_char,
    period_end: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let worker_id = parse_req_str(worker_id, "worker_id")?;
        let sid: SubscriptionId = parse_uuid(subscription_id, "subscription_id")?.into();
        let start = parse_dt_cstr(period_start, "period_start")?;
        let end = parse_dt_cstr(period_end, "period_end")?;
        with_commerce(handle, |c| {
            c.subscriptions()
                .create_claimed_billing_cycle(&worker_id, sid, cycle_number, start, end)
                .map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_get_billing_cycle(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id = parse_uuid(id, "billing_cycle_id")?;
        with_commerce(handle, |c| {
            c.subscriptions().get_billing_cycle(id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_list_billing_cycles(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: BillingCycleFilter =
            parse_json_or_default(filter_json, "billing cycle filter")?;
        with_commerce(handle, |c| {
            c.subscriptions().list_billing_cycles(filter).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_update_billing_cycle_status(
    handle: *mut CommerceHandle,
    id: *const c_char,
    status: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "billing_cycle_id")?;
        let status_str = parse_req_str(status, "status")?;
        let parsed = BillingCycleStatus::from_str(status_str.trim())
            .map_err(|e| format!("Invalid billing cycle status '{status_str}': {e}"))?;
        with_commerce(handle, |c| {
            c.subscriptions().update_billing_cycle_status(id, parsed).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_mark_cycle_paid(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "billing_cycle_id")?;
        with_commerce(handle, |c| c.subscriptions().mark_cycle_paid(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_mark_cycle_failed(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "billing_cycle_id")?;
        with_commerce(handle, |c| {
            c.subscriptions().mark_cycle_failed(id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_get_events(
    handle: *mut CommerceHandle,
    subscription_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let sid: SubscriptionId = parse_uuid(subscription_id, "subscription_id")?.into();
        with_commerce(handle, |c| c.subscriptions().get_events(sid).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_get_active_plans(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(
        with_commerce(handle, |c| c.subscriptions().get_active_plans().map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())
            .and_then(|r| r),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_get_customer_subscriptions(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let cid: CustomerId = parse_uuid(customer_id, "customer_id")?.into();
        with_commerce(handle, |c| {
            c.subscriptions().get_customer_subscriptions(cid).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_get_active_customer_subscriptions(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let cid: CustomerId = parse_uuid(customer_id, "customer_id")?.into();
        with_commerce(handle, |c| {
            c.subscriptions().get_active_customer_subscriptions(cid).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_is_active(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    bool_result((|| {
        let sid: SubscriptionId = parse_uuid(id, "subscription_id")?.into();
        with_commerce(handle, |c| c.subscriptions().is_active(sid).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_is_in_trial(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    bool_result((|| {
        let sid: SubscriptionId = parse_uuid(id, "subscription_id")?.into();
        with_commerce(handle, |c| c.subscriptions().is_in_trial(sid).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_get_due_for_billing(
    handle: *mut CommerceHandle,
    before: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let before_dt = parse_dt_cstr(before, "before")?;
        with_commerce(handle, |c| {
            c.subscriptions().get_due_for_billing(before_dt).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_claim_due_for_billing(
    handle: *mut CommerceHandle,
    limit: u32,
    worker_id: *const c_char,
    lease_secs: i64,
    now: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let worker_id = parse_req_str(worker_id, "worker_id")?;
        let now_dt = parse_dt_cstr(now, "now")?;
        with_commerce(handle, |c| {
            c.subscriptions()
                .claim_due_for_billing(limit, &worker_id, lease_secs, now_dt)
                .map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_release_billing_claim(
    handle: *mut CommerceHandle,
    id: *const c_char,
    worker_id: *const c_char,
) -> c_int {
    bool_result((|| {
        let sid: SubscriptionId = parse_uuid(id, "subscription_id")?.into();
        let worker_id = parse_req_str(worker_id, "worker_id")?;
        with_commerce(handle, |c| {
            c.subscriptions().release_billing_claim(sid, &worker_id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_sub_v2_get_trials_ending(
    handle: *mut CommerceHandle,
    within_days: i64,
) -> *mut c_char {
    json_result(
        with_commerce(handle, |c| {
            c.subscriptions().get_trials_ending(within_days).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())
        .and_then(|r| r),
    )
}

// =============================================================================
// Routed Card Payments (mirrors Node's card_routing::run)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pay_route_card(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: RouteCardInputDto = parse_json(input_json, "route card input")?;
        let providers: Vec<Box<dyn PaymentProvider>> = input
            .accounts
            .iter()
            .map(|route| -> Result<Box<dyn PaymentProvider>, String> {
                match route.provider.as_str() {
                    "stripe" => {
                        let client = StripeProvider::new(&route.secret)
                            .map_err(|e| format!("Invalid Stripe configuration: {e}"))?;
                        Ok(Box::new(match &route.customer {
                            Some(cid) => client
                                .with_customer(cid.clone())
                                .map_err(|e| format!("Invalid Stripe customer: {e}"))?,
                            None => client,
                        }))
                    }
                    "square" => Ok(Box::new(
                        SquareProvider::new(
                            &route.secret,
                            route.location.as_deref().unwrap_or(""),
                            route.sandbox.unwrap_or(true),
                        )
                        .map_err(|e| format!("Invalid Square configuration: {e}"))?,
                    )),
                    "adyen" => {
                        let merchant = route
                            .merchant_account
                            .as_deref()
                            .or(route.location.as_deref())
                            .unwrap_or("");
                        let mut client = AdyenProvider::new(
                            &route.secret,
                            merchant,
                            route.sandbox.unwrap_or(true),
                        )
                        .map_err(|e| format!("Invalid Adyen configuration: {e}"))?;
                        if let Some(prefix) = &route.live_prefix {
                            client = client
                                .with_live_prefix(prefix)
                                .map_err(|e| format!("Invalid Adyen live prefix: {e}"))?;
                        }
                        if let Some(return_url) = &route.return_url {
                            client = client.with_return_url(return_url);
                        }
                        if let Some(shopper) = &route.customer {
                            client = client.with_shopper_reference(shopper);
                        }
                        Ok(Box::new(client))
                    }
                    "checkout_com" | "checkout-com" | "checkout.com" => {
                        let mut client =
                            CheckoutComProvider::new(&route.secret, route.sandbox.unwrap_or(true))
                                .map_err(|e| format!("Invalid Checkout.com configuration: {e}"))?;
                        if let Some(channel_id) = &route.processing_channel_id {
                            client = client
                                .with_processing_channel_id(channel_id)
                                .map_err(|e| format!("Invalid Checkout.com channel ID: {e}"))?;
                        }
                        Ok(Box::new(client))
                    }
                    other => Err(format!("Unsupported card processor '{other}'")),
                }
            })
            .collect::<Result<Vec<_>, _>>()?;

        let currencies: Vec<Vec<&str>> = input
            .accounts
            .iter()
            .map(|r| r.currencies.iter().map(String::as_str).collect())
            .collect();
        let methods: Vec<Vec<PaymentMethodType>> = input
            .accounts
            .iter()
            .map(|r| {
                r.methods
                    .iter()
                    .map(|m| {
                        m.parse::<PaymentMethodType>()
                            .map_err(|e| format!("Invalid payment method '{m}': {e}"))
                    })
                    .collect()
            })
            .collect::<Result<Vec<_>, _>>()?;

        let routes: Vec<ProcessorRoute<'_>> = input
            .accounts
            .iter()
            .enumerate()
            .map(|(i, item)| ProcessorRoute {
                account: &item.account,
                provider: providers[i].as_ref(),
                currencies: &currencies[i],
                methods: &methods[i],
                available: item.available,
                token: item.token.as_deref().unwrap_or(""),
            })
            .collect();

        with_commerce(handle, |c| {
            let payments = c.payments();
            match input.action.as_str() {
                "expire" => Ok(RouteCardOutputDto {
                    state: if payments
                        .expire_unstarted_authorization(input.payment_id)
                        .map_err(|e| e.to_string())?
                    {
                        "expired".to_string()
                    } else {
                        "retained".to_string()
                    },
                    ..Default::default()
                }),
                "selected" => match payments
                    .selected_processor(input.payment_id)
                    .map_err(|e| e.to_string())?
                {
                    Some((account, provider, reference)) => Ok(RouteCardOutputDto {
                        state: "selected".to_string(),
                        account: Some(account),
                        provider: Some(provider),
                        reference: Some(reference),
                        ..Default::default()
                    }),
                    None => Ok(RouteCardOutputDto {
                        state: "unselected".to_string(),
                        ..Default::default()
                    }),
                },
                "authorize" | "reconcile" => {
                    let result = if input.action == "reconcile" {
                        payments.reconcile_routed_authorization(
                            input.payment_id,
                            &routes,
                            input.account.as_deref().unwrap_or(""),
                            input.reference.as_deref().unwrap_or(""),
                        )
                    } else {
                        payments.authorize_interactive(input.payment_id, &routes)
                    }
                    .map_err(|e| e.to_string())?;
                    Ok(match result {
                        RoutedAuthorization::CollectToken { account } => RouteCardOutputDto {
                            state: "collect_token".to_string(),
                            account: Some(account),
                            ..Default::default()
                        },
                        RoutedAuthorization::Decision { account, decision } => {
                            let mut out = provider_decision_output(decision);
                            out.account = account;
                            out
                        }
                    })
                }
                "capture" => Ok(provider_decision_output(
                    payments
                        .capture_routed(input.payment_id, &routes)
                        .map_err(|e| e.to_string())?,
                )),
                "refund" => {
                    let amount =
                        parse_decimal_str(input.amount.as_deref().unwrap_or(""), "refund amount")?;
                    let refund = payments
                        .refund_routed(
                            input.payment_id,
                            &routes,
                            amount,
                            input.request_key.as_deref().unwrap_or(""),
                            input.reason.as_deref().unwrap_or("Merchant refund"),
                        )
                        .map_err(|e| e.to_string())?;
                    Ok(RouteCardOutputDto {
                        state: refund.status.to_string(),
                        refund_id: Some(refund.id.to_string()),
                        amount: Some(refund.amount.normalize().to_string()),
                        currency: Some(refund.currency.to_string()),
                        ..Default::default()
                    })
                }
                other => Err(format!("Unknown card routing action '{other}'")),
            }
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

// =============================================================================
// Payment Obligations (8/8 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pay_obl_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(
        with_commerce(handle, |c| Ok(c.payment_obligations().is_supported()))
            .ok_or_else(|| "Invalid commerce handle".to_string())
            .and_then(|r| r),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pay_obl_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreatePaymentObligationDto = parse_json(input_json, "create payment obligation")?;
        with_commerce(handle, |c| {
            c.payment_obligations().create(dto.into()).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pay_obl_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: PaymentObligationId = parse_uuid(id, "payment_obligation_id")?.into();
        with_commerce(handle, |c| c.payment_obligations().get(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pay_obl_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: PaymentObligationFilter =
            parse_json_or_default(filter_json, "payment obligation filter")?;
        with_commerce(handle, |c| c.payment_obligations().list(filter).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pay_obl_record_payment(
    handle: *mut CommerceHandle,
    id: *const c_char,
    amount: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PaymentObligationId = parse_uuid(id, "payment_obligation_id")?.into();
        let amount = parse_dec_cstr(amount, "amount")?;
        with_commerce(handle, |c| {
            c.payment_obligations().record_payment(id, amount).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pay_obl_set_status(
    handle: *mut CommerceHandle,
    id: *const c_char,
    status: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PaymentObligationId = parse_uuid(id, "payment_obligation_id")?.into();
        let status_str = parse_req_str(status, "status")?;
        let parsed = PaymentObligationStatus::from_str(status_str.trim())
            .map_err(|e| format!("Invalid payment obligation status '{status_str}': {e}"))?;
        with_commerce(handle, |c| {
            c.payment_obligations().set_status(id, parsed).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pay_obl_link_bill(
    handle: *mut CommerceHandle,
    id: *const c_char,
    bill_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PaymentObligationId = parse_uuid(id, "payment_obligation_id")?.into();
        let bill_id = parse_uuid(bill_id, "bill_id")?;
        with_commerce(handle, |c| {
            c.payment_obligations().link_bill(id, bill_id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pay_obl_dashboard(
    handle: *mut CommerceHandle,
    today: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let date = parse_date_cstr(today, "today")?;
        with_commerce(handle, |c| {
            c.payment_obligations().dashboard(date).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

// =============================================================================
// Prepayments (8/8 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_prepay_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(
        with_commerce(handle, |c| Ok(c.prepayments().is_supported()))
            .ok_or_else(|| "Invalid commerce handle".to_string())
            .and_then(|r| r),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_prepay_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreatePrepaymentDto = parse_json(input_json, "create prepayment")?;
        with_commerce(handle, |c| c.prepayments().create(dto.into()).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_prepay_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: PrepaymentId = parse_uuid(id, "prepayment_id")?.into();
        with_commerce(handle, |c| c.prepayments().get(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_prepay_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: PrepaymentFilter = parse_json_or_default(filter_json, "prepayment filter")?;
        with_commerce(handle, |c| c.prepayments().list(filter).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_prepay_apply(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PrepaymentId = parse_uuid(id, "prepayment_id")?.into();
        let dto: ApplyPrepaymentDto = parse_json(input_json, "apply prepayment")?;
        with_commerce(handle, |c| c.prepayments().apply(id, dto.into()).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_prepay_list_applications(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PrepaymentId = parse_uuid(id, "prepayment_id")?.into();
        with_commerce(handle, |c| c.prepayments().list_applications(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_prepay_reverse_application(
    handle: *mut CommerceHandle,
    id: *const c_char,
    application_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PrepaymentId = parse_uuid(id, "prepayment_id")?.into();
        let app_id: PrepaymentApplicationId = parse_uuid(application_id, "application_id")?.into();
        with_commerce(handle, |c| {
            c.prepayments().reverse_application(id, app_id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_prepay_refund(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PrepaymentId = parse_uuid(id, "prepayment_id")?.into();
        with_commerce(handle, |c| c.prepayments().refund(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

// =============================================================================
// Vendor Credits (8/8 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vcred_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(
        with_commerce(handle, |c| Ok(c.vendor_credits().is_supported()))
            .ok_or_else(|| "Invalid commerce handle".to_string())
            .and_then(|r| r),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vcred_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateVendorCreditDto = parse_json(input_json, "create vendor credit")?;
        with_commerce(handle, |c| c.vendor_credits().create(dto.into()).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vcred_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: VendorCreditId = parse_uuid(id, "vendor_credit_id")?.into();
        with_commerce(handle, |c| c.vendor_credits().get(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vcred_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: VendorCreditFilter =
            parse_json_or_default(filter_json, "vendor credit filter")?;
        with_commerce(handle, |c| c.vendor_credits().list(filter).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vcred_apply(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: VendorCreditId = parse_uuid(id, "vendor_credit_id")?.into();
        let dto: ApplyVendorCreditDto = parse_json(input_json, "apply vendor credit")?;
        with_commerce(handle, |c| {
            c.vendor_credits().apply(id, dto.into()).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vcred_list_applications(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: VendorCreditId = parse_uuid(id, "vendor_credit_id")?.into();
        with_commerce(handle, |c| {
            c.vendor_credits().list_applications(id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vcred_reverse_application(
    handle: *mut CommerceHandle,
    id: *const c_char,
    application_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: VendorCreditId = parse_uuid(id, "vendor_credit_id")?.into();
        let app_id: VendorCreditApplicationId =
            parse_uuid(application_id, "application_id")?.into();
        with_commerce(handle, |c| {
            c.vendor_credits().reverse_application(id, app_id).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vcred_cancel(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: VendorCreditId = parse_uuid(id, "vendor_credit_id")?.into();
        with_commerce(handle, |c| c.vendor_credits().cancel(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

// =============================================================================
// Vendor Returns (7/7 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vret_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(
        with_commerce(handle, |c| Ok(c.vendor_returns().is_supported()))
            .ok_or_else(|| "Invalid commerce handle".to_string())
            .and_then(|r| r),
    )
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vret_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateVendorReturnDto = parse_json(input_json, "create vendor return")?;
        with_commerce(handle, |c| c.vendor_returns().create(dto.into()).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vret_get(handle: *mut CommerceHandle, id: *const c_char) -> *mut c_char {
    optional_json_result((|| {
        let id: VendorReturnId = parse_uuid(id, "vendor_return_id")?.into();
        with_commerce(handle, |c| c.vendor_returns().get(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vret_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: VendorReturnFilter =
            parse_json_or_default(filter_json, "vendor return filter")?;
        with_commerce(handle, |c| c.vendor_returns().list(filter).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vret_submit(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: VendorReturnId = parse_uuid(id, "vendor_return_id")?.into();
        with_commerce(handle, |c| c.vendor_returns().submit(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vret_process(
    handle: *mut CommerceHandle,
    id: *const c_char,
    generate_credit: c_int,
) -> *mut c_char {
    json_result((|| {
        let id: VendorReturnId = parse_uuid(id, "vendor_return_id")?.into();
        with_commerce(handle, |c| {
            c.vendor_returns().process(id, generate_credit != 0).map_err(|e| e.to_string())
        })
        .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_vret_cancel(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: VendorReturnId = parse_uuid(id, "vendor_return_id")?.into();
        with_commerce(handle, |c| c.vendor_returns().cancel(id).map_err(|e| e.to_string()))
            .ok_or_else(|| "Invalid commerce handle".to_string())?
    })())
}
