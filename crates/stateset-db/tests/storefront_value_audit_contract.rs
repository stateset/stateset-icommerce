//! Transactional mutation-evidence contracts for storefront stored value,
//! discounts, and subscriptions (Gift Cards, Store Credits, Promotions &
//! Coupons, Subscriptions & Plans).
//!
//! Verifies that every write path emits PII-free `kernel_outbox` facts
//! (`tier = recorded`) inside the same transaction as the business mutation and
//! rolls back cleanly under both explicit abort errors and silent
//! `RAISE(IGNORE)` trigger suppression.
#![cfg(feature = "sqlite")]

use chrono::{Duration, Utc};
use rust_decimal_macros::dec;
use serde_json::Value;
use stateset_core::{
    AdjustStoreCredit, BillingInterval, CouponStatus, CreateCouponCode, CreateCustomer,
    CreateGiftCard, CreatePromotion, CreateStoreCredit, CreateSubscription, CreateSubscriptionPlan,
    CurrencyCode, CustomerRepository, GiftCardRepository, GiftCardStatus, PlanStatus,
    PromotionStatus, PromotionTarget, PromotionTrigger, PromotionType, StoreCreditReason,
    StoreCreditRepository, UpdateGiftCard, UpdatePromotion, UpdateSubscription,
    UpdateSubscriptionPlan,
};
use stateset_db::SqliteDatabase;

#[derive(Debug)]
struct OutboxFact {
    event_type: String,
    payload: Value,
    tier: String,
    principal_type: Option<String>,
    principal_id: Option<String>,
}

fn load_facts(db: &SqliteDatabase, aggregate_type: &str, aggregate_id: &str) -> Vec<OutboxFact> {
    let conn = db.conn().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT event_type, payload, tier, principal_type, principal_id
             FROM kernel_outbox
             WHERE aggregate_type = ?1 AND aggregate_id = ?2
             ORDER BY created_at, id",
        )
        .unwrap();
    stmt.query_map([aggregate_type, aggregate_id], |row| {
        let payload_raw: String = row.get(1)?;
        Ok(OutboxFact {
            event_type: row.get(0)?,
            payload: serde_json::from_str(&payload_raw).unwrap(),
            tier: row.get(2)?,
            principal_type: row.get(3)?,
            principal_id: row.get(4)?,
        })
    })
    .unwrap()
    .collect::<Result<Vec<_>, _>>()
    .unwrap()
}

fn install_outbox_blocker(db: &SqliteDatabase, event_type: &str, silently: bool) {
    let refusal = if silently { "RAISE(IGNORE)" } else { "RAISE(ABORT, 'outbox unavailable')" };
    db.conn()
        .unwrap()
        .execute_batch(&format!(
            "DROP TRIGGER IF EXISTS block_storefront_fact;
             CREATE TRIGGER block_storefront_fact BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = '{event_type}'
             BEGIN SELECT {refusal}; END;"
        ))
        .unwrap();
}

fn remove_outbox_blocker(db: &SqliteDatabase) {
    db.conn().unwrap().execute_batch("DROP TRIGGER IF EXISTS block_storefront_fact").unwrap();
}

#[test]
fn sqlite_gift_card_and_store_credit_lifecycles_emit_pii_free_facts_and_roll_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "value-owner@example.com".into(),
            first_name: "Ada".into(),
            last_name: "Lovelace".into(),
            ..Default::default()
        })
        .unwrap();

    // 1. Gift Card lifecycle: create, update, charge, refund, disable
    let make_gc = || CreateGiftCard {
        code: Some("SECRET-GC-9999".into()),
        initial_balance: dec!(50.00),
        currency: CurrencyCode::USD,
        recipient_email: Some("private-recipient@example.com".into()),
        sender_name: Some("Secret Sender".into()),
        message: Some("Happy private birthday".into()),
        expires_at: None,
    };

    install_outbox_blocker(&db, "gift_card.created", true);
    assert!(db.gift_cards().create(make_gc()).is_err());
    assert!(db.gift_cards().get_by_code("SECRET-GC-9999").unwrap().is_none());
    remove_outbox_blocker(&db);

    let gc = db.gift_cards().create(make_gc()).unwrap();
    let gc_id = gc.id.to_string();
    let created_facts = load_facts(&db, "gift_card", &gc_id);
    assert_eq!(created_facts.len(), 1);
    assert_eq!(created_facts[0].event_type, "gift_card.created");
    assert_eq!(created_facts[0].tier, "recorded");
    assert!(created_facts[0].principal_type.is_none());
    assert!(created_facts[0].principal_id.is_none());
    let created_json = created_facts[0].payload.to_string();
    assert!(!created_json.contains("SECRET-GC-9999"));
    assert!(!created_json.contains("private-recipient"));
    assert!(!created_json.contains("Secret Sender"));
    assert!(!created_json.contains("birthday"));

    install_outbox_blocker(&db, "gift_card.updated", false);
    assert!(
        db.gift_cards()
            .update(
                gc.id,
                UpdateGiftCard {
                    recipient_email: Some("updated-secret@example.com".into()),
                    ..Default::default()
                },
            )
            .is_err()
    );
    assert_eq!(
        db.gift_cards().get(gc.id).unwrap().unwrap().recipient_email.as_deref(),
        Some("private-recipient@example.com")
    );
    remove_outbox_blocker(&db);

    db.gift_cards()
        .update(
            gc.id,
            UpdateGiftCard {
                recipient_email: Some("updated-secret@example.com".into()),
                ..Default::default()
            },
        )
        .unwrap();

    install_outbox_blocker(&db, "gift_card.charged", true);
    assert!(db.gift_cards().charge(gc.id, dec!(20.00), Some("ord-1".into())).is_err());
    assert_eq!(db.gift_cards().get(gc.id).unwrap().unwrap().current_balance, dec!(50.00));
    remove_outbox_blocker(&db);

    db.gift_cards().charge(gc.id, dec!(20.00), Some("ord-1".into())).unwrap();
    assert_eq!(db.gift_cards().get(gc.id).unwrap().unwrap().current_balance, dec!(30.00));

    install_outbox_blocker(&db, "gift_card.refunded", true);
    assert!(db.gift_cards().refund(gc.id, dec!(5.00), Some("ret-1".into())).is_err());
    assert_eq!(db.gift_cards().get(gc.id).unwrap().unwrap().current_balance, dec!(30.00));
    remove_outbox_blocker(&db);

    db.gift_cards().refund(gc.id, dec!(5.00), Some("ret-1".into())).unwrap();
    assert_eq!(db.gift_cards().get(gc.id).unwrap().unwrap().current_balance, dec!(35.00));

    install_outbox_blocker(&db, "gift_card.disabled", true);
    assert!(db.gift_cards().disable(gc.id).is_err());
    assert_eq!(db.gift_cards().get(gc.id).unwrap().unwrap().status, GiftCardStatus::Active);
    remove_outbox_blocker(&db);

    db.gift_cards().disable(gc.id).unwrap();
    let gc_events: Vec<String> =
        load_facts(&db, "gift_card", &gc_id).into_iter().map(|f| f.event_type).collect();
    assert_eq!(
        gc_events,
        vec![
            "gift_card.created",
            "gift_card.updated",
            "gift_card.charged",
            "gift_card.refunded",
            "gift_card.disabled",
        ]
    );

    // 2. Store Credit lifecycle: create, adjust, apply
    let make_sc = || CreateStoreCredit {
        customer_id: customer.id,
        amount: dec!(40.00),
        currency: CurrencyCode::USD,
        reason: StoreCreditReason::Return,
        reference_id: Some("ret-99".into()),
        note: Some("Confidential customer complaint note".into()),
        expires_at: None,
    };

    install_outbox_blocker(&db, "store_credit.created", true);
    assert!(db.store_credits().create(make_sc()).is_err());
    assert!(db.store_credits().list(Default::default()).unwrap().is_empty());
    remove_outbox_blocker(&db);

    let sc = db.store_credits().create(make_sc()).unwrap();
    let sc_id = sc.id.to_string();
    let sc_created = load_facts(&db, "store_credit", &sc_id);
    assert_eq!(sc_created.len(), 1);
    assert!(!sc_created[0].payload.to_string().contains("Confidential"));

    install_outbox_blocker(&db, "store_credit.adjusted", true);
    assert!(
        db.store_credits()
            .adjust(
                sc.id,
                AdjustStoreCredit {
                    amount: dec!(10.00),
                    note: Some("Private goodwill note".into()),
                    reference_id: None,
                },
            )
            .is_err()
    );
    assert_eq!(db.store_credits().get(sc.id).unwrap().unwrap().current_balance, dec!(40.00));
    remove_outbox_blocker(&db);

    db.store_credits()
        .adjust(
            sc.id,
            AdjustStoreCredit {
                amount: dec!(10.00),
                note: Some("Private goodwill note".into()),
                reference_id: None,
            },
        )
        .unwrap();

    install_outbox_blocker(&db, "store_credit.applied", false);
    assert!(db.store_credits().apply(sc.id, dec!(15.00), Some("ord-2".into())).is_err());
    assert_eq!(db.store_credits().get(sc.id).unwrap().unwrap().current_balance, dec!(50.00));
    remove_outbox_blocker(&db);

    db.store_credits().apply(sc.id, dec!(15.00), Some("ord-2".into())).unwrap();
    let sc_events: Vec<String> =
        load_facts(&db, "store_credit", &sc_id).into_iter().map(|f| f.event_type).collect();
    assert_eq!(
        sc_events,
        vec!["store_credit.created", "store_credit.adjusted", "store_credit.applied"]
    );
}

#[test]
fn sqlite_promotions_and_subscriptions_emit_pii_free_facts_and_roll_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();
    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "sub-promo@example.com".into(),
            first_name: "Grace".into(),
            last_name: "Hopper".into(),
            ..Default::default()
        })
        .unwrap();

    // 1. Promotions & Coupons: create, update, create_coupon, set_coupon_status, record_usage, delete
    let make_promo = || CreatePromotion {
        name: "VIP Autumn Promo".into(),
        internal_notes: Some("Secret margin ceiling 12%".into()),
        promotion_type: PromotionType::PercentageOff,
        trigger: PromotionTrigger::CouponCode,
        target: PromotionTarget::Order,
        percentage_off: Some(dec!(0.10)),
        ..Default::default()
    };

    install_outbox_blocker(&db, "promotion.created", true);
    assert!(db.promotions().create(make_promo()).is_err());
    assert!(db.promotions().list(Default::default()).unwrap().is_empty());
    remove_outbox_blocker(&db);

    let promo = db.promotions().create(make_promo()).unwrap();
    let promo_id = promo.id.to_string();
    let promo_created = load_facts(&db, "promotion", &promo_id);
    assert_eq!(promo_created.len(), 1);
    assert!(!promo_created[0].payload.to_string().contains("margin ceiling"));

    install_outbox_blocker(&db, "promotion.updated", true);
    assert!(
        db.promotions()
            .update(
                promo.id,
                UpdatePromotion { status: Some(PromotionStatus::Active), ..Default::default() }
            )
            .is_err()
    );
    assert_eq!(db.promotions().get(promo.id).unwrap().unwrap().status, PromotionStatus::Draft);
    remove_outbox_blocker(&db);

    db.promotions()
        .update(
            promo.id,
            UpdatePromotion { status: Some(PromotionStatus::Active), ..Default::default() },
        )
        .unwrap();

    let make_coupon = || CreateCouponCode {
        promotion_id: promo.id,
        code: "SECRET-VIP-CODE".into(),
        usage_limit: Some(5),
        per_customer_limit: Some(2),
        starts_at: None,
        ends_at: None,
        metadata: None,
    };

    install_outbox_blocker(&db, "coupon_code.created", true);
    assert!(db.promotions().create_coupon(make_coupon()).is_err());
    assert!(db.promotions().get_coupon_by_code("SECRET-VIP-CODE").unwrap().is_none());
    remove_outbox_blocker(&db);

    let coupon = db.promotions().create_coupon(make_coupon()).unwrap();
    let coupon_id = coupon.id.to_string();
    let coupon_facts = load_facts(&db, "coupon_code", &coupon_id);
    assert_eq!(coupon_facts.len(), 1);
    assert!(!coupon_facts[0].payload.to_string().contains("SECRET-VIP-CODE"));

    install_outbox_blocker(&db, "coupon_code.status_changed", false);
    assert!(db.promotions().set_coupon_status(coupon.id, CouponStatus::Disabled).is_err());
    assert_eq!(
        db.promotions().get_coupon(coupon.id).unwrap().unwrap().status,
        CouponStatus::Active
    );
    remove_outbox_blocker(&db);

    db.promotions().set_coupon_status(coupon.id, CouponStatus::Disabled).unwrap();
    db.promotions().set_coupon_status(coupon.id, CouponStatus::Active).unwrap();

    install_outbox_blocker(&db, "promotion.usage_recorded", true);
    assert!(
        db.promotions()
            .record_usage(
                promo.id,
                Some(coupon.id),
                Some(customer.id),
                None,
                None,
                dec!(5.00),
                "USD"
            )
            .is_err()
    );
    assert_eq!(db.promotions().get(promo.id).unwrap().unwrap().usage_count, 0);
    remove_outbox_blocker(&db);

    db.promotions()
        .record_usage(promo.id, Some(coupon.id), Some(customer.id), None, None, dec!(5.00), "USD")
        .unwrap();
    assert_eq!(db.promotions().get(promo.id).unwrap().unwrap().usage_count, 1);

    install_outbox_blocker(&db, "promotion.deleted", true);
    assert!(db.promotions().delete(promo.id).is_err());
    assert!(db.promotions().get(promo.id).unwrap().is_some());
    remove_outbox_blocker(&db);

    db.promotions().delete(promo.id).unwrap();
    // Repeat delete is a clean no-op and emits no duplicate fact.
    db.promotions().delete(promo.id).unwrap();
    let promo_events: Vec<String> =
        load_facts(&db, "promotion", &promo_id).into_iter().map(|f| f.event_type).collect();
    assert_eq!(
        promo_events,
        vec![
            "promotion.created",
            "promotion.updated",
            "promotion.usage_recorded",
            "promotion.deleted"
        ]
    );

    // 2. Subscriptions & Plans: create_plan, update_plan, update_subscription, claim & release billing
    let make_plan = || CreateSubscriptionPlan {
        name: "Coffee Club".into(),
        billing_interval: BillingInterval::Monthly,
        price: dec!(29.00),
        currency: Some(CurrencyCode::USD),
        ..Default::default()
    };

    let plans_before = db.subscriptions().list_plans(Default::default()).unwrap().len();
    install_outbox_blocker(&db, "subscription_plan.created", true);
    assert!(db.subscriptions().create_plan(make_plan()).is_err());
    assert_eq!(db.subscriptions().list_plans(Default::default()).unwrap().len(), plans_before);
    remove_outbox_blocker(&db);

    let plan = db.subscriptions().create_plan(make_plan()).unwrap();
    let plan_id = plan.id.to_string();

    install_outbox_blocker(&db, "subscription_plan.updated", true);
    assert!(
        db.subscriptions()
            .update_plan(
                plan.id,
                UpdateSubscriptionPlan { status: Some(PlanStatus::Active), ..Default::default() }
            )
            .is_err()
    );
    assert_eq!(db.subscriptions().get_plan(plan.id).unwrap().unwrap().status, PlanStatus::Draft);
    remove_outbox_blocker(&db);

    db.subscriptions()
        .update_plan(
            plan.id,
            UpdateSubscriptionPlan { status: Some(PlanStatus::Active), ..Default::default() },
        )
        .unwrap();
    let plan_events: Vec<String> =
        load_facts(&db, "subscription_plan", &plan_id).into_iter().map(|f| f.event_type).collect();
    assert_eq!(plan_events, vec!["subscription_plan.created", "subscription_plan.updated"]);

    let past = Utc::now() - Duration::hours(1);
    let sub = db
        .subscriptions()
        .create_subscription(CreateSubscription {
            customer_id: customer.id,
            plan_id: plan.id,
            start_date: Some(past - Duration::days(31)),
            skip_trial: Some(true),
            ..Default::default()
        })
        .unwrap();
    let sub_id = sub.id.to_string();

    install_outbox_blocker(&db, "subscription.updated", true);
    assert!(
        db.subscriptions()
            .update_subscription(
                sub.id,
                UpdateSubscription {
                    price: Some(dec!(31.00)),
                    next_billing_date: Some(past),
                    ..Default::default()
                },
            )
            .is_err()
    );
    assert_eq!(db.subscriptions().get_subscription(sub.id).unwrap().unwrap().price, dec!(29.00));
    remove_outbox_blocker(&db);

    db.subscriptions()
        .update_subscription(
            sub.id,
            UpdateSubscription {
                price: Some(dec!(31.00)),
                next_billing_date: Some(past),
                ..Default::default()
            },
        )
        .unwrap();

    install_outbox_blocker(&db, "subscription.billing_claimed", true);
    assert!(db.subscriptions().claim_due_for_billing(10, "worker-a", 300, Utc::now()).is_err());
    assert!(
        db.subscriptions().get_subscription(sub.id).unwrap().unwrap().billing_lease_owner.is_none()
    );
    remove_outbox_blocker(&db);

    let claimed =
        db.subscriptions().claim_due_for_billing(10, "worker-a", 300, Utc::now()).unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].id, sub.id);

    install_outbox_blocker(&db, "subscription.billing_claim_released", true);
    assert!(db.subscriptions().release_billing_claim(sub.id, "worker-a").is_err());
    assert_eq!(
        db.subscriptions()
            .get_subscription(sub.id)
            .unwrap()
            .unwrap()
            .billing_lease_owner
            .as_deref(),
        Some("worker-a")
    );
    remove_outbox_blocker(&db);

    assert!(db.subscriptions().release_billing_claim(sub.id, "worker-a").unwrap());
    let sub_events: Vec<String> =
        load_facts(&db, "subscription", &sub_id).into_iter().map(|f| f.event_type).collect();
    assert!(sub_events.contains(&"subscription.updated".to_string()));
    assert!(sub_events.contains(&"subscription.billing_claimed".to_string()));
    assert!(sub_events.contains(&"subscription.billing_claim_released".to_string()));
}
