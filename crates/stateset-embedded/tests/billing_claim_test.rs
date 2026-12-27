#![cfg(feature = "sqlite")]

//! Billing-worker claim leases (SQLite backend, sync `Commerce` engine).
//!
//! `get_due_for_billing` is a read-only list: two workers polling at the same
//! instant both saw the same due subscription and both charged the customer
//! before the cycle-uniqueness backstop could stop the second one. Workers
//! now CLAIM a batch first (`claim_due_for_billing`): the claim leases each
//! row inside the write transaction, a live lease hides the row from every
//! other worker, and `create_billing_cycle` refuses a subscription whose live
//! lease belongs to someone else.
//!
//! Covers:
//! - N concurrent workers claiming the same due set receive disjoint batches
//!   and every due subscription is billed exactly once end to end;
//! - an unclaimed caller / another worker cannot bill a leased subscription;
//! - a lease dies on its own after `lease_secs`, so a crashed worker never
//!   wedges billing, and `release_billing_claim` only honours the owner;
//! - a trial subscription joins the due set once its trial ends — not
//!   before — and the first post-trial cycle activates it.

use std::sync::{Arc, Barrier};
use std::thread;

use chrono::{DateTime, Duration, Utc};
use rust_decimal_macros::dec;
use stateset_embedded::{
    BillingCycleFilter, BillingInterval, Commerce, CommerceError, CreateCustomer,
    CreateSubscription, CreateSubscriptionPlan, Subscription, SubscriptionEventType,
    SubscriptionStatus,
};
use uuid::Uuid;

fn commerce() -> Commerce {
    Commerce::new(":memory:").expect("in-memory Commerce")
}

fn plan(commerce: &Commerce, trial_days: i32) -> Uuid {
    let plan = commerce
        .subscriptions()
        .create_plan(CreateSubscriptionPlan {
            name: format!("Plan {}", Uuid::new_v4()),
            billing_interval: BillingInterval::Monthly,
            price: dec!(29.99),
            trial_days: Some(trial_days),
            ..Default::default()
        })
        .expect("create plan");
    commerce.subscriptions().activate_plan(plan.id).expect("activate plan");
    plan.id
}

fn subscribe(commerce: &Commerce, plan_id: Uuid, start: DateTime<Utc>) -> Subscription {
    let customer_id = commerce
        .customers()
        .create(CreateCustomer {
            email: format!("claim-{}@example.com", Uuid::new_v4()),
            first_name: "Claim".into(),
            last_name: "Test".into(),
            ..Default::default()
        })
        .expect("create customer")
        .id;
    commerce
        .subscriptions()
        .subscribe(CreateSubscription {
            customer_id,
            plan_id,
            start_date: Some(start),
            ..Default::default()
        })
        .expect("subscribe")
}

fn reload(commerce: &Commerce, id: stateset_core::SubscriptionId) -> Subscription {
    commerce.subscriptions().get(id).expect("get").expect("exists")
}

#[test]
fn concurrent_workers_claim_disjoint_batches_and_bill_each_subscription_once() {
    let commerce = Arc::new(commerce());
    let plan_id = plan(&commerce, 0);
    let now = Utc::now();
    // Monthly subscriptions started 40 days ago were due 10 days ago.
    let due: Vec<_> =
        (0..9).map(|_| subscribe(&commerce, plan_id, now - Duration::days(40)).id).collect();
    let fresh = subscribe(&commerce, plan_id, now);
    assert_eq!(commerce.subscriptions().get_due_for_billing(now).expect("due").len(), 9);

    // Three workers race for the same due set, each billing what it claims.
    let workers = 3;
    let barrier = Arc::new(Barrier::new(workers));
    let handles: Vec<_> = (0..workers)
        .map(|w| {
            let commerce = Arc::clone(&commerce);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                let worker_id = format!("worker-{w}");
                let subs = commerce.subscriptions();
                barrier.wait();
                let claimed = subs.claim_due_for_billing(4, &worker_id, 300, now).expect("claim");
                let mut billed = Vec::new();
                for sub in claimed {
                    assert_eq!(sub.billing_lease_owner.as_deref(), Some(worker_id.as_str()));
                    let period_end = sub.billing_interval.advance(sub.current_period_end, None);
                    let cycle = subs
                        .create_claimed_billing_cycle(
                            &worker_id,
                            sub.id,
                            sub.billing_cycle_count + 2,
                            sub.current_period_end,
                            period_end,
                        )
                        .expect("lease holder bills");
                    // Paying the cycle finishes the work the lease
                    // protected, so it is released there; an explicit
                    // release afterwards is a harmless no-op.
                    subs.mark_cycle_paid(cycle.id).expect("mark paid");
                    assert!(!subs.release_billing_claim(sub.id, &worker_id).expect("release"));
                    billed.push(sub.id);
                }
                billed
            })
        })
        .collect();

    let mut seen = std::collections::HashSet::new();
    for handle in handles {
        for id in handle.join().expect("worker thread") {
            assert!(due.contains(&id), "billed a subscription that was not due");
            assert!(seen.insert(id), "subscription {id} billed by two workers");
        }
    }
    assert_eq!(seen.len(), 9, "every due subscription billed exactly once");

    for id in &due {
        let sub = reload(&commerce, *id);
        assert_eq!(sub.billing_cycle_count, 1, "{id} advanced by one paid cycle");
        assert!(sub.next_billing_date.is_some_and(|d| d > now), "{id} clock moved forward");
        assert_eq!(sub.billing_lease_owner, None, "{id} lease released");
        let cycles = commerce
            .subscriptions()
            .list_billing_cycles(BillingCycleFilter {
                subscription_id: Some(*id),
                ..Default::default()
            })
            .expect("cycles");
        assert_eq!(cycles.len(), 2, "{id}: initial cycle + exactly one billed cycle");
    }
    assert_eq!(reload(&commerce, fresh.id).billing_cycle_count, 0);
    assert!(commerce.subscriptions().get_due_for_billing(now).expect("due").is_empty());
}

#[test]
fn a_leased_subscription_can_only_be_billed_by_the_lease_holder() {
    let commerce = commerce();
    let plan_id = plan(&commerce, 0);
    let now = Utc::now();
    let sub = subscribe(&commerce, plan_id, now - Duration::days(40));
    let subs = commerce.subscriptions();

    let claimed = subs.claim_due_for_billing(10, "w1", 300, now).expect("claim");
    assert_eq!(claimed.len(), 1);
    assert!(subs.claim_due_for_billing(10, "w2", 300, now).expect("claim").is_empty());
    assert!(subs.get_due_for_billing(now).expect("due").is_empty(), "leased rows are hidden");

    let (start, end) = (sub.current_period_end, sub.current_period_end + Duration::days(30));
    let err = subs.create_billing_cycle(sub.id, 2, start, end).expect_err("unclaimed caller");
    assert!(matches!(err, CommerceError::Conflict(_)), "got {err:?}");
    let err =
        subs.create_claimed_billing_cycle("w2", sub.id, 2, start, end).expect_err("another worker");
    assert!(matches!(err, CommerceError::Conflict(_)), "got {err:?}");
    subs.create_claimed_billing_cycle("w1", sub.id, 2, start, end).expect("lease holder");

    // Only the owner can release; afterwards anyone may bill again.
    assert!(!subs.release_billing_claim(sub.id, "w2").expect("release"));
    assert!(subs.release_billing_claim(sub.id, "w1").expect("release"));
    subs.create_billing_cycle(sub.id, 3, end, end + Duration::days(30)).expect("unleased");
}

/// A settled cycle ENDS the claim. The lease used to be left to expire, so a
/// subscription that had finished billing stayed pinned for the rest of the
/// lease — a retry or a schedule change had to wait the clock out even though
/// no worker was touching it.
#[test]
fn paying_a_cycle_releases_the_lease_immediately() {
    let commerce = commerce();
    let plan_id = plan(&commerce, 0);
    let now = Utc::now();
    let sub = subscribe(&commerce, plan_id, now - Duration::days(40));
    let subs = commerce.subscriptions();

    // A long lease, so nothing here can be explained by expiry.
    let claimed = subs.claim_due_for_billing(10, "w1", 86_400, now).expect("claim");
    assert_eq!(claimed[0].billing_lease_owner.as_deref(), Some("w1"));
    let (start, end) = (sub.current_period_end, sub.current_period_end + Duration::days(30));
    let cycle =
        subs.create_claimed_billing_cycle("w1", sub.id, 2, start, end).expect("lease holder");

    // Still leased while the cycle is unpaid.
    assert!(subs.claim_due_for_billing(10, "w2", 60, now).expect("claim").is_empty());

    subs.mark_cycle_paid(cycle.id).expect("mark paid");
    let after = reload(&commerce, sub.id);
    assert_eq!(after.billing_lease_owner, None, "a settled cycle releases the lease");
    assert_eq!(after.billing_lease_until, None);
    // Releasing again changes nothing (no rows match).
    assert!(!subs.release_billing_claim(sub.id, "w1").expect("release"));

    // And the subscription is immediately claimable again by anyone once its
    // clock next comes due, rather than waiting the old lease out.
    let next_due = after.next_billing_date.expect("clock advanced") + Duration::seconds(1);
    let reclaimed = subs.claim_due_for_billing(10, "w2", 60, next_due).expect("claim");
    assert_eq!(reclaimed.len(), 1, "immediately re-claimable");
    assert_eq!(reclaimed[0].billing_lease_owner.as_deref(), Some("w2"));
}

#[test]
fn a_lease_expires_on_its_own() {
    let commerce = commerce();
    let plan_id = plan(&commerce, 0);
    let now = Utc::now();
    let sub = subscribe(&commerce, plan_id, now - Duration::days(40));
    let subs = commerce.subscriptions();

    let claimed = subs.claim_due_for_billing(10, "crashed-worker", 60, now).expect("claim");
    assert_eq!(claimed[0].billing_lease_until, Some(now + Duration::seconds(60)));
    // Still leased one second before expiry...
    let almost = now + Duration::seconds(59);
    assert!(subs.claim_due_for_billing(10, "w2", 60, almost).expect("claim").is_empty());
    // ...re-claimable once it has died, and billable by the new holder.
    let later = now + Duration::seconds(61);
    assert_eq!(subs.get_due_for_billing(later).expect("due").len(), 1);
    let reclaimed = subs.claim_due_for_billing(10, "w2", 60, later).expect("claim");
    assert_eq!(reclaimed.len(), 1);
    assert_eq!(reclaimed[0].billing_lease_owner.as_deref(), Some("w2"));
    let (start, end) = (sub.current_period_end, sub.current_period_end + Duration::days(30));
    subs.create_claimed_billing_cycle("w2", sub.id, 2, start, end).expect("new holder bills");
}

#[test]
fn trial_subscription_is_due_once_its_trial_ends_and_activates_on_first_cycle() {
    let commerce = commerce();
    let plan_id = plan(&commerce, 7);
    let now = Utc::now();
    let subs = commerce.subscriptions();

    // Trial still running: not due; a cycle billed inside the trial does not
    // activate it.
    let running = subscribe(&commerce, plan_id, now - Duration::days(3));
    assert_eq!(running.status, SubscriptionStatus::Trial);
    let running_end = running.trial_ends_at.expect("trial end");
    assert!(subs.get_due_for_billing(now).expect("due").is_empty());
    subs.create_billing_cycle(running.id, 2, now, running_end).expect("cycle inside the trial");
    assert_eq!(reload(&commerce, running.id).status, SubscriptionStatus::Trial);

    // Trial elapsed: due; claim, bill the first post-trial cycle, activated
    // in the same transaction with an audited event.
    let elapsed = subscribe(&commerce, plan_id, now - Duration::days(8));
    assert_eq!(elapsed.status, SubscriptionStatus::Trial);
    let trial_end = elapsed.trial_ends_at.expect("trial end");
    let due = subs.get_due_for_billing(now).expect("due");
    assert_eq!(due.iter().map(|s| s.id).collect::<Vec<_>>(), vec![elapsed.id]);

    let claimed = subs.claim_due_for_billing(10, "w1", 60, now).expect("claim");
    assert_eq!(claimed.len(), 1);
    let cycle = subs
        .create_claimed_billing_cycle(
            "w1",
            elapsed.id,
            2,
            trial_end,
            BillingInterval::Monthly.advance(trial_end, None),
        )
        .expect("first post-trial cycle");
    assert_eq!(cycle.total, dec!(29.99));
    let activated = reload(&commerce, elapsed.id);
    assert_eq!(activated.status, SubscriptionStatus::Active);
    let events = subs.get_events(elapsed.id).expect("events");
    assert!(events.iter().any(|e| e.event_type == SubscriptionEventType::Activated), "{events:?}");
    subs.mark_cycle_paid(cycle.id).expect("paid");
    // The paid cycle released the lease already.
    assert!(!subs.release_billing_claim(elapsed.id, "w1").expect("release"));
    assert_eq!(reload(&commerce, elapsed.id).billing_lease_owner, None);
    assert!(subs.get_due_for_billing(now).expect("due").is_empty());
}

#[test]
fn wave7_billing_tick_renews_duns_expires_and_applies_plan_changes() {
    use stateset_embedded::{BillingCycleStatus, ChangeSubscriptionPlan, UpdateSubscription};

    let commerce = commerce();
    let subs = commerce.subscriptions();

    let starter = subs
        .create_plan(CreateSubscriptionPlan {
            name: "Starter".into(),
            billing_interval: BillingInterval::Monthly,
            price: dec!(20.00),
            trial_days: Some(0),
            ..Default::default()
        })
        .expect("starter");
    subs.activate_plan(starter.id).expect("activate starter");
    let pro = subs
        .create_plan(CreateSubscriptionPlan {
            name: "Pro".into(),
            billing_interval: BillingInterval::Monthly,
            price: dec!(50.00),
            trial_days: Some(0),
            ..Default::default()
        })
        .expect("pro");
    subs.activate_plan(pro.id).expect("activate pro");
    let enterprise = subs
        .create_plan(CreateSubscriptionPlan {
            name: "Enterprise".into(),
            billing_interval: BillingInterval::Monthly,
            price: dec!(100.00),
            trial_days: Some(0),
            ..Default::default()
        })
        .expect("enterprise");
    subs.activate_plan(enterprise.id).expect("activate enterprise");

    let now = Utc::now();

    // 1. Immediate upgrade mid-period creates an exact-decimal proration cycle without shifting next_billing_date.
    let mid_period = subscribe(&commerce, starter.id, now - Duration::days(15));
    let original_next = mid_period.next_billing_date.expect("next_billing_date");
    let upgraded = subs
        .change_plan(
            mid_period.id,
            ChangeSubscriptionPlan {
                new_plan_id: pro.id,
                prorate: Some(true),
                immediate: Some(true),
            },
        )
        .expect("immediate upgrade");
    assert_eq!(upgraded.plan_id, pro.id);
    assert_eq!(upgraded.price, dec!(50.00));
    assert_eq!(upgraded.pending_plan_id, None);
    assert_eq!(upgraded.next_billing_date, Some(original_next));
    let cycles = subs
        .list_billing_cycles(BillingCycleFilter {
            subscription_id: Some(upgraded.id),
            ..Default::default()
        })
        .expect("cycles");
    let proration = cycles
        .iter()
        .find(|c| c.cycle_number == 2)
        .expect("mid-period upgrade must create a proration billing cycle");
    assert!(
        proration.total > dec!(10.00) && proration.total < dec!(20.00),
        "half-month proration of $30 delta should be ~$15: got {}",
        proration.total
    );

    // 2. Deferred plan change (immediate: false) sets pending_plan_id and applies on renewal tick.
    let renewing = subscribe(&commerce, starter.id, now - Duration::days(40));
    subs.update(
        renewing.id,
        UpdateSubscription { payment_method_id: Some("pm_live_card".into()), ..Default::default() },
    )
    .expect("attach payment method");
    let scheduled = subs
        .change_plan(
            renewing.id,
            ChangeSubscriptionPlan {
                new_plan_id: enterprise.id,
                prorate: Some(false),
                immediate: Some(false),
            },
        )
        .expect("deferred plan change");
    assert_eq!(scheduled.plan_id, starter.id);
    assert_eq!(scheduled.pending_plan_id, Some(enterprise.id));

    // 3. Subscription without payment_method_id enters dunning -> PastDue -> Expired.
    let no_card = subscribe(&commerce, starter.id, now - Duration::days(40));

    let tick1 = subs.run_billing_tick_at("worker-w7", 50, 2, now).expect("tick1");
    assert_eq!(tick1.claimed, 2);
    assert_eq!(tick1.renewed, 1);
    assert_eq!(tick1.plan_changes_applied, 1);
    assert_eq!(tick1.dunning_retried, 1);
    assert_eq!(tick1.expired, 0);

    let renewed_sub = reload(&commerce, renewing.id);
    assert_eq!(renewed_sub.plan_id, enterprise.id);
    assert_eq!(renewed_sub.price, dec!(100.00));
    assert_eq!(renewed_sub.pending_plan_id, None);
    assert_eq!(renewed_sub.billing_cycle_count, 1);
    assert!(
        renewed_sub.next_billing_date.expect("advanced") > scheduled.next_billing_date.unwrap()
    );
    let renewing_cycles = subs
        .list_billing_cycles(BillingCycleFilter {
            subscription_id: Some(renewing.id),
            ..Default::default()
        })
        .expect("renewing cycles");
    assert!(
        renewing_cycles
            .iter()
            .any(|c| c.status == BillingCycleStatus::Paid && c.total == dec!(100.00)),
        "renewal cycle must be charged at the new enterprise plan price: {renewing_cycles:?}"
    );

    let past_due_sub = reload(&commerce, no_card.id);
    assert_eq!(past_due_sub.status, SubscriptionStatus::PastDue);
    assert_eq!(past_due_sub.failed_payment_attempts, 1);
    let retry_at = past_due_sub.next_billing_date.expect("dunning retry scheduled");
    assert!(retry_at > now);

    // Second dunning tick at retry_at hits max_dunning_attempts = 2 -> Expired.
    let tick2 = subs.run_billing_tick_at("worker-w7", 50, 2, retry_at).expect("tick2");
    assert_eq!(tick2.claimed, 1);
    assert_eq!(tick2.expired, 1);
    let expired_sub = reload(&commerce, no_card.id);
    assert_eq!(expired_sub.status, SubscriptionStatus::Expired);
    assert_eq!(expired_sub.failed_payment_attempts, 2);
}
