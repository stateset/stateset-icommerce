//! Transactional mutation-evidence contracts for customer-facing commerce,
//! tax, FX, fraud, ASC 606 revenue recognition, loyalty/rewards, reviews,
//! wishlists, segments, and shipping zones/methods.
//!
//! Verifies that every write path emits PII- and credential-free `kernel_outbox`
//! facts inside the same transaction as the domain mutation, suppresses phantom
//! facts on no-op deletes, and rolls back cleanly under both explicit abort
//! errors and silent `RAISE(IGNORE)` trigger suppression.
#![cfg(feature = "sqlite")]

use chrono::NaiveDate;
use rust_decimal_macros::dec;
use serde_json::Value;
use stateset_core::{
    AddWishlistItem, AdjustPoints, CreateCustomer, CreateFraudAssessment, CreateFraudRule,
    CreateFraudSignal, CreateLoyaltyProgram, CreatePerformanceObligation, CreateRevenueContract,
    CreateReview, CreateReward, CreateSegment, CreateShippingZone, CreateTaxExemption,
    CreateTaxJurisdiction, CreateTaxRate, CreateWishlist, CreateZoneShippingMethod, Currency,
    CurrencyCode, CurrencyRepository, CustomerId, CustomerRepository, EnrollCustomer,
    ExemptionType, FraudDecision, FraudRepository, FraudSignalType, JurisdictionLevel,
    LoyaltyProgramRepository, LoyaltyTransactionType, OrderId, ProductId, ProductTaxCategory,
    RecognitionMethod, RevenueContractStatus, RevenueRecognitionRepository, ReviewRepository,
    ReviewStatus, RewardRepository, RewardType, SegmentRepository, SegmentType, SetExchangeRate,
    ShippingMethodType, ShippingZoneRepository, StoreCurrencySettings, TaxAddress,
    TaxCalculationRequest, TaxLineItem, TaxType, UpdateFraudRule, UpdateRevenueContract,
    UpdateReview, UpdateSegment, UpdateShippingZone, UpdateWishlist, WishlistRepository,
    ZoneShippingMethodRepository,
};
use stateset_db::SqliteDatabase;
use uuid::Uuid;

#[derive(Debug)]
struct OutboxFact {
    event_type: String,
    payload: Value,
    tier: String,
}

fn load_facts(db: &SqliteDatabase, aggregate_type: &str, aggregate_id: &str) -> Vec<OutboxFact> {
    let conn = db.conn().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT event_type, payload, tier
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
            "DROP TRIGGER IF EXISTS block_ext_fact;
             CREATE TRIGGER block_ext_fact BEFORE INSERT ON kernel_outbox
             WHEN NEW.event_type = '{event_type}'
             BEGIN SELECT {refusal}; END;"
        ))
        .unwrap();
}

fn remove_outbox_blocker(db: &SqliteDatabase) {
    db.conn().unwrap().execute_batch("DROP TRIGGER IF EXISTS block_ext_fact").unwrap();
}

#[test]
fn sqlite_tax_and_currency_emit_redacted_facts_and_roll_back_on_refusal() {
    let db = SqliteDatabase::in_memory().unwrap();
    let tax = db.tax();
    let currency = db.currency();

    // --- Tax: jurisdiction, rate, exemption, verify, settings, calculation ---
    for silently in [false, true] {
        install_outbox_blocker(&db, "tax.jurisdiction_created", silently);
        let err = tax.create_jurisdiction(CreateTaxJurisdiction {
            parent_id: None,
            name: "Rollback State".into(),
            code: "ZZ-RB".into(),
            level: JurisdictionLevel::State,
            country_code: "ZZ".into(),
            state_code: Some("RB".into()),
            county: None,
            city: None,
            postal_codes: vec![],
        });
        assert!(err.is_err(), "create_jurisdiction must roll back (silently={silently})");
        remove_outbox_blocker(&db);
        assert!(tax.get_jurisdiction_by_code("ZZ-RB").unwrap().is_none());
    }

    let jur = tax
        .create_jurisdiction(CreateTaxJurisdiction {
            parent_id: None,
            name: "Test Jurisdiction".into(),
            code: "ZZ-CA".into(),
            level: JurisdictionLevel::State,
            country_code: "ZZ".into(),
            state_code: Some("CA".into()),
            county: None,
            city: None,
            postal_codes: vec![],
        })
        .unwrap();
    let jur_facts = load_facts(&db, "tax_jurisdiction", &jur.id.to_string());
    assert_eq!(jur_facts.len(), 1);
    assert_eq!(jur_facts[0].event_type, "tax.jurisdiction_created");
    assert_eq!(jur_facts[0].tier, "recorded");

    let rate = tax
        .create_rate(CreateTaxRate {
            jurisdiction_id: jur.id,
            tax_type: TaxType::SalesTax,
            product_category: ProductTaxCategory::Standard,
            rate: dec!(0.0825),
            name: "State Sales Tax".into(),
            description: None,
            is_compound: false,
            priority: 1,
            threshold_min: None,
            threshold_max: None,
            fixed_amount: None,
            effective_from: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            effective_to: None,
        })
        .unwrap();
    assert_eq!(load_facts(&db, "tax_rate", &rate.id.to_string()).len(), 1);

    let customer = db
        .customers()
        .create(CreateCustomer {
            email: "tax-exempt@example.com".into(),
            first_name: "Exempt".into(),
            last_name: "Buyer".into(),
            phone: None,
            accepts_marketing: None,
            tags: None,
            metadata: None,
        })
        .unwrap();

    let exemption = tax
        .create_exemption(CreateTaxExemption {
            customer_id: customer.id.into_uuid(),
            exemption_type: ExemptionType::Resale,
            certificate_number: Some("CERT-SECRET-999".into()),
            issuing_authority: Some("CA BOE".into()),
            jurisdiction_ids: vec![jur.id],
            exempt_categories: vec![ProductTaxCategory::Standard],
            effective_from: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            expires_at: None,
            notes: Some("Private exemption notes".into()),
        })
        .unwrap();
    tax.verify_exemption(exemption.id, true).unwrap();
    let ex_facts = load_facts(&db, "tax_exemption", &exemption.id.to_string());
    assert_eq!(ex_facts.len(), 2);
    assert_eq!(ex_facts[0].event_type, "tax.exemption_created");
    assert_eq!(ex_facts[1].event_type, "tax.exemption_verification_updated");
    for fact in &ex_facts {
        let serialized = fact.payload.to_string();
        assert!(!serialized.contains("CERT-SECRET-999"), "certificate number must be redacted");
        assert!(!serialized.contains("Private exemption notes"), "notes must be redacted");
    }

    let mut settings = tax.get_settings().unwrap();
    settings.provider_credentials = Some("sk_live_tax_secret_token".into());
    settings.origin_address = Some(TaxAddress {
        line1: Some("123 Secret Origin St".into()),
        line2: None,
        city: Some("San Francisco".into()),
        state: Some("CA".into()),
        postal_code: Some("94107".into()),
        country: "ZZ".into(),
    });
    tax.update_settings(settings).unwrap();
    let settings_facts = load_facts(&db, "tax_settings", "default");
    assert_eq!(settings_facts.len(), 1);
    assert_eq!(settings_facts[0].event_type, "tax.settings_updated");
    let settings_payload = settings_facts[0].payload.to_string();
    assert!(
        !settings_payload.contains("sk_live_tax_secret_token"),
        "provider_credentials must never leak into outbox"
    );
    assert!(
        !settings_payload.contains("123 Secret Origin St"),
        "origin_address street must never leak into outbox"
    );

    let ship_addr = TaxAddress {
        line1: Some("742 Evergreen Terrace".into()),
        line2: None,
        city: Some("Springfield".into()),
        state: Some("CA".into()),
        postal_code: Some("94107".into()),
        country: "ZZ".into(),
    };
    let calc = tax
        .calculate_tax(TaxCalculationRequest {
            line_items: vec![TaxLineItem {
                id: "line-1".into(),
                sku: Some("SKU-1".into()),
                product_id: None,
                quantity: dec!(1),
                unit_price: dec!(100.00),
                discount_amount: dec!(0),
                tax_category: ProductTaxCategory::Standard,
                tax_code: None,
                description: None,
            }],
            shipping_address: ship_addr.clone(),
            billing_address: None,
            shipping_amount: Some(dec!(0)),
            customer_id: None,
            currency: CurrencyCode::USD,
            transaction_date: Some(NaiveDate::from_ymd_opt(2026, 6, 1).unwrap()),
            prices_include_tax: false,
        })
        .unwrap();
    tax.save_calculation(&calc, None, None, None, &ship_addr, "USD").unwrap();
    let calc_facts = load_facts(&db, "tax_calculation", &calc.id.to_string());
    assert_eq!(calc_facts.len(), 1);
    assert_eq!(calc_facts[0].event_type, "tax.calculation_saved");
    assert!(
        !calc_facts[0].payload.to_string().contains("742 Evergreen Terrace"),
        "shipping street address must never leak into tax calculation outbox"
    );

    // --- Currency: set_rate, delete_rate, update_settings, atomic batches ---
    for silently in [false, true] {
        install_outbox_blocker(&db, "currency.exchange_rate_set", silently);
        let err = currency.set_rate(SetExchangeRate {
            base_currency: Currency::USD,
            quote_currency: Currency::CAD,
            rate: dec!(1.35),
            source: Some("rollback-test".into()),
        });
        assert!(err.is_err(), "set_rate must roll back (silently={silently})");
        remove_outbox_blocker(&db);
    }

    let rate_row = currency
        .set_rate(SetExchangeRate {
            base_currency: Currency::USD,
            quote_currency: Currency::CAD,
            rate: dec!(1.36),
            source: Some("ecb".into()),
        })
        .unwrap();
    assert_eq!(load_facts(&db, "exchange_rate", &rate_row.id.to_string()).len(), 1);

    currency.delete_rate(rate_row.id).unwrap();
    let fx_facts = load_facts(&db, "exchange_rate", &rate_row.id.to_string());
    assert_eq!(fx_facts.len(), 2);
    assert_eq!(fx_facts[1].event_type, "currency.exchange_rate_deleted");

    let batch = currency
        .set_rates_atomic(vec![
            SetExchangeRate {
                base_currency: Currency::USD,
                quote_currency: Currency::AUD,
                rate: dec!(1.52),
                source: Some("ecb".into()),
            },
            SetExchangeRate {
                base_currency: Currency::USD,
                quote_currency: Currency::CHF,
                rate: dec!(0.89),
                source: Some("ecb".into()),
            },
        ])
        .unwrap();
    assert_eq!(batch.len(), 2);
    for r in &batch {
        assert_eq!(load_facts(&db, "exchange_rate", &r.id.to_string()).len(), 1);
    }
    currency.delete_rates_atomic(batch.iter().map(|r| r.id).collect()).unwrap();
    for r in &batch {
        let facts = load_facts(&db, "exchange_rate", &r.id.to_string());
        assert_eq!(facts.last().unwrap().event_type, "currency.exchange_rate_deleted");
    }

    currency.update_settings(StoreCurrencySettings::default()).unwrap();
    let cur_settings_facts = load_facts(&db, "currency_settings", "default");
    assert_eq!(cur_settings_facts.len(), 1);
    assert_eq!(cur_settings_facts[0].event_type, "currency.settings_updated");
}

#[test]
fn sqlite_fraud_and_revenue_recognition_emit_redacted_facts_and_roll_back() {
    let db = SqliteDatabase::in_memory().unwrap();
    let fraud = db.fraud();
    let rev = db.revenue_recognition();

    // --- Fraud ---
    let rule = fraud
        .create_rule(CreateFraudRule {
            name: "High velocity".into(),
            description: Some("Block rapid orders".into()),
            signal_type: FraudSignalType::VelocitySpike,
            threshold: 0.75,
            action: FraudDecision::Reject,
        })
        .unwrap();
    fraud
        .update_rule(rule.id, UpdateFraudRule { threshold: Some(0.85), ..Default::default() })
        .unwrap();
    let order_id = OrderId::new();
    fraud
        .create_assessment(CreateFraudAssessment {
            order_id,
            signals: vec![CreateFraudSignal {
                signal_type: FraudSignalType::VelocitySpike,
                score: 0.9,
                details: "IP=203.0.113.42 email=fraud@example.com".into(),
            }],
        })
        .unwrap();
    fraud
        .review_assessment(
            order_id,
            FraudDecision::Accept,
            "analyst@company.internal".into(),
            Some("Verified caller passport 12345".into()),
        )
        .unwrap();

    let assess_facts = load_facts(&db, "fraud_assessment", &order_id.to_string());
    assert_eq!(assess_facts.len(), 2);
    assert_eq!(assess_facts[0].event_type, "fraud.assessment_created");
    assert_eq!(assess_facts[1].event_type, "fraud.assessment_reviewed");
    for f in &assess_facts {
        let s = f.payload.to_string();
        assert!(!s.contains("203.0.113.42"), "raw signal details must not leak");
        assert!(!s.contains("analyst@company.internal"), "reviewer email must not leak");
        assert!(!s.contains("passport 12345"), "review_notes must not leak");
    }

    fraud.delete_rule(rule.id).unwrap();
    fraud.delete_rule(rule.id).unwrap(); // repeat delete must not emit phantom fact
    let rule_facts = load_facts(&db, "fraud_rule", &rule.id.to_string());
    assert_eq!(
        rule_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["fraud.rule_created", "fraud.rule_updated", "fraud.rule_deleted"]
    );

    // --- Revenue Recognition (ASC 606) ---
    for silently in [false, true] {
        install_outbox_blocker(&db, "revenue_contract.created", silently);
        let err = rev.create_contract(CreateRevenueContract {
            contract_number: Some("RC-ROLLBACK".into()),
            customer_id: Uuid::new_v4(),
            order_id: None,
            invoice_id: None,
            transaction_price: dec!(600),
            currency: Some(CurrencyCode::USD),
            effective_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            obligations: vec![CreatePerformanceObligation {
                description: "Support".into(),
                standalone_selling_price: None,
                allocated_amount: dec!(600),
                recognition_method: RecognitionMethod::PointInTime,
            }],
        });
        assert!(err.is_err(), "create_contract must roll back (silently={silently})");
        remove_outbox_blocker(&db);
    }

    let contract = rev
        .create_contract(CreateRevenueContract {
            contract_number: None,
            customer_id: Uuid::new_v4(),
            order_id: None,
            invoice_id: None,
            transaction_price: dec!(1200),
            currency: Some(CurrencyCode::USD),
            effective_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            obligations: vec![CreatePerformanceObligation {
                description: "Annual SaaS".into(),
                standalone_selling_price: Some(dec!(1200)),
                allocated_amount: dec!(1200),
                recognition_method: RecognitionMethod::RatableOverTime {
                    start: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                    end: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
                },
            }],
        })
        .unwrap();
    rev.update_contract(
        contract.id,
        UpdateRevenueContract { status: Some(RevenueContractStatus::Active), ..Default::default() },
    )
    .unwrap();
    let ob_id = contract.obligations[0].id;
    rev.generate_schedule(ob_id).unwrap();
    rev.recognize_period(ob_id, NaiveDate::from_ymd_opt(2026, 3, 31).unwrap()).unwrap();

    let contract_facts = load_facts(&db, "revenue_contract", &contract.id.to_string());
    assert_eq!(
        contract_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["revenue_contract.created", "revenue_contract.updated"]
    );
    let ob_facts = load_facts(&db, "revenue_obligation", &ob_id.to_string());
    assert_eq!(
        ob_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["revenue_schedule.generated", "revenue_period.recognized"]
    );
    assert_eq!(
        ob_facts[1].payload["newly_recognized"]
            .as_str()
            .unwrap()
            .parse::<rust_decimal::Decimal>()
            .unwrap(),
        dec!(300)
    );
}

#[test]
fn sqlite_loyalty_reviews_wishlists_segments_shipping_emit_redacted_facts_and_roll_back() {
    let db = SqliteDatabase::in_memory().unwrap();
    let loyalty = db.loyalty_programs();
    let rewards = db.rewards();
    let reviews = db.reviews();
    let wishlists = db.wishlists();
    let segments = db.segments();
    let zones = db.shipping_zones();
    let methods = db.zone_shipping_methods();

    // --- Loyalty & Rewards ---
    let program = loyalty
        .create(CreateLoyaltyProgram {
            name: "VIP".into(),
            description: None,
            points_per_dollar: 5,
            tiers: vec![],
        })
        .unwrap();
    let customer_id = CustomerId::new();
    let account = loyalty.enroll(EnrollCustomer { customer_id, program_id: program.id }).unwrap();
    loyalty
        .adjust_points(AdjustPoints {
            account_id: account.id,
            points: 250,
            transaction_type: LoyaltyTransactionType::Earn,
            reference_id: Some("ORD-100".into()),
            description: Some("Sensitive customer note".into()),
        })
        .unwrap();
    let acct_facts = load_facts(&db, "loyalty_account", &account.id.to_string());
    assert_eq!(
        acct_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["loyalty.account_enrolled", "loyalty.points_adjusted"]
    );
    assert!(!acct_facts[1].payload.to_string().contains("Sensitive customer note"));

    let reward = rewards
        .create(CreateReward {
            program_id: program.id,
            name: "$10 Off".into(),
            description: None,
            points_cost: 500,
            reward_type: RewardType::Discount,
            value: Some(dec!(10.00)),
        })
        .unwrap();
    rewards.delete(reward.id).unwrap();
    rewards.delete(reward.id).unwrap(); // no-op
    let reward_facts = load_facts(&db, "reward", &reward.id.to_string());
    assert_eq!(
        reward_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["reward.created", "reward.deleted"]
    );

    // --- Reviews ---
    let review = reviews
        .create(CreateReview {
            product_id: ProductId::new(),
            customer_id,
            rating: 5,
            title: Some("Private Review Title".into()),
            body: Some("My phone is 555-0199".into()),
            verified_purchase: true,
        })
        .unwrap();
    reviews
        .update(
            review.id,
            UpdateReview { status: Some(ReviewStatus::Approved), ..Default::default() },
        )
        .unwrap();
    reviews.mark_helpful(review.id).unwrap();
    reviews.mark_reported(review.id).unwrap();
    reviews.delete(review.id).unwrap();
    let review_facts = load_facts(&db, "review", &review.id.to_string());
    assert_eq!(
        review_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec![
            "review.created",
            "review.updated",
            "review.marked_helpful",
            "review.marked_reported",
            "review.deleted"
        ]
    );
    for f in &review_facts {
        let s = f.payload.to_string();
        assert!(!s.contains("Private Review Title"), "review title must not leak");
        assert!(!s.contains("555-0199"), "review body must not leak");
    }

    // --- Wishlists ---
    let product_id = ProductId::new();
    let wl = wishlists
        .create(CreateWishlist { customer_id, name: "Birthday".into(), is_public: false })
        .unwrap();
    wishlists
        .update(wl.id, UpdateWishlist { is_public: Some(true), ..Default::default() })
        .unwrap();
    wishlists
        .add_item(
            wl.id,
            AddWishlistItem {
                product_id,
                variant_id: Some("SKU-V1".into()),
                note: Some("Surprise gift for Alice".into()),
                quantity: Some(2),
                priority: Some(1),
            },
        )
        .unwrap();
    for silently in [false, true] {
        install_outbox_blocker(&db, "wishlist.item_removed", silently);
        let err = wishlists.remove_item(wl.id, product_id);
        assert!(err.is_err(), "remove_item must roll back (silently={silently})");
        remove_outbox_blocker(&db);
        assert_eq!(wishlists.get(wl.id).unwrap().unwrap().items.len(), 1);
    }
    wishlists.remove_item(wl.id, product_id).unwrap();
    wishlists.delete(wl.id).unwrap();
    let wl_facts = load_facts(&db, "wishlist", &wl.id.to_string());
    assert_eq!(
        wl_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec![
            "wishlist.created",
            "wishlist.updated",
            "wishlist.item_added",
            "wishlist.item_removed",
            "wishlist.deleted"
        ]
    );
    assert!(!wl_facts[2].payload.to_string().contains("Surprise gift for Alice"));

    // --- Segments ---
    let seg = segments
        .create(CreateSegment {
            name: "VIP".into(),
            description: None,
            segment_type: SegmentType::Static,
            rules: vec![],
        })
        .unwrap();
    segments
        .update(seg.id, UpdateSegment { name: Some("VIP Gold".into()), ..Default::default() })
        .unwrap();
    segments.add_member(seg.id, customer_id).unwrap();
    segments.remove_member(seg.id, customer_id).unwrap();
    segments.delete(seg.id).unwrap();
    let seg_facts = load_facts(&db, "segment", &seg.id.to_string());
    assert_eq!(
        seg_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec![
            "segment.created",
            "segment.updated",
            "segment.member_added",
            "segment.member_removed",
            "segment.deleted"
        ]
    );

    // --- Shipping Zones & Methods ---
    let zone = zones
        .create(CreateShippingZone {
            name: "US Domestic".into(),
            countries: vec!["US".into()],
            regions: vec![],
            postal_codes: vec![],
            priority: Some(1),
        })
        .unwrap();
    zones.update(zone.id, UpdateShippingZone { priority: Some(2), ..Default::default() }).unwrap();
    let method = methods
        .create(CreateZoneShippingMethod {
            zone_id: zone.id,
            name: "Ground".into(),
            carrier: Some("UPS".into()),
            method_type: ShippingMethodType::Flat,
            base_rate: dec!(7.95),
            currency: CurrencyCode::USD,
            min_delivery_days: Some(3),
            max_delivery_days: Some(5),
            conditions: vec![],
        })
        .unwrap();
    methods.delete(method.id).unwrap();
    zones.delete(zone.id).unwrap();

    let zone_facts = load_facts(&db, "shipping_zone", &zone.id.to_string());
    assert_eq!(
        zone_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["shipping_zone.created", "shipping_zone.updated", "shipping_zone.deleted"]
    );
    let method_facts = load_facts(&db, "zone_shipping_method", &method.id.to_string());
    assert_eq!(
        method_facts.iter().map(|f| f.event_type.as_str()).collect::<Vec<_>>(),
        vec!["zone_shipping_method.created", "zone_shipping_method.deleted"]
    );
}
