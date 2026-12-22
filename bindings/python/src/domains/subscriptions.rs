#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

// ============================================================================
// Subscription Types
// ============================================================================

/// Subscription plan data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SubscriptionPlan {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) code: String,
    #[pyo3(get)]
    pub(crate) name: String,
    #[pyo3(get)]
    pub(crate) description: Option<String>,
    #[pyo3(get)]
    pub(crate) billing_interval: String,
    #[pyo3(get)]
    pub(crate) billing_interval_count: i32,
    #[pyo3(get)]
    pub(crate) price: f64,
    #[pyo3(get)]
    pub(crate) price_exact: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) setup_fee: f64,
    #[pyo3(get)]
    pub(crate) setup_fee_exact: String,
    #[pyo3(get)]
    pub(crate) trial_days: i32,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl TryFrom<stateset_core::SubscriptionPlan> for SubscriptionPlan {
    type Error = PyErr;

    fn try_from(p: stateset_core::SubscriptionPlan) -> PyResult<Self> {
        let price_exact = p.price.to_string();
        let setup_fee_exact = p.setup_fee.unwrap_or_default().to_string();
        Ok(Self {
            id: p.id.to_string(),
            code: p.code,
            name: p.name,
            description: p.description,
            billing_interval: p.billing_interval.to_string(),
            billing_interval_count: p.custom_interval_days.unwrap_or(1),
            price: to_f64_result(p.price, "subscription plan price")?,
            price_exact,
            currency: p.currency.to_string(),
            setup_fee: optional_to_f64_result(p.setup_fee, "subscription plan setup fee")?
                .unwrap_or(0.0),
            setup_fee_exact,
            trial_days: p.trial_days,
            status: p.status.to_string(),
            created_at: p.created_at.to_rfc3339(),
            updated_at: p.updated_at.to_rfc3339(),
        })
    }
}

/// Subscription data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct Subscription {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) subscription_number: String,
    #[pyo3(get)]
    pub(crate) customer_id: String,
    #[pyo3(get)]
    pub(crate) plan_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) current_period_start: String,
    #[pyo3(get)]
    pub(crate) current_period_end: String,
    #[pyo3(get)]
    pub(crate) trial_ends_at: Option<String>,
    #[pyo3(get)]
    pub(crate) cancelled_at: Option<String>,
    #[pyo3(get)]
    pub(crate) ends_at: Option<String>,
    #[pyo3(get)]
    pub(crate) price: f64,
    #[pyo3(get)]
    pub(crate) price_exact: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl TryFrom<stateset_core::Subscription> for Subscription {
    type Error = PyErr;

    fn try_from(s: stateset_core::Subscription) -> PyResult<Self> {
        let price_exact = s.price.to_string();
        Ok(Self {
            id: s.id.to_string(),
            subscription_number: s.subscription_number,
            customer_id: s.customer_id.to_string(),
            plan_id: s.plan_id.to_string(),
            status: s.status.to_string(),
            current_period_start: s.current_period_start.to_rfc3339(),
            current_period_end: s.current_period_end.to_rfc3339(),
            trial_ends_at: s.trial_ends_at.map(|d| d.to_rfc3339()),
            cancelled_at: s.cancelled_at.map(|d| d.to_rfc3339()),
            ends_at: s.ends_at.map(|d| d.to_rfc3339()),
            price: to_f64_result(s.price, "subscription price")?,
            price_exact,
            currency: s.currency.to_string(),
            created_at: s.created_at.to_rfc3339(),
            updated_at: s.updated_at.to_rfc3339(),
        })
    }
}

/// Billing cycle data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct BillingCycle {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) cycle_number: i32,
    #[pyo3(get)]
    pub(crate) subscription_id: String,
    #[pyo3(get)]
    pub(crate) status: String,
    #[pyo3(get)]
    pub(crate) period_start: String,
    #[pyo3(get)]
    pub(crate) period_end: String,
    #[pyo3(get)]
    pub(crate) total: f64,
    #[pyo3(get)]
    pub(crate) total_exact: String,
    #[pyo3(get)]
    pub(crate) currency: String,
    #[pyo3(get)]
    pub(crate) payment_id: Option<String>,
    #[pyo3(get)]
    pub(crate) invoice_id: Option<String>,
    #[pyo3(get)]
    pub(crate) created_at: String,
    #[pyo3(get)]
    pub(crate) updated_at: String,
}

impl TryFrom<stateset_core::BillingCycle> for BillingCycle {
    type Error = PyErr;

    fn try_from(c: stateset_core::BillingCycle) -> PyResult<Self> {
        let total_exact = c.total.to_string();
        Ok(Self {
            id: c.id.to_string(),
            cycle_number: c.cycle_number,
            subscription_id: c.subscription_id.to_string(),
            status: c.status.to_string(),
            period_start: c.period_start.to_rfc3339(),
            period_end: c.period_end.to_rfc3339(),
            total: to_f64_result(c.total, "billing cycle total")?,
            total_exact,
            currency: c.currency.to_string(),
            payment_id: c.payment_id,
            invoice_id: c.invoice_id.map(|id| id.to_string()),
            created_at: c.created_at.to_rfc3339(),
            updated_at: c.updated_at.to_rfc3339(),
        })
    }
}

/// Subscription event data.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct SubscriptionEvent {
    #[pyo3(get)]
    pub(crate) id: String,
    #[pyo3(get)]
    pub(crate) subscription_id: String,
    #[pyo3(get)]
    pub(crate) event_type: String,
    #[pyo3(get)]
    pub(crate) description: String,
    #[pyo3(get)]
    pub(crate) created_at: String,
}

impl From<stateset_core::SubscriptionEvent> for SubscriptionEvent {
    fn from(e: stateset_core::SubscriptionEvent) -> Self {
        Self {
            id: e.id.to_string(),
            subscription_id: e.subscription_id.to_string(),
            event_type: e.event_type.to_string(),
            description: e.description,
            created_at: e.created_at.to_rfc3339(),
        }
    }
}

// ============================================================================
// Subscriptions API
// ============================================================================

/// Subscriptions API for subscription management.
#[pyclass]
pub struct Subscriptions {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
}

fn parse_billing_interval(s: &str) -> PyResult<stateset_core::BillingInterval> {
    s.trim()
        .parse::<stateset_core::BillingInterval>()
        .map_err(|_| PyValueError::new_err(format!("Invalid billing interval: {}", s)))
}

#[pymethods]
impl Subscriptions {
    // ========================================================================
    // Subscription Plans
    // ========================================================================

    /// Create a subscription plan.
    #[pyo3(signature = (code, name, price, billing_interval=None, billing_interval_count=None, description=None, currency=None, setup_fee=None, trial_days=None))]
    fn create_plan(
        &self,
        code: String,
        name: String,
        price: f64,
        billing_interval: Option<String>,
        billing_interval_count: Option<i32>,
        description: Option<String>,
        currency: Option<String>,
        setup_fee: Option<f64>,
        trial_days: Option<i32>,
    ) -> PyResult<SubscriptionPlan> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let interval = billing_interval
            .as_deref()
            .map(parse_billing_interval)
            .transpose()?
            .unwrap_or(stateset_core::BillingInterval::Monthly);

        if let Some(count) = billing_interval_count {
            if count <= 0 {
                return Err(PyValueError::new_err("billing_interval_count must be positive"));
            }
            if interval != stateset_core::BillingInterval::Custom && count != 1 {
                return Err(PyValueError::new_err(
                    "billing_interval_count > 1 is only supported when billing_interval='custom'",
                ));
            }
        }
        let custom_interval_days = if interval == stateset_core::BillingInterval::Custom {
            billing_interval_count
        } else {
            None
        };

        let plan = commerce
            .subscriptions()
            .create_plan(stateset_core::CreateSubscriptionPlan {
                code: Some(code),
                name,
                description,
                billing_interval: interval,
                custom_interval_days,
                price: decimal_from_f64(price, "price")?,
                currency: Some(
                    parse_optional_currency(currency.as_deref(), "currency")?
                        .unwrap_or(CurrencyCode::USD),
                ),
                setup_fee: optional_decimal_from_f64(setup_fee, "setup_fee")?,
                trial_days,
                ..Default::default()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to create plan: {}", e)))?;

        convert_output(plan)
    }

    /// Get a subscription plan by ID.
    fn get_plan(&self, id: String) -> PyResult<Option<SubscriptionPlan>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let plan = commerce
            .subscriptions()
            .get_plan(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get plan: {}", e)))?;

        convert_optional_output(plan)
    }

    /// Get a subscription plan by its unique code.
    fn get_plan_by_code(&self, code: String) -> PyResult<Option<SubscriptionPlan>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let plan = commerce
            .subscriptions()
            .get_plan_by_code(&code)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get plan by code: {}", e)))?;

        convert_optional_output(plan)
    }

    /// Update a subscription plan.
    #[pyo3(signature = (
        id,
        name=None,
        description=None,
        status=None,
        price=None,
        setup_fee=None,
        trial_days=None,
        trial_requires_payment_method=None,
        min_cycles=None,
        max_cycles=None,
        discount_percent=None,
        discount_amount=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update_plan(
        &self,
        id: String,
        name: Option<String>,
        description: Option<String>,
        status: Option<String>,
        price: Option<f64>,
        setup_fee: Option<f64>,
        trial_days: Option<i32>,
        trial_requires_payment_method: Option<bool>,
        min_cycles: Option<i32>,
        max_cycles: Option<i32>,
        discount_percent: Option<f64>,
        discount_amount: Option<f64>,
    ) -> PyResult<SubscriptionPlan> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let plan_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "draft" => Ok(stateset_core::PlanStatus::Draft),
                "active" => Ok(stateset_core::PlanStatus::Active),
                "archived" => Ok(stateset_core::PlanStatus::Archived),
                other => Err(unknown_variant("status", other, &["draft", "active", "archived"])),
            })
            .transpose()?;

        let plan = commerce
            .subscriptions()
            .update_plan(
                uuid,
                stateset_core::UpdateSubscriptionPlan {
                    name,
                    description,
                    status: plan_status,
                    price: optional_decimal_from_f64(price, "price")?,
                    setup_fee: optional_decimal_from_f64(setup_fee, "setup_fee")?,
                    trial_days,
                    trial_requires_payment_method,
                    min_cycles,
                    max_cycles,
                    discount_percent: optional_decimal_from_f64(
                        discount_percent,
                        "discount_percent",
                    )?,
                    discount_amount: optional_decimal_from_f64(discount_amount, "discount_amount")?,
                    metadata: None,
                },
            )
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to update plan: {}", e)))?;

        convert_output(plan)
    }

    /// List all subscription plans.
    #[pyo3(signature = (status=None, billing_interval=None, limit=None, offset=None))]
    fn list_plans(
        &self,
        status: Option<String>,
        billing_interval: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<SubscriptionPlan>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let interval = billing_interval.as_deref().map(parse_billing_interval).transpose()?;

        let plan_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "draft" => Ok(stateset_core::PlanStatus::Draft),
                "active" => Ok(stateset_core::PlanStatus::Active),
                "archived" => Ok(stateset_core::PlanStatus::Archived),
                other => Err(unknown_variant("status", other, &["draft", "active", "archived"])),
            })
            .transpose()?;

        let plans = commerce
            .subscriptions()
            .list_plans(stateset_core::SubscriptionPlanFilter {
                status: plan_status,
                billing_interval: interval,
                search: None,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list plans: {}", e)))?;

        convert_outputs(plans)
    }

    /// Activate a subscription plan.
    fn activate_plan(&self, id: String) -> PyResult<SubscriptionPlan> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let plan = commerce
            .subscriptions()
            .activate_plan(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to activate plan: {}", e)))?;

        convert_output(plan)
    }

    /// Archive a subscription plan.
    fn archive_plan(&self, id: String) -> PyResult<SubscriptionPlan> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let plan = commerce
            .subscriptions()
            .archive_plan(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to archive plan: {}", e)))?;

        convert_output(plan)
    }

    // ========================================================================
    // Subscriptions
    // ========================================================================

    /// Subscribe a customer to a plan.
    #[pyo3(signature = (customer_id, plan_id, skip_trial=None, price=None))]
    fn subscribe(
        &self,
        customer_id: String,
        plan_id: String,
        skip_trial: Option<bool>,
        price: Option<f64>,
    ) -> PyResult<Subscription> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let cust_uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let plan_uuid = plan_id.parse().map_err(|_| PyValueError::new_err("Invalid plan UUID"))?;

        let subscription = commerce
            .subscriptions()
            .subscribe(stateset_core::CreateSubscription {
                customer_id: cust_uuid,
                plan_id: plan_uuid,
                skip_trial,
                price: optional_decimal_from_f64(price, "price")?,
                ..Default::default()
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create subscription: {}", e))
            })?;

        convert_output(subscription)
    }

    /// Get a subscription by ID.
    fn get(&self, id: String) -> PyResult<Option<Subscription>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let subscription = commerce
            .subscriptions()
            .get(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get subscription: {}", e)))?;

        convert_optional_output(subscription)
    }

    /// Get a subscription by number.
    fn get_by_number(&self, number: String) -> PyResult<Option<Subscription>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let subscription = commerce
            .subscriptions()
            .get_by_number(&number)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get subscription: {}", e)))?;

        convert_optional_output(subscription)
    }

    /// List subscriptions.
    #[pyo3(signature = (customer_id=None, plan_id=None, status=None, limit=None, offset=None))]
    fn list(
        &self,
        customer_id: Option<String>,
        plan_id: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<Subscription>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let cust_uuid = customer_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let p_uuid = plan_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid plan UUID"))?;

        let sub_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "pending" => Ok(stateset_core::SubscriptionStatus::Pending),
                "trial" | "trialing" => Ok(stateset_core::SubscriptionStatus::Trial),
                "active" => Ok(stateset_core::SubscriptionStatus::Active),
                "paused" => Ok(stateset_core::SubscriptionStatus::Paused),
                "past_due" | "pastdue" => Ok(stateset_core::SubscriptionStatus::PastDue),
                "cancelled" | "canceled" => Ok(stateset_core::SubscriptionStatus::Cancelled),
                "expired" => Ok(stateset_core::SubscriptionStatus::Expired),
                other => Err(unknown_variant(
                    "status",
                    other,
                    &[
                        "pending",
                        "trial",
                        "trialing",
                        "active",
                        "paused",
                        "past_due",
                        "pastdue",
                        "cancelled",
                        "canceled",
                        "expired",
                    ],
                )),
            })
            .transpose()?;

        let subscriptions = commerce
            .subscriptions()
            .list(stateset_core::SubscriptionFilter {
                customer_id: cust_uuid,
                plan_id: p_uuid,
                status: sub_status,
                from_date: None,
                to_date: None,
                search: None,
                limit,
                offset,
            })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to list subscriptions: {}", e)))?;

        convert_outputs(subscriptions)
    }

    /// Pause a subscription.
    #[pyo3(signature = (id, reason=None))]
    fn pause(&self, id: String, reason: Option<String>) -> PyResult<Subscription> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let subscription = commerce
            .subscriptions()
            .pause(uuid.into(), stateset_core::PauseSubscription { reason, resume_at: None })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to pause subscription: {}", e)))?;

        convert_output(subscription)
    }

    /// Resume a paused subscription.
    fn resume(&self, id: String) -> PyResult<Subscription> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let subscription = commerce.subscriptions().resume(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to resume subscription: {}", e))
        })?;

        convert_output(subscription)
    }

    /// Cancel a subscription.
    #[pyo3(signature = (id, immediate=None, reason=None))]
    fn cancel(
        &self,
        id: String,
        immediate: Option<bool>,
        reason: Option<String>,
    ) -> PyResult<Subscription> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let subscription = commerce
            .subscriptions()
            .cancel(
                uuid.into(),
                stateset_core::CancelSubscription {
                    immediate,
                    reason: reason.clone(),
                    feedback: None,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to cancel subscription: {}", e))
            })?;

        convert_output(subscription)
    }

    /// Skip the next billing cycle.
    #[pyo3(signature = (id, reason=None))]
    fn skip_next_cycle(&self, id: String, reason: Option<String>) -> PyResult<Subscription> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let subscription = commerce
            .subscriptions()
            .skip_next_cycle(uuid.into(), stateset_core::SkipBillingCycle { reason })
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to skip billing cycle: {}", e)))?;

        convert_output(subscription)
    }

    /// Update a subscription.
    #[pyo3(signature = (
        id,
        status=None,
        price=None,
        payment_method_id=None,
        next_billing_date=None,
        discount_percent=None,
        discount_amount=None,
        coupon_code=None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn update(
        &self,
        id: String,
        status: Option<String>,
        price: Option<f64>,
        payment_method_id: Option<String>,
        next_billing_date: Option<String>,
        discount_percent: Option<f64>,
        discount_amount: Option<f64>,
        coupon_code: Option<String>,
    ) -> PyResult<Subscription> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        let parsed_status = status
            .as_deref()
            .map(|s| {
                s.parse::<stateset_core::SubscriptionStatus>()
                    .map_err(|_| PyValueError::new_err(format!("Invalid subscription status: {s}")))
            })
            .transpose()?;

        let subscription = commerce
            .subscriptions()
            .update(
                uuid.into(),
                stateset_core::UpdateSubscription {
                    status: parsed_status,
                    price: optional_decimal_from_f64(price, "price")?,
                    payment_method_id,
                    shipping_address: None,
                    billing_address: None,
                    next_billing_date: parse_optional_datetime(
                        next_billing_date.as_deref(),
                        "next_billing_date",
                    )?,
                    discount_percent: optional_decimal_from_f64(
                        discount_percent,
                        "discount_percent",
                    )?,
                    discount_amount: optional_decimal_from_f64(discount_amount, "discount_amount")?,
                    coupon_code,
                    metadata: None,
                },
            )
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update subscription: {}", e))
            })?;

        convert_output(subscription)
    }

    // ========================================================================
    // Billing Cycles
    // ========================================================================

    /// List billing cycles.
    #[pyo3(signature = (subscription_id=None, status=None, limit=None, offset=None))]
    fn list_billing_cycles(
        &self,
        subscription_id: Option<String>,
        status: Option<String>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> PyResult<Vec<BillingCycle>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let sub_uuid = subscription_id
            .map(|id| id.parse())
            .transpose()
            .map_err(|_| PyValueError::new_err("Invalid subscription UUID"))?;

        let cycle_status = status
            .as_deref()
            .map(|s| match s.to_lowercase().as_str() {
                "scheduled" | "pending" => Ok(stateset_core::BillingCycleStatus::Scheduled),
                "processing" => Ok(stateset_core::BillingCycleStatus::Processing),
                "paid" => Ok(stateset_core::BillingCycleStatus::Paid),
                "failed" => Ok(stateset_core::BillingCycleStatus::Failed),
                "skipped" => Ok(stateset_core::BillingCycleStatus::Skipped),
                "refunded" => Ok(stateset_core::BillingCycleStatus::Refunded),
                "voided" => Ok(stateset_core::BillingCycleStatus::Voided),
                other => Err(unknown_variant(
                    "status",
                    other,
                    &[
                        "scheduled",
                        "pending",
                        "processing",
                        "paid",
                        "failed",
                        "skipped",
                        "refunded",
                        "voided",
                    ],
                )),
            })
            .transpose()?;

        let cycles = commerce
            .subscriptions()
            .list_billing_cycles(stateset_core::BillingCycleFilter {
                subscription_id: sub_uuid,
                status: cycle_status,
                from_date: None,
                to_date: None,
                limit,
                offset,
            })
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to list billing cycles: {}", e))
            })?;

        convert_outputs(cycles)
    }

    /// Get a billing cycle by ID.
    fn get_billing_cycle(&self, id: String) -> PyResult<Option<BillingCycle>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let cycle = commerce
            .subscriptions()
            .get_billing_cycle(uuid)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get billing cycle: {}", e)))?;

        convert_optional_output(cycle)
    }

    /// Enroll a paid order in a membership plan once, with externally managed renewals.
    fn enroll_paid_membership(
        &self,
        payment_id: String,
        plan_id: String,
    ) -> PyResult<Subscription> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let payment =
            payment_id.parse().map_err(|_| PyValueError::new_err("Invalid payment UUID"))?;
        let plan = plan_id.parse().map_err(|_| PyValueError::new_err("Invalid plan UUID"))?;
        let subscription = commerce
            .subscriptions()
            .enroll_paid_membership(payment, plan)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to enroll membership: {}", e)))?;
        convert_output(subscription)
    }

    /// Record a processor-collected renewal payment on an externally billed membership.
    fn record_paid_renewal(
        &self,
        subscription_id: String,
        payment_id: String,
        invoice_key: String,
        period_start: String,
        period_end: String,
        tax: String,
    ) -> PyResult<BillingCycle> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let receipt = stateset_core::PaidMembershipRenewal {
            subscription_id: subscription_id
                .parse()
                .map_err(|_| PyValueError::new_err("Invalid subscription UUID"))?,
            payment_id: payment_id
                .parse()
                .map_err(|_| PyValueError::new_err("Invalid payment UUID"))?,
            invoice_key,
            period_start: period_start
                .parse()
                .map_err(|_| PyValueError::new_err("Invalid period_start timestamp"))?,
            period_end: period_end
                .parse()
                .map_err(|_| PyValueError::new_err("Invalid period_end timestamp"))?,
            tax: parse_decimal_py(&tax, "tax")?,
        };
        let cycle = commerce
            .subscriptions()
            .record_paid_renewal(receipt)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to record renewal: {}", e)))?;
        convert_output(cycle)
    }

    /// Record settlement for a billing cycle after the provider confirms payment.
    fn mark_cycle_paid(&self, id: String) -> PyResult<BillingCycle> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid billing cycle UUID"))?;
        let cycle = commerce.subscriptions().mark_cycle_paid(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to settle billing cycle: {}", e))
        })?;
        convert_output(cycle)
    }

    // ========================================================================
    // Events
    // ========================================================================

    /// Get events for a subscription.
    fn get_events(&self, subscription_id: String) -> PyResult<Vec<SubscriptionEvent>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;

        let uuid: uuid::Uuid =
            subscription_id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;

        let events = commerce
            .subscriptions()
            .get_events(uuid.into())
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get events: {}", e)))?;

        Ok(events.into_iter().map(|e| e.into()).collect())
    }

    /// List all active subscription plans.
    fn get_active_plans(&self) -> PyResult<Vec<SubscriptionPlan>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let plans = commerce
            .subscriptions()
            .get_active_plans()
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get active plans: {}", e)))?;
        convert_outputs(plans)
    }

    /// List all subscriptions belonging to a customer.
    fn get_customer_subscriptions(&self, customer_id: String) -> PyResult<Vec<Subscription>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let subs =
            commerce.subscriptions().get_customer_subscriptions(uuid.into()).map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to get customer subscriptions: {}", e))
            })?;
        convert_outputs(subs)
    }

    /// List only active subscriptions belonging to a customer.
    fn get_active_customer_subscriptions(
        &self,
        customer_id: String,
    ) -> PyResult<Vec<Subscription>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            customer_id.parse().map_err(|_| PyValueError::new_err("Invalid customer UUID"))?;
        let subs = commerce
            .subscriptions()
            .get_active_customer_subscriptions(uuid.into())
            .map_err(|e| {
                PyRuntimeError::new_err(format!(
                    "Failed to get active customer subscriptions: {}",
                    e
                ))
            })?;
        convert_outputs(subs)
    }

    /// Return whether a subscription is currently active.
    fn is_active(&self, id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid subscription UUID"))?;
        commerce.subscriptions().is_active(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to check subscription active state: {}", e))
        })
    }

    /// Return whether a subscription is currently in its trial period.
    fn is_in_trial(&self, id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid subscription UUID"))?;
        commerce.subscriptions().is_in_trial(uuid.into()).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to check subscription trial state: {}", e))
        })
    }

    /// List subscriptions due for billing before `before` (RFC 3339, defaults to now).
    #[pyo3(signature = (before=None))]
    fn get_due_for_billing(&self, before: Option<String>) -> PyResult<Vec<Subscription>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let cutoff =
            parse_optional_datetime(before.as_deref(), "before")?.unwrap_or_else(chrono::Utc::now);
        let subs = commerce.subscriptions().get_due_for_billing(cutoff).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to get due subscriptions: {}", e))
        })?;
        convert_outputs(subs)
    }

    /// Atomically claim due subscriptions for a billing worker with a lease.
    #[pyo3(signature = (limit, worker_id, lease_secs, now=None))]
    fn claim_due_for_billing(
        &self,
        limit: u32,
        worker_id: String,
        lease_secs: i64,
        now: Option<String>,
    ) -> PyResult<Vec<Subscription>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let at = parse_optional_datetime(now.as_deref(), "now")?.unwrap_or_else(chrono::Utc::now);
        let subs = commerce
            .subscriptions()
            .claim_due_for_billing(limit, &worker_id, lease_secs, at)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to claim due subscriptions: {}", e))
            })?;
        convert_outputs(subs)
    }

    /// Release a worker's billing claim on a subscription.
    fn release_billing_claim(&self, id: String, worker_id: String) -> PyResult<bool> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid subscription UUID"))?;
        commerce
            .subscriptions()
            .release_billing_claim(uuid.into(), &worker_id)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to release billing claim: {}", e)))
    }

    /// List subscriptions whose trial ends within `within_days`.
    fn get_trials_ending(&self, within_days: i64) -> PyResult<Vec<Subscription>> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let subs = commerce
            .subscriptions()
            .get_trials_ending(within_days)
            .map_err(|e| PyRuntimeError::new_err(format!("Failed to get ending trials: {}", e)))?;
        convert_outputs(subs)
    }

    /// Create a billing cycle for a subscription.
    fn create_billing_cycle(
        &self,
        subscription_id: String,
        cycle_number: i32,
        period_start: String,
        period_end: String,
    ) -> PyResult<BillingCycle> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let sub_uuid: uuid::Uuid = subscription_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid subscription UUID"))?;
        let start = parse_datetime_str(&period_start, "period_start")?;
        let end = parse_datetime_str(&period_end, "period_end")?;
        let cycle = commerce
            .subscriptions()
            .create_billing_cycle(sub_uuid.into(), cycle_number, start, end)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create billing cycle: {}", e))
            })?;
        convert_output(cycle)
    }

    /// Create a billing cycle under a worker's active billing claim.
    fn create_claimed_billing_cycle(
        &self,
        worker_id: String,
        subscription_id: String,
        cycle_number: i32,
        period_start: String,
        period_end: String,
    ) -> PyResult<BillingCycle> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let sub_uuid: uuid::Uuid = subscription_id
            .parse()
            .map_err(|_| PyValueError::new_err("Invalid subscription UUID"))?;
        let start = parse_datetime_str(&period_start, "period_start")?;
        let end = parse_datetime_str(&period_end, "period_end")?;
        let cycle = commerce
            .subscriptions()
            .create_claimed_billing_cycle(&worker_id, sub_uuid.into(), cycle_number, start, end)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to create claimed billing cycle: {}", e))
            })?;
        convert_output(cycle)
    }

    /// Update the status of a billing cycle.
    fn update_billing_cycle_status(&self, id: String, status: String) -> PyResult<BillingCycle> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid billing cycle UUID"))?;
        let parsed_status = status.parse::<stateset_core::BillingCycleStatus>().map_err(|_| {
            unknown_variant(
                "status",
                &status,
                &["scheduled", "processing", "paid", "failed", "skipped", "refunded", "voided"],
            )
        })?;
        let cycle = commerce
            .subscriptions()
            .update_billing_cycle_status(uuid, parsed_status)
            .map_err(|e| {
                PyRuntimeError::new_err(format!("Failed to update billing cycle status: {}", e))
            })?;
        convert_output(cycle)
    }

    /// Mark a billing cycle as failed.
    fn mark_cycle_failed(&self, id: String) -> PyResult<BillingCycle> {
        let commerce = self
            .commerce
            .lock()
            .map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid =
            id.parse().map_err(|_| PyValueError::new_err("Invalid billing cycle UUID"))?;
        let cycle = commerce.subscriptions().mark_cycle_failed(uuid).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to mark billing cycle failed: {}", e))
        })?;
        convert_output(cycle)
    }
}
