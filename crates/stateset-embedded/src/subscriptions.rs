//! Subscription management operations
//!
//! Comprehensive subscription system supporting:
//! - Subscription plans with flexible billing intervals
//! - Customer subscriptions with full lifecycle management
//! - Trial periods and promotional pricing
//! - Pause, resume, skip, and cancel functionality
//! - Billing cycle tracking and payment integration
//!
//! # Example
//!
//! ```rust,no_run
//! use stateset_embedded::{Commerce, CreateSubscriptionPlan, CreateSubscription, BillingInterval};
//! use rust_decimal_macros::dec;
//!
//! let commerce = Commerce::new("./store.db")?;
//! # let customer = commerce.customers().get(stateset_embedded::CustomerId::new())?.unwrap();
//!
//! // Create a subscription plan
//! let plan = commerce.subscriptions().create_plan(CreateSubscriptionPlan {
//!     name: "Monthly Coffee Box".into(),
//!     billing_interval: BillingInterval::Monthly,
//!     price: dec!(29.99),
//!     trial_days: Some(14),
//!     ..Default::default()
//! })?;
//!
//! // Activate the plan
//! commerce.subscriptions().activate_plan(plan.id)?;
//!
//! // Subscribe a customer
//! let subscription = commerce.subscriptions().subscribe(CreateSubscription {
//!     customer_id: customer.id,
//!     plan_id: plan.id,
//!     ..Default::default()
//! })?;
//!
//! println!("Subscription #{} created", subscription.subscription_number);
//! # Ok::<(), stateset_embedded::CommerceError>(())
//! ```

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use stateset_core::{
    BillingCycle, BillingCycleFilter, BillingCycleStatus, CancelSubscription,
    ChangeSubscriptionPlan, CreateBillingCycle, CreatePayment, CreateSubscription,
    CreateSubscriptionPlan, CustomerId, PauseSubscription, PaymentMethodType, Result,
    SkipBillingCycle, Subscription, SubscriptionEvent, SubscriptionEventType, SubscriptionFilter,
    SubscriptionId, SubscriptionPlan, SubscriptionPlanFilter, SubscriptionStatus,
    UpdateSubscription, UpdateSubscriptionPlan,
};
use stateset_db::Database;
use stateset_observability::Metrics;
use std::sync::Arc;
use uuid::Uuid;

/// Summary returned by [`Subscriptions::run_billing_tick`] and
/// [`Subscriptions::run_billing_tick_at`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BillingTickSummary {
    /// Number of due subscriptions leased by this tick.
    pub claimed: u64,
    /// Number of subscriptions successfully billed and advanced.
    pub renewed: u64,
    /// Number of subscriptions moved to `past_due` and scheduled for dunning retry.
    pub dunning_retried: u64,
    /// Number of subscriptions expired after exhausting `max_dunning_attempts`.
    pub expired: u64,
    /// Number of deferred `pending_plan_id` changes applied before renewal.
    pub plan_changes_applied: u64,
    /// Number of subscriptions that hit an unexpected storage/payment error.
    pub errors: u64,
}

/// Subscription management interface.
pub struct Subscriptions {
    db: Arc<dyn Database>,
    metrics: Metrics,
}

impl std::fmt::Debug for Subscriptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Subscriptions").finish_non_exhaustive()
    }
}

impl Subscriptions {
    pub(crate) fn new(db: Arc<dyn Database>, metrics: Metrics) -> Self {
        Self { db, metrics }
    }

    // ========================================================================
    // Subscription Plans
    // ========================================================================

    /// Create a new subscription plan.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use stateset_embedded::{Commerce, CreateSubscriptionPlan, BillingInterval};
    /// use rust_decimal_macros::dec;
    ///
    /// let commerce = Commerce::new(":memory:")?;
    ///
    /// let plan = commerce.subscriptions().create_plan(CreateSubscriptionPlan {
    ///     name: "Weekly Meal Kit".into(),
    ///     billing_interval: BillingInterval::Weekly,
    ///     price: dec!(79.99),
    ///     trial_days: Some(7),
    ///     ..Default::default()
    /// })?;
    /// # Ok::<(), stateset_embedded::CommerceError>(())
    /// ```
    pub fn create_plan(&self, input: CreateSubscriptionPlan) -> Result<SubscriptionPlan> {
        self.db.subscriptions().create_plan(input)
    }

    /// Get a subscription plan by ID.
    pub fn get_plan(&self, id: Uuid) -> Result<Option<SubscriptionPlan>> {
        self.db.subscriptions().get_plan(id)
    }

    /// Get a subscription plan by its code.
    pub fn get_plan_by_code(&self, code: &str) -> Result<Option<SubscriptionPlan>> {
        self.db.subscriptions().get_plan_by_code(code)
    }

    /// List subscription plans with optional filtering.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use stateset_embedded::{Commerce, SubscriptionPlanFilter, PlanStatus};
    ///
    /// let commerce = Commerce::new(":memory:")?;
    ///
    /// // List active plans
    /// let plans = commerce.subscriptions().list_plans(SubscriptionPlanFilter {
    ///     status: Some(PlanStatus::Active),
    ///     ..Default::default()
    /// })?;
    /// # Ok::<(), stateset_embedded::CommerceError>(())
    /// ```
    pub fn list_plans(&self, filter: SubscriptionPlanFilter) -> Result<Vec<SubscriptionPlan>> {
        self.db.subscriptions().list_plans(filter)
    }

    /// Update a subscription plan.
    pub fn update_plan(&self, id: Uuid, input: UpdateSubscriptionPlan) -> Result<SubscriptionPlan> {
        self.db.subscriptions().update_plan(id, input)
    }

    /// Activate a subscription plan (make it available for new subscriptions).
    pub fn activate_plan(&self, id: Uuid) -> Result<SubscriptionPlan> {
        self.db.subscriptions().activate_plan(id)
    }

    /// Archive a subscription plan (no new subscriptions, existing ones continue).
    pub fn archive_plan(&self, id: Uuid) -> Result<SubscriptionPlan> {
        self.db.subscriptions().archive_plan(id)
    }

    // ========================================================================
    // Subscriptions
    // ========================================================================

    /// Create a new subscription for a customer.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use stateset_embedded::{Commerce, CreateSubscription, CustomerId};
    /// use uuid::Uuid;
    ///
    /// let commerce = Commerce::new(":memory:")?;
    ///
    /// let subscription = commerce.subscriptions().subscribe(CreateSubscription {
    ///     customer_id: CustomerId::new(),
    ///     plan_id: Uuid::new_v4(),
    ///     payment_method_id: Some("pm_1234".into()),
    ///     ..Default::default()
    /// })?;
    ///
    /// println!("Created subscription #{}", subscription.subscription_number);
    /// # Ok::<(), stateset_embedded::CommerceError>(())
    /// ```
    pub fn subscribe(&self, input: CreateSubscription) -> Result<Subscription> {
        let subscription = self.db.subscriptions().create_subscription(input)?;
        self.metrics.record_subscription_created(&subscription.id.to_string());
        Ok(subscription)
    }

    /// Enroll the owner of a settled order once for this plan. The storefront maps purchased
    /// SKUs to plans. The processor or a new purchase supplies subsequent paid periods.
    pub fn enroll_paid_membership(
        &self,
        payment_id: stateset_core::PaymentId,
        plan_id: Uuid,
    ) -> Result<Subscription> {
        use stateset_core::{CommerceError, OrderStatus, PaymentTransactionStatus};
        let payment = self.db.payments().get(payment_id)?.ok_or(CommerceError::NotFound)?;
        let order_id = payment.order_id.ok_or_else(|| {
            CommerceError::ValidationError("Membership requires an order payment".into())
        })?;
        let order = self.db.orders().get(order_id)?.ok_or(CommerceError::NotFound)?;
        let id = Subscription::purchased_id(order_id, plan_id);
        let enrollment = stateset_core::EnrollPaidMembership { payment_id, plan_id };
        let input = enrollment.enrollment(
            order_id,
            order.customer_id,
            payment.paid_at.unwrap_or(payment.created_at),
        );
        if let Some(existing) = self.get(id)? {
            return enrollment.existing(&input, existing);
        }
        let plan = self.get_plan(plan_id)?.ok_or(CommerceError::NotFound)?;
        if payment.status != PaymentTransactionStatus::Completed
            || payment.customer_id != Some(order.customer_id)
            || payment.amount != order.total_amount
            || payment.currency != order.currency
            || plan.currency != order.currency
            || matches!(
                order.status,
                OrderStatus::Pending | OrderStatus::Cancelled | OrderStatus::Refunded
            )
        {
            return Err(CommerceError::ValidationError(
                "Membership requires a settled order for the same customer and currency".into(),
            ));
        }
        match self.db.subscriptions().insert_paid_membership(order_id, payment_id, input.clone()) {
            Ok(sub) => {
                self.metrics.record_subscription_created(&id.to_string());
                Ok(sub)
            }
            Err(error) => match self.get(id)? {
                Some(winner) => enrollment.existing(&input, winner),
                None => Err(error),
            },
        }
    }

    /// Post a processor-collected renewal to the membership's billing history.
    pub fn record_paid_renewal(
        &self,
        receipt: stateset_core::PaidMembershipRenewal,
    ) -> Result<BillingCycle> {
        self.db.subscriptions().record_paid_renewal(receipt)
    }

    /// Get a subscription by ID.
    pub fn get(&self, id: SubscriptionId) -> Result<Option<Subscription>> {
        self.db.subscriptions().get_subscription(id)
    }

    /// Get a subscription by its number (e.g., "SUB-123456").
    pub fn get_by_number(&self, number: &str) -> Result<Option<Subscription>> {
        self.db.subscriptions().get_subscription_by_number(number)
    }

    /// List subscriptions with optional filtering.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use stateset_embedded::{Commerce, CustomerId, SubscriptionFilter, SubscriptionStatus};
    ///
    /// let commerce = Commerce::new(":memory:")?;
    ///
    /// // List active subscriptions for a customer
    /// let subs = commerce.subscriptions().list(SubscriptionFilter {
    ///     customer_id: Some(CustomerId::new()),
    ///     status: Some(SubscriptionStatus::Active),
    ///     ..Default::default()
    /// })?;
    /// # Ok::<(), stateset_embedded::CommerceError>(())
    /// ```
    pub fn list(&self, filter: SubscriptionFilter) -> Result<Vec<Subscription>> {
        self.db.subscriptions().list_subscriptions(filter)
    }

    /// Update a subscription.
    pub fn update(&self, id: SubscriptionId, input: UpdateSubscription) -> Result<Subscription> {
        self.db.subscriptions().update_subscription(id, input)
    }

    // ========================================================================
    // Subscription Lifecycle
    // ========================================================================

    /// Pause a subscription.
    ///
    /// Pausing stops billing but preserves the subscription. The customer
    /// can resume at any time.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use stateset_embedded::{Commerce, PauseSubscription};
    /// use chrono::{Utc, Duration};
    ///
    /// let commerce = Commerce::new(":memory:")?;
    /// # let subscription_id = stateset_core::SubscriptionId::new();
    ///
    /// // Pause for 30 days
    /// commerce.subscriptions().pause(subscription_id, PauseSubscription {
    ///     resume_at: Some(Utc::now() + Duration::days(30)),
    ///     reason: Some("Customer requested vacation hold".into()),
    /// })?;
    /// # Ok::<(), stateset_embedded::CommerceError>(())
    /// ```
    pub fn pause(&self, id: SubscriptionId, input: PauseSubscription) -> Result<Subscription> {
        self.db.subscriptions().pause_subscription(id, input)
    }

    /// Resume a paused subscription.
    ///
    /// This reactivates billing and creates a new billing period.
    pub fn resume(&self, id: SubscriptionId) -> Result<Subscription> {
        self.db.subscriptions().resume_subscription(id)
    }

    /// Cancel a subscription.
    ///
    /// By default, cancellation takes effect at the end of the current
    /// billing period. Use `immediate: true` to cancel immediately.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use stateset_embedded::{Commerce, CancelSubscription};
    ///
    /// let commerce = Commerce::new(":memory:")?;
    /// # let subscription_id = stateset_core::SubscriptionId::new();
    ///
    /// // Cancel at end of period
    /// commerce.subscriptions().cancel(subscription_id, CancelSubscription {
    ///     reason: Some("Customer found alternative".into()),
    ///     ..Default::default()
    /// })?;
    ///
    /// // Immediate cancellation
    /// commerce.subscriptions().cancel(subscription_id, CancelSubscription {
    ///     immediate: Some(true),
    ///     reason: Some("Refund requested".into()),
    ///     ..Default::default()
    /// })?;
    /// # Ok::<(), stateset_embedded::CommerceError>(())
    /// ```
    pub fn cancel(&self, id: SubscriptionId, input: CancelSubscription) -> Result<Subscription> {
        self.db.subscriptions().cancel_subscription(id, input)
    }

    /// Skip the next billing cycle.
    ///
    /// The subscription remains active, but the next billing date is
    /// pushed forward by one interval.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use stateset_embedded::{Commerce, SkipBillingCycle};
    ///
    /// let commerce = Commerce::new(":memory:")?;
    /// # let subscription_id = stateset_core::SubscriptionId::new();
    ///
    /// commerce.subscriptions().skip_next_cycle(subscription_id, SkipBillingCycle {
    ///     reason: Some("Customer traveling".into()),
    /// })?;
    /// # Ok::<(), stateset_embedded::CommerceError>(())
    /// ```
    pub fn skip_next_cycle(
        &self,
        id: SubscriptionId,
        input: SkipBillingCycle,
    ) -> Result<Subscription> {
        self.db.subscriptions().skip_billing_cycle(id, input)
    }

    /// Change a subscription's plan either immediately (with exact-decimal
    /// proration by default) or scheduled for the next renewal
    /// (`immediate: Some(false)`).
    pub fn change_plan(
        &self,
        id: SubscriptionId,
        input: ChangeSubscriptionPlan,
    ) -> Result<Subscription> {
        self.db.subscriptions().change_plan(id, input)
    }

    /// Claim and process due subscription renewals and dunning retries as of
    /// `Utc::now()`.
    pub fn run_billing_tick(
        &self,
        worker_id: &str,
        limit: u32,
        max_dunning_attempts: i32,
    ) -> Result<BillingTickSummary> {
        self.run_billing_tick_at(worker_id, limit, max_dunning_attempts, Utc::now())
    }

    /// Claim and process due subscription renewals and dunning retries as of
    /// `now` (deterministic entry point for schedulers and tests).
    ///
    /// For each leased subscription:
    /// 1. Applies any deferred `pending_plan_id` switch before pricing the cycle.
    /// 2. Reuses the open due `Scheduled`/`Failed` cycle when present (and still
    ///    at the current price) or creates a new claimed cycle.
    /// 3. Charges `$0` cycles directly or creates + captures a local `Payment`
    ///    when `payment_method_id` is on file, marking the cycle `Paid` (which
    ///    atomically advances the billing period, clears `failed_payment_attempts`,
    ///    recovers `PastDue -> Active`, and releases the lease).
    /// 4. When no payment method is on file, marks the cycle `Failed` and
    ///    executes dunning: retries in `24h * attempts` as `PastDue` up to
    ///    `max_dunning_attempts`, then transitions to `Expired`.
    pub fn run_billing_tick_at(
        &self,
        worker_id: &str,
        limit: u32,
        max_dunning_attempts: i32,
        now: DateTime<Utc>,
    ) -> Result<BillingTickSummary> {
        let claimed = self.db.subscriptions().claim_due_for_billing(limit, worker_id, 300, now)?;
        let mut summary =
            BillingTickSummary { claimed: claimed.len() as u64, ..Default::default() };
        let max_attempts = max_dunning_attempts.max(1);

        for claimed_sub in claimed {
            let sub_id = claimed_sub.id;
            let outcome =
                self.process_claimed_subscription(claimed_sub, worker_id, max_attempts, now);
            let _ = self.db.subscriptions().release_billing_claim(sub_id, worker_id);
            match outcome {
                Ok((applied_plan, state)) => {
                    if applied_plan {
                        summary.plan_changes_applied += 1;
                    }
                    match state {
                        BillingOutcome::Renewed => summary.renewed += 1,
                        BillingOutcome::DunningRetried => summary.dunning_retried += 1,
                        BillingOutcome::Expired => summary.expired += 1,
                    }
                }
                Err(_) => {
                    summary.errors += 1;
                }
            }
        }
        Ok(summary)
    }

    fn process_claimed_subscription(
        &self,
        mut sub: Subscription,
        worker_id: &str,
        max_dunning_attempts: i32,
        now: DateTime<Utc>,
    ) -> Result<(bool, BillingOutcome)> {
        let mut plan_changed = false;
        if let Some(next_plan_id) = sub.pending_plan_id {
            sub = self.db.subscriptions().change_plan(
                sub.id,
                ChangeSubscriptionPlan {
                    new_plan_id: next_plan_id,
                    prorate: Some(false),
                    immediate: Some(true),
                },
            )?;
            plan_changed = true;
        }

        let due_at = sub.next_billing_date.or(sub.trial_ends_at).unwrap_or(sub.current_period_end);
        let (_, _, expected_total) = sub.billing_cycle_amounts();
        let cycles = self.db.subscriptions().list_billing_cycles(BillingCycleFilter {
            subscription_id: Some(sub.id),
            ..Default::default()
        })?;

        // Find an open cycle for the due period (or a failed dunning cycle).
        let open_cycle = cycles.iter().find(|c| {
            (c.status == BillingCycleStatus::Scheduled && c.period_end == due_at)
                || (sub.status == SubscriptionStatus::PastDue
                    && c.status == BillingCycleStatus::Failed)
        });

        let cycle = match open_cycle {
            Some(existing) if !plan_changed || existing.total == expected_total => existing.clone(),
            Some(stale) => {
                if stale.status == BillingCycleStatus::Scheduled {
                    let _ = self
                        .db
                        .subscriptions()
                        .update_billing_cycle_status(stale.id, BillingCycleStatus::Voided);
                }
                let next_cycle_number =
                    cycles.iter().map(|c| c.cycle_number).max().unwrap_or(0) + 1;
                let (period_start, period_end) = if sub.status == SubscriptionStatus::Trial {
                    (due_at, due_at)
                } else {
                    (sub.current_period_start, due_at)
                };
                self.create_claimed_billing_cycle(
                    worker_id,
                    sub.id,
                    next_cycle_number,
                    period_start,
                    period_end,
                )?
            }
            None => {
                let next_cycle_number =
                    cycles.iter().map(|c| c.cycle_number).max().unwrap_or(0) + 1;
                let (period_start, period_end) = if sub.status == SubscriptionStatus::Trial {
                    (due_at, due_at)
                } else {
                    (sub.current_period_start, due_at)
                };
                self.create_claimed_billing_cycle(
                    worker_id,
                    sub.id,
                    next_cycle_number,
                    period_start,
                    period_end,
                )?
            }
        };

        let can_charge = cycle.total.is_zero()
            || sub.payment_method_id.as_deref().is_some_and(|pm| !pm.trim().is_empty());
        if can_charge {
            if cycle.total > Decimal::ZERO {
                let payment = self.db.payments().create(CreatePayment {
                    customer_id: Some(sub.customer_id),
                    payment_method: PaymentMethodType::CreditCard,
                    amount: cycle.total,
                    currency: Some(sub.currency),
                    idempotency_key: Some(format!("sub-cycle-{}", cycle.id)),
                    description: Some(format!(
                        "Subscription {} cycle {}",
                        sub.subscription_number, cycle.cycle_number
                    )),
                    ..Default::default()
                })?;
                if payment.status.is_in_progress() {
                    self.db.payments().capture(payment.id, None)?;
                }
            }
            self.db
                .subscriptions()
                .update_billing_cycle_status(cycle.id, BillingCycleStatus::Paid)?;
            return Ok((plan_changed, BillingOutcome::Renewed));
        }

        // Dunning path: no payment method on file -> fail cycle & schedule retry or expire.
        self.db
            .subscriptions()
            .update_billing_cycle_status(cycle.id, BillingCycleStatus::Failed)?;
        let reloaded = self.db.subscriptions().get_subscription(sub.id)?.unwrap_or(sub);
        let attempts = reloaded.failed_payment_attempts.max(1);
        if attempts >= max_dunning_attempts {
            self.db.subscriptions().update_subscription(
                reloaded.id,
                UpdateSubscription {
                    status: Some(SubscriptionStatus::Expired),
                    ..Default::default()
                },
            )?;
            let _ = self.db.subscriptions().record_event(
                reloaded.id,
                SubscriptionEventType::Expired,
                Some(format!("Subscription expired after {attempts} failed billing attempt(s)")),
            );
            Ok((plan_changed, BillingOutcome::Expired))
        } else {
            let retry_at = now + chrono::Duration::hours(24 * i64::from(attempts));
            self.db.subscriptions().update_subscription(
                reloaded.id,
                UpdateSubscription {
                    status: Some(SubscriptionStatus::PastDue),
                    next_billing_date: Some(retry_at),
                    ..Default::default()
                },
            )?;
            let _ = self.db.subscriptions().record_event(
                reloaded.id,
                SubscriptionEventType::PaymentFailed,
                Some(format!(
                    "Billing attempt {attempts} failed (no payment method on file); retry at {}",
                    retry_at.to_rfc3339()
                )),
            );
            Ok((plan_changed, BillingOutcome::DunningRetried))
        }
    }

    // ========================================================================
    // Billing Cycles
    // ========================================================================

    /// Create a billing cycle for a subscription.
    ///
    /// This is typically called by the billing system when processing
    /// subscription renewals.
    ///
    /// A subscription under another worker's live billing lease (see
    /// [`Self::claim_due_for_billing`]) refuses the cycle with `Conflict`;
    /// a worker that holds the lease must use
    /// [`Self::create_claimed_billing_cycle`].
    pub fn create_billing_cycle(
        &self,
        subscription_id: SubscriptionId,
        cycle_number: i32,
        period_start: DateTime<Utc>,
        period_end: DateTime<Utc>,
    ) -> Result<BillingCycle> {
        self.db.subscriptions().create_billing_cycle(CreateBillingCycle {
            subscription_id,
            cycle_number,
            period_start,
            period_end,
            claimed_by: None,
        })
    }

    /// Create a billing cycle as `worker_id`, the holder of the
    /// subscription's billing lease from [`Self::claim_due_for_billing`].
    pub fn create_claimed_billing_cycle(
        &self,
        worker_id: &str,
        subscription_id: SubscriptionId,
        cycle_number: i32,
        period_start: DateTime<Utc>,
        period_end: DateTime<Utc>,
    ) -> Result<BillingCycle> {
        self.db.subscriptions().create_billing_cycle(CreateBillingCycle {
            subscription_id,
            cycle_number,
            period_start,
            period_end,
            claimed_by: Some(worker_id.to_string()),
        })
    }

    /// Get a billing cycle by ID.
    pub fn get_billing_cycle(&self, id: Uuid) -> Result<Option<BillingCycle>> {
        self.db.subscriptions().get_billing_cycle(id)
    }

    /// List billing cycles with optional filtering.
    pub fn list_billing_cycles(&self, filter: BillingCycleFilter) -> Result<Vec<BillingCycle>> {
        self.db.subscriptions().list_billing_cycles(filter)
    }

    /// Update billing cycle status (mark as paid, failed, etc.).
    pub fn update_billing_cycle_status(
        &self,
        id: Uuid,
        status: BillingCycleStatus,
    ) -> Result<BillingCycle> {
        self.db.subscriptions().update_billing_cycle_status(id, status)
    }

    /// Mark a billing cycle as paid.
    pub fn mark_cycle_paid(&self, id: Uuid) -> Result<BillingCycle> {
        self.db.subscriptions().update_billing_cycle_status(id, BillingCycleStatus::Paid)
    }

    /// Mark a billing cycle as failed.
    pub fn mark_cycle_failed(&self, id: Uuid) -> Result<BillingCycle> {
        self.db.subscriptions().update_billing_cycle_status(id, BillingCycleStatus::Failed)
    }

    // ========================================================================
    // Events
    // ========================================================================

    /// Get subscription events (audit log).
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// use stateset_embedded::Commerce;
    ///
    /// let commerce = Commerce::new(":memory:")?;
    /// # let subscription_id = stateset_core::SubscriptionId::new();
    ///
    /// let events = commerce.subscriptions().get_events(subscription_id)?;
    /// for event in events {
    ///     println!("{}: {}", event.event_type, event.description);
    /// }
    /// # Ok::<(), stateset_embedded::CommerceError>(())
    /// ```
    pub fn get_events(&self, subscription_id: SubscriptionId) -> Result<Vec<SubscriptionEvent>> {
        self.db.subscriptions().get_subscription_events(subscription_id)
    }

    // ========================================================================
    // Convenience Methods
    // ========================================================================

    /// Get all active plans.
    pub fn get_active_plans(&self) -> Result<Vec<SubscriptionPlan>> {
        self.list_plans(SubscriptionPlanFilter {
            status: Some(stateset_core::PlanStatus::Active),
            ..Default::default()
        })
    }

    /// Get all subscriptions for a customer.
    pub fn get_customer_subscriptions(&self, customer_id: CustomerId) -> Result<Vec<Subscription>> {
        self.list(SubscriptionFilter { customer_id: Some(customer_id), ..Default::default() })
    }

    /// Get active subscriptions for a customer.
    pub fn get_active_customer_subscriptions(
        &self,
        customer_id: CustomerId,
    ) -> Result<Vec<Subscription>> {
        self.list(SubscriptionFilter {
            customer_id: Some(customer_id),
            status: Some(stateset_core::SubscriptionStatus::Active),
            ..Default::default()
        })
    }

    /// Check if a subscription is active.
    pub fn is_active(&self, id: SubscriptionId) -> Result<bool> {
        if let Some(sub) = self.get(id)? { Ok(sub.is_active()) } else { Ok(false) }
    }

    /// Check if a subscription is in trial period.
    pub fn is_in_trial(&self, id: SubscriptionId) -> Result<bool> {
        if let Some(sub) = self.get(id)? { Ok(sub.is_in_trial()) } else { Ok(false) }
    }

    /// Get subscriptions due for billing — a READ-ONLY view.
    ///
    /// Returns `Active` subscriptions whose `next_billing_date` is on or
    /// before `before`, plus `Trial` subscriptions whose trial has ended by
    /// then (their `next_billing_date` is the trial end) — billing the first
    /// post-trial cycle is what moves them to `Active`
    /// (see [`Self::create_billing_cycle`] / `mark_cycle_paid`). Subscriptions
    /// under a live billing lease are excluded.
    ///
    /// This never claims anything: two workers polling it see the same rows.
    /// A billing worker must go through [`Self::claim_due_for_billing`]
    /// before charging, so only one of them bills each subscription.
    pub fn get_due_for_billing(&self, before: DateTime<Utc>) -> Result<Vec<Subscription>> {
        self.db.subscriptions().get_due_for_billing(before, None)
    }

    /// Atomically claim up to `limit` subscriptions due at `now` for
    /// `worker_id`, leasing each for `lease_secs` seconds.
    ///
    /// The claim is the concurrency control for billing: the same due set as
    /// [`Self::get_due_for_billing`] is selected and stamped with the lease
    /// in ONE database transaction, so concurrent workers receive disjoint
    /// batches and a subscription is charged by at most one of them. Bill the
    /// batch with [`Self::create_claimed_billing_cycle`] (a cycle created by
    /// anyone else is refused while the lease is live), then
    /// [`Self::release_billing_claim`]; a lease that is never released dies
    /// on its own at `now + lease_secs`, so a crashed worker cannot wedge a
    /// subscription.
    pub fn claim_due_for_billing(
        &self,
        limit: u32,
        worker_id: &str,
        lease_secs: i64,
        now: DateTime<Utc>,
    ) -> Result<Vec<Subscription>> {
        self.db.subscriptions().claim_due_for_billing(limit, worker_id, lease_secs, now)
    }

    /// Release the billing lease `worker_id` holds on `id`. Returns `false`
    /// when there was nothing to release (no lease, or another worker's).
    pub fn release_billing_claim(&self, id: SubscriptionId, worker_id: &str) -> Result<bool> {
        self.db.subscriptions().release_billing_claim(id, worker_id)
    }

    /// Get subscriptions with trials ending soon.
    ///
    /// Returns subscriptions in trial status where trial ends within the
    /// specified number of days.
    pub fn get_trials_ending(&self, within_days: i64) -> Result<Vec<Subscription>> {
        let cutoff = Utc::now() + chrono::Duration::days(within_days);

        let subs = self.list(SubscriptionFilter {
            status: Some(stateset_core::SubscriptionStatus::Trial),
            ..Default::default()
        })?;

        Ok(subs
            .into_iter()
            .filter(|s| {
                if let Some(trial_ends) = s.trial_ends_at { trial_ends <= cutoff } else { false }
            })
            .collect())
    }
}

enum BillingOutcome {
    Renewed,
    DunningRetried,
    Expired,
}
