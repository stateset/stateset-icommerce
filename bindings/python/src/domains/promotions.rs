#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Promotions Types
// ============================================================================

/// Promotion output
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Promotion {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) promotion_type: String,
    #[pyo3(get)]
    pub(crate) trigger: String,
    #[pyo3(get)]
    pub(crate) target: String,
    #[pyo3(get)]
    pub(crate) stacking: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) percentage_off: Option<f64>,
    #[pyo3(get)]
    pub(crate) percentage_off_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) fixed_amount_off: Option<f64>,
    #[pyo3(get)]
    pub(crate) fixed_amount_off_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) max_discount_amount: Option<f64>,
    #[pyo3(get)]
    pub(crate) max_discount_amount_exact: Option<String>,
    #[pyo3(get)]
    pub(crate) buy_quantity: Option<i32>,
    #[pyo3(get)]
    pub(crate) get_quantity: Option<i32>,
    #[pyo3(get)]
    pub(crate) starts_at: String,
    #[pyo3(get)]
    pub(crate) ends_at: Option<String>,
    #[pyo3(get)]
    pub(crate) total_usage_limit: Option<i32>,
    #[pyo3(get)]
    pub(crate) per_customer_limit: Option<i32>,
    #[pyo3(get)]
    pub(crate) usage_count: i32,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) priority: i32,
    /// Conditions the cart must meet for this promotion to apply.
    #[pyo3(get)]
    pub(crate) conditions: Vec<PromotionCondition>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

/// A condition attached to a promotion.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct PromotionCondition {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) condition_type: String,
    #[pyo3(get)]
    pub(crate) operator: String,
    #[pyo3(get)]
    pub(crate) value: String,
    #[pyo3(get)]
    pub(crate) is_required: bool,
}

impl From<stateset_core::PromotionCondition> for PromotionCondition {
    fn from(c: stateset_core::PromotionCondition) -> Self {
        Self {
            id: c.id.to_string(),
            condition_type: c.condition_type.to_string(),
            operator: c.operator.to_string(),
            value: c.value,
            is_required: c.is_required,
        }
    }
}

/// A condition a cart must meet for a promotion to apply.
///
/// `condition_type` is one of minimum_subtotal, minimum_quantity,
/// product_in_cart, category_in_cart, sku_in_cart, customer_group,
/// first_order, customer_email_domain, shipping_country, shipping_state,
/// payment_method, cart_item_count, customer_id; `operator` one of equals,
/// not_equals, greater_than, greater_than_or_equal, less_than,
/// less_than_or_equal, contains, not_contains, in, not_in. `value` is a
/// decimal, integer, boolean or comma-separated list, as the type requires.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct PromotionConditionInput {
    #[pyo3(get, set)]
    pub(crate) condition_type: String,
    #[pyo3(get, set)]
    pub(crate) operator: String,
    #[pyo3(get, set)]
    pub(crate) value: String,
    #[pyo3(get, set)]
    pub(crate) is_required: bool,
}

#[pymethods]
impl PromotionConditionInput {
    #[new]
    #[pyo3(signature = (condition_type, operator, value, is_required=true))]
    fn new(condition_type: String, operator: String, value: String, is_required: bool) -> Self {
        Self { condition_type, operator, value, is_required }
    }
}

impl PromotionConditionInput {
    fn to_core(&self) -> PyResult<stateset_core::CreatePromotionCondition> {
        Ok(stateset_core::CreatePromotionCondition {
            condition_type: self.condition_type.parse().map_err(|_| {
                PyValueError::new_err(format!(
                    "Unknown promotion condition type '{}'",
                    self.condition_type
                ))
            })?,
            operator: self.operator.parse().map_err(|_| {
                PyValueError::new_err(format!(
                    "Unknown promotion condition operator '{}'",
                    self.operator
                ))
            })?,
            value: self.value.clone(),
            is_required: self.is_required,
        })
    }
}

/// A promotion write refused by the engine's own validation is a bad
/// argument (`ValueError`); anything else is a runtime failure.
fn promotion_write_error(context: &str, error: stateset_core::CommerceError) -> PyErr {
    match error {
        stateset_core::CommerceError::ValidationError(message) => {
            PyValueError::new_err(format!("{context}: {message}"))
        }
        other => PyRuntimeError::new_err(format!("{context}: {other}")),
    }
}

impl TryFrom<stateset_core::Promotion> for Promotion {
    type Error = PyErr;

    fn try_from(p: stateset_core::Promotion) -> PyResult<Self> {
        let percentage_off_exact = p.percentage_off.map(|value| value.to_string());
        let fixed_amount_off_exact = p.fixed_amount_off.map(|value| value.to_string());
        let max_discount_amount_exact = p.max_discount_amount.map(|value| value.to_string());
        Ok(Self {
            id: p.id.to_string(),
            code: p.code,
            name: p.name,
            description: p.description,
            promotion_type: format!("{:?}", p.promotion_type).to_lowercase(),
            trigger: format!("{:?}", p.trigger).to_lowercase(),
            target: format!("{:?}", p.target).to_lowercase(),
            stacking: format!("{:?}", p.stacking).to_lowercase(),
            status: format!("{:?}", p.status).to_lowercase(),
            percentage_off: optional_to_f64_result(p.percentage_off, "promotion percentage off")?,
            percentage_off_exact,
            fixed_amount_off: optional_to_f64_result(
                p.fixed_amount_off,
                "promotion fixed amount off",
            )?,
            fixed_amount_off_exact,
            max_discount_amount: optional_to_f64_result(
                p.max_discount_amount,
                "promotion max discount amount",
            )?,
            max_discount_amount_exact,
            buy_quantity: p.buy_quantity,
            get_quantity: p.get_quantity,
            starts_at: p.starts_at.to_rfc3339(),
            ends_at: p.ends_at.map(|d| d.to_rfc3339()),
            total_usage_limit: p.total_usage_limit,
            per_customer_limit: p.per_customer_limit,
            usage_count: p.usage_count,
            currency: p.currency.to_string(),
            priority: p.priority,
            conditions: p.conditions.into_iter().map(Into::into).collect(),
            created_at: p.created_at.to_rfc3339(),
            updated_at: p.updated_at.to_rfc3339(),
        })
    }
}

/// Coupon code output
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Coupon {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) promotion_id: String,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) usage_limit: Option<i32>,
    #[pyo3(get)]
    pub(crate) per_customer_limit: Option<i32>,
    #[pyo3(get)]
    pub(crate) usage_count: i32,
    #[pyo3(get)]
    pub(crate) starts_at: Option<String>,
    #[pyo3(get)]
    pub(crate) ends_at: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl From<stateset_core::CouponCode> for Coupon {
    fn from(c: stateset_core::CouponCode) -> Self {
        Self {
            id: c.id.to_string(),
            promotion_id: c.promotion_id.to_string(),
            code: c.code,
            status: format!("{:?}", c.status).to_lowercase(),
            usage_limit: c.usage_limit,
            per_customer_limit: c.per_customer_limit,
            usage_count: c.usage_count,
            starts_at: c.starts_at.map(|d| d.to_rfc3339()),
            ends_at: c.ends_at.map(|d| d.to_rfc3339()),
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        }
    }
}

/// Result of applying promotions
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct ApplyPromotionsResult {
    #[pyo3(get)]
    pub(crate) original_subtotal: f64,
    #[pyo3(get)]
    pub(crate) original_subtotal_exact: String,
    #[pyo3(get)]
    pub(crate) total_discount: f64,
    #[pyo3(get)]
    pub(crate) total_discount_exact: String,
    #[pyo3(get)]
    pub(crate) discounted_subtotal: f64,
    #[pyo3(get)]
    pub(crate) discounted_subtotal_exact: String,
    #[pyo3(get)]
    pub(crate) original_shipping: f64,
    #[pyo3(get)]
    pub(crate) shipping_discount: f64,
    #[pyo3(get)]
    pub(crate) shipping_discount_exact: String,
    #[pyo3(get)]
    pub(crate) final_shipping: f64,
    #[pyo3(get)]
    pub(crate) grand_total: f64,
    #[pyo3(get)]
    pub(crate) grand_total_exact: String,
    #[pyo3(get)]
    pub(crate) applied_promotions: Vec<AppliedPromotion>,
    /// Promotions and coupons considered but not applied, with the reason.
    #[pyo3(get)]
    pub(crate) rejected_promotions: Vec<RejectedPromotion>,
}

/// A promotion or coupon that was considered and refused.
///
/// `reason_code` is one of invalid_code, expired, not_yet_active,
/// usage_limit_reached, customer_limit_reached, minimum_not_met,
/// product_not_eligible, customer_not_eligible, not_stackable,
/// already_applied, internal_error, currency_mismatch.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RejectedPromotion {
    #[pyo3(get)]
    pub(crate) promotion_id: Option<String>,
    #[pyo3(get)]
    pub(crate) coupon_code: Option<String>,
    #[pyo3(get)]
    pub(crate) reason: String,
    #[pyo3(get)]
    pub(crate) reason_code: String,
}

impl From<stateset_core::RejectedPromotion> for RejectedPromotion {
    fn from(r: stateset_core::RejectedPromotion) -> Self {
        Self {
            promotion_id: r.promotion_id.map(|id| id.to_string()),
            coupon_code: r.coupon_code,
            reason: r.reason,
            reason_code: serde_json::to_value(r.reason_code)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| format!("{:?}", r.reason_code)),
        }
    }
}

impl TryFrom<stateset_core::ApplyPromotionsResult> for ApplyPromotionsResult {
    type Error = PyErr;

    fn try_from(r: stateset_core::ApplyPromotionsResult) -> PyResult<Self> {
        let original_subtotal_exact = r.original_subtotal.to_string();
        let total_discount_exact = r.total_discount.to_string();
        let discounted_subtotal_exact = r.discounted_subtotal.to_string();
        let shipping_discount_exact = r.shipping_discount.to_string();
        let grand_total_exact = r.grand_total.to_string();
        Ok(Self {
            original_subtotal: to_f64_result(r.original_subtotal, "promotion original subtotal")?,
            original_subtotal_exact,
            total_discount: to_f64_result(r.total_discount, "promotion total discount")?,
            total_discount_exact,
            discounted_subtotal: to_f64_result(
                r.discounted_subtotal,
                "promotion discounted subtotal",
            )?,
            discounted_subtotal_exact,
            original_shipping: to_f64_result(r.original_shipping, "promotion original shipping")?,
            shipping_discount: to_f64_result(r.shipping_discount, "promotion shipping discount")?,
            shipping_discount_exact,
            final_shipping: to_f64_result(r.final_shipping, "promotion final shipping")?,
            grand_total: to_f64_result(r.grand_total, "promotion grand total")?,
            grand_total_exact,
            applied_promotions: convert_outputs(r.applied_promotions)?,
            rejected_promotions: r.rejected_promotions.into_iter().map(Into::into).collect(),
        })
    }
}

/// An applied promotion
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct AppliedPromotion {
    #[pyo3(get)]
    pub(crate) promotion_id: String,
    #[pyo3(get)]
    pub(crate) promotion_name: String,
    #[pyo3(get)]
    pub(crate) coupon_code: Option<String>,
    #[pyo3(get)]
    pub(crate) discount_amount: f64,
    #[pyo3(get)]
    pub(crate) discount_amount_exact: String,
    #[pyo3(get)]
    pub(crate) discount_type: String,
}

impl TryFrom<stateset_core::AppliedPromotion> for AppliedPromotion {
    type Error = PyErr;

    fn try_from(a: stateset_core::AppliedPromotion) -> PyResult<Self> {
        let discount_amount_exact = a.discount_amount.to_string();
        Ok(Self {
            promotion_id: a.promotion_id.to_string(),
            promotion_name: a.promotion_name,
            coupon_code: a.coupon_code,
            discount_amount: to_f64_result(a.discount_amount, "applied promotion discount amount")?,
            discount_amount_exact,
            discount_type: format!("{:?}", a.discount_type).to_lowercase(),
        })
    }
}

/// Promotion usage record
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct PromotionUsage {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) promotion_id: String,
    #[pyo3(get)]
    pub(crate) coupon_id: Option<String>,
    #[pyo3(get)]
    pub(crate) customer_id: Option<String>,
    #[pyo3(get)]
    pub(crate) order_id: Option<String>,
    #[pyo3(get)]
    pub(crate) cart_id: Option<String>,
    #[pyo3(get)]
    pub(crate) discount_amount: f64,
    #[pyo3(get)]
    pub(crate) discount_amount_exact: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) used_at: String,
}

impl TryFrom<stateset_core::PromotionUsage> for PromotionUsage {
    type Error = PyErr;

    fn try_from(u: stateset_core::PromotionUsage) -> PyResult<Self> {
        let discount_amount_exact = u.discount_amount.to_string();
        Ok(Self {
            id: u.id.to_string(),
            promotion_id: u.promotion_id.to_string(),
            coupon_id: u.coupon_id.map(|id| id.to_string()),
            customer_id: u.customer_id.map(|id| id.to_string()),
            order_id: u.order_id.map(|id| id.to_string()),
            cart_id: u.cart_id.map(|id| id.to_string()),
            discount_amount: to_f64_result(u.discount_amount, "promotion usage discount amount")?,
            discount_amount_exact,
            currency: u.currency.to_string(),
            used_at: u.used_at.to_rfc3339(),
        })
    }
}

// ============================================================================
// Promotions API
// ============================================================================

fn parse_promotion_type(s: &str) -> PyResult<stateset_core::PromotionType> {
    match s.to_lowercase().as_str() {
        "percentage_off" => Ok(stateset_core::PromotionType::PercentageOff),
        "fixed_amount_off" => Ok(stateset_core::PromotionType::FixedAmountOff),
        "buy_x_get_y" | "bogo" => Ok(stateset_core::PromotionType::BuyXGetY),
        "free_shipping" => Ok(stateset_core::PromotionType::FreeShipping),
        "tiered_discount" => Ok(stateset_core::PromotionType::TieredDiscount),
        "bundle_discount" => Ok(stateset_core::PromotionType::BundleDiscount),
        "first_order_discount" => Ok(stateset_core::PromotionType::FirstOrderDiscount),
        other => Err(unknown_variant(
            "promotion_type",
            other,
            &[
                "percentage_off",
                "fixed_amount_off",
                "buy_x_get_y",
                "bogo",
                "free_shipping",
                "tiered_discount",
                "bundle_discount",
                "first_order_discount",
            ],
        )),
    }
}

fn parse_promotion_trigger(s: &str) -> PyResult<stateset_core::PromotionTrigger> {
    match s.to_lowercase().as_str() {
        "automatic" => Ok(stateset_core::PromotionTrigger::Automatic),
        "coupon_code" => Ok(stateset_core::PromotionTrigger::CouponCode),
        "both" => Ok(stateset_core::PromotionTrigger::Both),
        other => Err(unknown_variant("trigger", other, &["automatic", "coupon_code", "both"])),
    }
}

fn parse_promotion_target(s: &str) -> PyResult<stateset_core::PromotionTarget> {
    match s.to_lowercase().as_str() {
        "order" => Ok(stateset_core::PromotionTarget::Order),
        "product" => Ok(stateset_core::PromotionTarget::Product),
        "category" => Ok(stateset_core::PromotionTarget::Category),
        "shipping" => Ok(stateset_core::PromotionTarget::Shipping),
        "line_item" => Ok(stateset_core::PromotionTarget::LineItem),
        other => Err(unknown_variant(
            "target",
            other,
            &["order", "product", "category", "shipping", "line_item"],
        )),
    }
}

fn parse_stacking_behavior(s: &str) -> PyResult<stateset_core::StackingBehavior> {
    match s.to_lowercase().as_str() {
        "stackable" => Ok(stateset_core::StackingBehavior::Stackable),
        "exclusive" => Ok(stateset_core::StackingBehavior::Exclusive),
        "selective_stack" => Ok(stateset_core::StackingBehavior::SelectiveStack),
        other => {
            Err(unknown_variant("stacking", other, &["stackable", "exclusive", "selective_stack"]))
        }
    }
}

fn parse_promotion_status(s: &str) -> PyResult<stateset_core::PromotionStatus> {
    match s.to_lowercase().as_str() {
        "draft" => Ok(stateset_core::PromotionStatus::Draft),
        "scheduled" => Ok(stateset_core::PromotionStatus::Scheduled),
        "active" => Ok(stateset_core::PromotionStatus::Active),
        "paused" => Ok(stateset_core::PromotionStatus::Paused),
        "expired" => Ok(stateset_core::PromotionStatus::Expired),
        "exhausted" => Ok(stateset_core::PromotionStatus::Exhausted),
        "archived" => Ok(stateset_core::PromotionStatus::Archived),
        other => Err(unknown_variant(
            "status",
            other,
            &["draft", "scheduled", "active", "paused", "expired", "exhausted", "archived"],
        )),
    }
}

fn parse_coupon_status(s: &str) -> PyResult<stateset_core::CouponStatus> {
    match s.to_lowercase().as_str() {
        "active" => Ok(stateset_core::CouponStatus::Active),
        "disabled" => Ok(stateset_core::CouponStatus::Disabled),
        "exhausted" => Ok(stateset_core::CouponStatus::Exhausted),
        "expired" => Ok(stateset_core::CouponStatus::Expired),
        other => {
            Err(unknown_variant("status", other, &["active", "disabled", "exhausted", "expired"]))
        }
    }
}

/// Promotions API for managing discounts and coupon codes
#[pyclass]
pub struct PromotionsApi {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl PromotionsApi {
    /// Create a new promotion.
    #[pyo3(signature = (name, promotion_type=None, trigger=None, target=None, stacking=None,
                        percentage_off=None, fixed_amount_off=None, max_discount_amount=None,
                        buy_quantity=None, get_quantity=None, starts_at=None, ends_at=None,
                        total_usage_limit=None, per_customer_limit=None, currency=None, priority=None,
                        conditions=None, applicable_product_ids=None, applicable_category_ids=None,
                        applicable_skus=None, excluded_product_ids=None, excluded_category_ids=None,
                        eligible_customer_ids=None))]
    fn create(
        &self,
        name: String,
        promotion_type: Option<String>,
        trigger: Option<String>,
        target: Option<String>,
        stacking: Option<String>,
        percentage_off: Option<f64>,
        fixed_amount_off: Option<f64>,
        max_discount_amount: Option<f64>,
        buy_quantity: Option<i32>,
        get_quantity: Option<i32>,
        starts_at: Option<String>,
        ends_at: Option<String>,
        total_usage_limit: Option<i32>,
        per_customer_limit: Option<i32>,
        currency: Option<String>,
        priority: Option<i32>,
        conditions: Option<Vec<PromotionConditionInput>>,
        applicable_product_ids: Option<Vec<String>>,
        applicable_category_ids: Option<Vec<String>>,
        applicable_skus: Option<Vec<String>>,
        excluded_product_ids: Option<Vec<String>>,
        excluded_category_ids: Option<Vec<String>>,
        eligible_customer_ids: Option<Vec<String>>,
    ) -> PyResult<Promotion> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let percentage_off = optional_decimal_from_f64(percentage_off, "percentage_off")?;
        let fixed_amount_off = optional_decimal_from_f64(fixed_amount_off, "fixed_amount_off")?;
        let max_discount_amount =
            optional_decimal_from_f64(max_discount_amount, "max_discount_amount")?;

        let create = stateset_core::CreatePromotion {
            code: None,
            name,
            description: None,
            internal_notes: None,
            promotion_type: promotion_type
                .as_deref()
                .map(parse_promotion_type)
                .transpose()?
                .unwrap_or_default(),
            trigger: trigger
                .as_deref()
                .map(parse_promotion_trigger)
                .transpose()?
                .unwrap_or_default(),
            target: target.as_deref().map(parse_promotion_target).transpose()?.unwrap_or_default(),
            stacking: stacking
                .as_deref()
                .map(parse_stacking_behavior)
                .transpose()?
                .unwrap_or_default(),
            percentage_off,
            fixed_amount_off,
            max_discount_amount,
            buy_quantity,
            get_quantity,
            get_discount_percent: None,
            tiers: None,
            bundle_product_ids: None,
            bundle_discount: None,
            starts_at: parse_optional_datetime(starts_at.as_deref(), "starts_at")?,
            ends_at: parse_optional_datetime(ends_at.as_deref(), "ends_at")?,
            total_usage_limit,
            per_customer_limit,
            conditions: conditions
                .map(|conditions| {
                    conditions.iter().map(PromotionConditionInput::to_core).collect::<PyResult<_>>()
                })
                .transpose()?,
            applicable_product_ids: ids_of(applicable_product_ids, "applicable_product_ids")?,
            applicable_category_ids: ids_of(applicable_category_ids, "applicable_category_ids")?,
            applicable_skus,
            excluded_product_ids: ids_of(excluded_product_ids, "excluded_product_ids")?,
            excluded_category_ids: ids_of(excluded_category_ids, "excluded_category_ids")?,
            eligible_customer_ids: ids_of(eligible_customer_ids, "eligible_customer_ids")?,
            eligible_customer_groups: None,
            currency: parse_optional_currency(currency.as_deref(), "currency")?,
            priority,
            metadata: None,
        };

        let promo = commerce
            .promotions()
            .create(create)
            .map_err(|e| promotion_write_error("Failed to create promotion", e))?;

        convert_output(promo)
    }

    /// Add a condition to an existing promotion.
    ///
    /// The condition is validated (its value must parse for its type and its
    /// operator must apply to it) and then stored, so it takes part in every
    /// later evaluation. A malformed condition raises `ValueError`.
    fn add_condition(
        &self,
        promotion_id: String,
        condition: PromotionConditionInput,
    ) -> PyResult<Promotion> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let promotion_id = parse_uuid_str(&promotion_id, "promotion_id")?;
        let promo = commerce
            .promotions()
            .add_condition(promotion_id.into(), condition.to_core()?)
            .map_err(|e| promotion_write_error("Failed to add promotion condition", e))?;

        convert_output(promo)
    }

    /// Get a promotion by ID.
    fn get(&self, id: String) -> PyResult<Option<Promotion>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let promo = commerce
            .promotions()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get promotion: {}", e)))?;

        convert_optional_output(promo)
    }

    /// Get a promotion by its internal code.
    fn get_by_code(&self, code: String) -> PyResult<Option<Promotion>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let promo = commerce
            .promotions()
            .get_by_code(&code)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get promotion: {}", e)))?;

        convert_optional_output(promo)
    }

    /// List promotions with optional filtering.
    #[pyo3(signature = (status=None, promotion_type=None, is_active=None, limit=None, offset=None))]
    fn list(
        &self,
        status: Option<String>,
        promotion_type: Option<String>,
        is_active: Option<bool>,
        limit: Option<i32>,
        offset: Option<i32>,
    ) -> PyResult<Vec<Promotion>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let filter = stateset_core::PromotionFilter {
            status: status.as_deref().map(parse_promotion_status).transpose()?,
            promotion_type: promotion_type.as_deref().map(parse_promotion_type).transpose()?,
            trigger: None,
            is_active,
            search: None,
            limit: limit.map(|v| v as u32),
            offset: offset.map(|v| v as u32),
        };

        let promos = commerce
            .promotions()
            .list(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list promotions: {}", e)))?;

        convert_outputs(promos)
    }

    /// Activate a promotion.
    fn activate(&self, id: String) -> PyResult<Promotion> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let promo = commerce
            .promotions()
            .activate(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to activate promotion: {}", e)))?;

        convert_output(promo)
    }

    /// Deactivate (pause) a promotion.
    fn deactivate(&self, id: String) -> PyResult<Promotion> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let promo = commerce.promotions().deactivate(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to deactivate promotion: {}", e))
        })?;

        convert_output(promo)
    }

    /// Delete a promotion.
    fn delete(&self, id: String) -> PyResult<()> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        commerce
            .promotions()
            .delete(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to delete promotion: {}", e)))?;

        Ok(())
    }

    /// Get all active promotions.
    fn get_active(&self) -> PyResult<Vec<Promotion>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let promos = commerce.promotions().get_active().map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get active promotions: {}", e))
        })?;

        convert_outputs(promos)
    }

    /// Update a promotion.
    #[pyo3(signature = (
        id,
        name=None,
        description=None,
        internal_notes=None,
        status=None,
        percentage_off=None,
        fixed_amount_off=None,
        max_discount_amount=None,
        starts_at=None,
        ends_at=None,
        total_usage_limit=None,
        per_customer_limit=None,
        priority=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        internal_notes: Option<String>,
        status: Option<String>,
        percentage_off: Option<f64>,
        fixed_amount_off: Option<f64>,
        max_discount_amount: Option<f64>,
        starts_at: Option<String>,
        ends_at: Option<String>,
        total_usage_limit: Option<i32>,
        per_customer_limit: Option<i32>,
        priority: Option<i32>,
    ) -> PyResult<Promotion> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let promo = commerce
            .promotions()
            .update(
                uuid.into(),
                stateset_core::UpdatePromotion {
                    name,
                    description,
                    internal_notes,
                    status: status.as_deref().map(parse_promotion_status).transpose()?,
                    percentage_off: optional_decimal_from_f64(percentage_off, "percentage_off")?,
                    fixed_amount_off: optional_decimal_from_f64(
                        fixed_amount_off,
                        "fixed_amount_off",
                    )?,
                    max_discount_amount: optional_decimal_from_f64(
                        max_discount_amount,
                        "max_discount_amount",
                    )?,
                    starts_at: parse_optional_datetime(starts_at.as_deref(), "starts_at")?,
                    ends_at: parse_optional_datetime(ends_at.as_deref(), "ends_at")?,
                    total_usage_limit,
                    per_customer_limit,
                    priority,
                    metadata: None,
                },
            )
            .map_err(|e| promotion_write_error("Failed to update promotion", e))?;

        convert_output(promo)
    }

    /// Check whether a promotion is currently valid and active.
    fn is_valid(&self, id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        commerce
            .promotions()
            .is_valid(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to validate promotion: {}", e)))
    }

    // ========================================================================
    // Coupon Codes
    // ========================================================================

    /// Create a coupon code for a promotion.
    #[pyo3(signature = (promotion_id, code, usage_limit=None, per_customer_limit=None, starts_at=None, ends_at=None))]
    fn create_coupon(
        &self,
        promotion_id: String,
        code: String,
        usage_limit: Option<i32>,
        per_customer_limit: Option<i32>,
        starts_at: Option<String>,
        ends_at: Option<String>,
    ) -> PyResult<Coupon> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let promo_uuid =
            promotion_id.parse().map_err(|_| PyValueError::new_err("Invalid promotion UUID"))?;

        let create = stateset_core::CreateCouponCode {
            promotion_id: promo_uuid,
            code,
            usage_limit,
            per_customer_limit,
            starts_at: parse_optional_datetime(starts_at.as_deref(), "starts_at")?,
            ends_at: parse_optional_datetime(ends_at.as_deref(), "ends_at")?,
            metadata: None,
        };

        let coupon = commerce
            .promotions()
            .create_coupon(create)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create coupon: {}", e)))?;

        Ok(coupon.into())
    }

    /// Get a coupon by ID.
    fn get_coupon(&self, id: String) -> PyResult<Option<Coupon>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let coupon = commerce
            .promotions()
            .get_coupon(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get coupon: {}", e)))?;

        Ok(coupon.map(|c| c.into()))
    }

    /// Get a coupon by its code.
    fn get_coupon_by_code(&self, code: String) -> PyResult<Option<Coupon>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let coupon = commerce
            .promotions()
            .get_coupon_by_code(&code)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get coupon: {}", e)))?;

        Ok(coupon.map(|c| c.into()))
    }

    /// List coupons with optional filtering.
    #[pyo3(signature = (promotion_id=None, status=None, limit=None, offset=None))]
    fn list_coupons(
        &self,
        promotion_id: Option<String>,
        status: Option<String>,
        limit: Option<i32>,
        offset: Option<i32>,
    ) -> PyResult<Vec<Coupon>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let filter = stateset_core::CouponFilter {
            promotion_id: parse_optional_uuid(promotion_id.as_deref(), "promotion_id")?
                .map(Into::into),
            status: status.as_deref().map(parse_coupon_status).transpose()?,
            search: None,
            limit: limit.map(|v| v as u32),
            offset: offset.map(|v| v as u32),
        };

        let coupons = commerce
            .promotions()
            .list_coupons(filter)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list coupons: {}", e)))?;

        Ok(coupons.into_iter().map(|c| c.into()).collect())
    }

    /// Validate a coupon code.
    fn validate_coupon(&self, code: String) -> PyResult<Option<Coupon>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let coupon = commerce
            .promotions()
            .validate_coupon(&code)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to validate coupon: {}", e)))?;

        Ok(coupon.map(|c| c.into()))
    }

    // ========================================================================
    // Apply Promotions
    // ========================================================================

    /// Apply promotions to cart/order items.
    ///
    /// `line_items` carry what product, SKU and category scoping read;
    /// `customer_id` enables customer-targeted, per-customer-limited and
    /// first-order promotions (first-order status is decided from the
    /// customer's order history); the shipping destination enables
    /// country/state conditions. `currency` defaults to the store's base
    /// currency.
    #[pyo3(signature = (subtotal, coupon_codes=None, shipping_amount=None, currency=None, line_items=None, customer_id=None, cart_id=None, shipping_country=None, shipping_state=None))]
    #[allow(clippy::too_many_arguments)]
    fn apply(
        &self,
        subtotal: f64,
        coupon_codes: Option<Vec<String>>,
        shipping_amount: Option<f64>,
        currency: Option<String>,
        line_items: Option<Vec<PromotionLineItemInput>>,
        customer_id: Option<String>,
        cart_id: Option<String>,
        shipping_country: Option<String>,
        shipping_state: Option<String>,
    ) -> PyResult<ApplyPromotionsResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let shipping_amount = match shipping_amount {
            Some(amount) => decimal_from_f64(amount, "shipping_amount")?,
            None => Decimal::ZERO,
        };
        let currency = match parse_optional_currency(currency.as_deref(), "currency")? {
            Some(currency) => currency,
            None => {
                let base = commerce.currency().base_currency().map_err(|e| {
                    PyRuntimeError::new_err(format!("Failed to get base currency: {}", e))
                })?;
                parse_currency_str(base.code(), "store base")?
            }
        };

        let request = stateset_core::ApplyPromotionsRequest {
            cart_id: parse_optional_uuid(cart_id.as_deref(), "cart_id")?.map(Into::into),
            customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?
                .map(Into::into),
            coupon_codes: coupon_codes.unwrap_or_default(),
            line_items: line_items
                .unwrap_or_default()
                .iter()
                .map(PromotionLineItemInput::to_core)
                .collect::<PyResult<Vec<_>>>()?,
            subtotal: decimal_from_f64(subtotal, "subtotal")?,
            shipping_amount,
            shipping_country,
            shipping_state,
            currency,
            // Settled from the customer's order history by the engine.
            is_first_order: false,
        };

        let result = commerce
            .promotions()
            .apply(request)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to apply promotions: {}", e)))?;

        convert_output(result)
    }

    /// Evaluate a persisted cart's promotions and write the result onto it.
    ///
    /// Prices the cart's lines, its coupon and every automatic promotion,
    /// stores the discount on the cart and its lines, and returns the
    /// evaluation, including what was refused and why.
    fn apply_to_cart(&self, cart_id: String) -> PyResult<ApplyPromotionsResult> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cart_id = parse_uuid_str(&cart_id, "cart_id")?;
        let result = commerce
            .apply_cart_promotions(cart_id)
            .map_err(|e| promotion_write_error("Failed to apply cart promotions", e))?;

        convert_output(result)
    }

    /// Record promotion usage (after order completion).
    #[pyo3(signature = (promotion_id, discount_amount, currency, coupon_id=None, customer_id=None, order_id=None, cart_id=None))]
    fn record_usage(
        &self,
        promotion_id: String,
        discount_amount: f64,
        currency: String,
        coupon_id: Option<String>,
        customer_id: Option<String>,
        order_id: Option<String>,
        cart_id: Option<String>,
    ) -> PyResult<PromotionUsage> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let promo_uuid =
            promotion_id.parse().map_err(|_| PyValueError::new_err("Invalid promotion UUID"))?;

        let usage = commerce
            .promotions()
            .record_usage(
                promo_uuid,
                parse_optional_uuid(coupon_id.as_deref(), "coupon_id")?,
                parse_optional_uuid(customer_id.as_deref(), "customer_id")?.map(Into::into),
                parse_optional_uuid(order_id.as_deref(), "order_id")?.map(Into::into),
                parse_optional_uuid(cart_id.as_deref(), "cart_id")?.map(Into::into),
                decimal_from_f64(discount_amount, "discount_amount")?,
                &currency,
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to record usage: {}", e)))?;

        convert_output(usage)
    }

    /// Read the promotion usage ledger, oldest first. Every given filter
    /// narrows the result.
    #[pyo3(signature = (promotion_id=None, customer_id=None, order_id=None, cart_id=None, coupon_id=None, limit=None, offset=None))]
    #[allow(clippy::too_many_arguments)]
    fn list_usage(
        &self,
        promotion_id: Option<String>,
        customer_id: Option<String>,
        order_id: Option<String>,
        cart_id: Option<String>,
        coupon_id: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<PromotionUsage>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let usage = commerce
            .promotions()
            .list_usage(stateset_core::PromotionUsageFilter {
                promotion_id: parse_optional_uuid(promotion_id.as_deref(), "promotion_id")?
                    .map(Into::into),
                coupon_id: parse_optional_uuid(coupon_id.as_deref(), "coupon_id")?,
                customer_id: parse_optional_uuid(customer_id.as_deref(), "customer_id")?
                    .map(Into::into),
                order_id: parse_optional_uuid(order_id.as_deref(), "order_id")?.map(Into::into),
                cart_id: parse_optional_uuid(cart_id.as_deref(), "cart_id")?.map(Into::into),
                limit,
                offset,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list promotion usage: {}", e))
            })?;
        usage.into_iter().map(PromotionUsage::try_from).collect()
    }
}
