//! Routed card payment failover, timeout/reconciliation, exact partial refunds,
//! and SSRF-hardened webhook registration failure-injection tests.

use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use stateset_core::{
    CommerceError, CreateCustomer, CreatePayment, CurrencyCode, PaymentMethodType, Result,
};
use stateset_embedded::{
    Commerce, PaymentProvider, ProcessorRoute, ProviderCharge, ProviderDecision,
    RoutedAuthorization, Webhook,
};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Deterministic approving & reconcilable payment provider tracking upstream call counts.
struct ReconcilableApprovingProvider {
    auth_calls: AtomicUsize,
    capture_calls: AtomicUsize,
    refund_calls: AtomicUsize,
    captured: AtomicBool,
    reference: String,
}

impl ReconcilableApprovingProvider {
    fn new(reference: &str) -> Self {
        Self {
            auth_calls: AtomicUsize::new(0),
            capture_calls: AtomicUsize::new(0),
            refund_calls: AtomicUsize::new(0),
            captured: AtomicBool::new(false),
            reference: reference.to_string(),
        }
    }
}

impl PaymentProvider for ReconcilableApprovingProvider {
    fn name(&self) -> &'static str {
        "reconcilable_mock"
    }

    fn authorize(&self, _charge: &ProviderCharge) -> Result<ProviderDecision> {
        self.auth_calls.fetch_add(1, Ordering::SeqCst);
        Ok(ProviderDecision::Authorized { reference: self.reference.clone() })
    }

    fn lookup_authorization(
        &self,
        reference: &str,
        _charge: &ProviderCharge,
    ) -> Result<ProviderDecision> {
        if reference != self.reference {
            return Err(CommerceError::NotFound);
        }
        if self.captured.load(Ordering::SeqCst) {
            Ok(ProviderDecision::Captured { reference: self.reference.clone() })
        } else {
            Ok(ProviderDecision::Authorized { reference: self.reference.clone() })
        }
    }

    fn capture(
        &self,
        reference: &str,
        _amount: Option<Decimal>,
        _currency: &str,
    ) -> Result<ProviderDecision> {
        self.capture_calls.fetch_add(1, Ordering::SeqCst);
        self.captured.store(true, Ordering::SeqCst);
        Ok(ProviderDecision::Captured { reference: reference.to_string() })
    }

    fn refund(
        &self,
        _reference: &str,
        _amount: Option<Decimal>,
        _currency: &str,
        idempotency_key: &str,
    ) -> Result<ProviderDecision> {
        self.refund_calls.fetch_add(1, Ordering::SeqCst);
        Ok(ProviderDecision::Captured { reference: format!("re_{idempotency_key}") })
    }
}

/// Deterministic failure-injecting payment provider for timeout & recovery drills.
struct ChaosTimeoutProvider {
    auth_calls: AtomicUsize,
    expected_reference: String,
}

impl ChaosTimeoutProvider {
    fn new(reference: &str) -> Self {
        Self { auth_calls: AtomicUsize::new(0), expected_reference: reference.to_string() }
    }
}

impl PaymentProvider for ChaosTimeoutProvider {
    fn name(&self) -> &'static str {
        "chaos_stripe"
    }

    fn authorize(&self, _charge: &ProviderCharge) -> Result<ProviderDecision> {
        self.auth_calls.fetch_add(1, Ordering::SeqCst);
        // Simulate network timeout AFTER upstream processor accepted the authorization.
        Err(CommerceError::ExternalServiceError("simulated gateway timeout after accept".into()))
    }

    fn lookup_authorization(
        &self,
        reference: &str,
        _charge: &ProviderCharge,
    ) -> Result<ProviderDecision> {
        if reference == self.expected_reference {
            Ok(ProviderDecision::Authorized { reference: self.expected_reference.clone() })
        } else {
            Err(CommerceError::NotFound)
        }
    }

    fn lookup_owned_authorization(
        &self,
        reference: &str,
        _charge: &ProviderCharge,
    ) -> Result<ProviderDecision> {
        if reference == self.expected_reference {
            Ok(ProviderDecision::Authorized { reference: self.expected_reference.clone() })
        } else {
            Err(CommerceError::ValidationError("reference does not belong to charge".into()))
        }
    }

    fn capture(
        &self,
        reference: &str,
        _amount: Option<Decimal>,
        _currency: &str,
    ) -> Result<ProviderDecision> {
        Ok(ProviderDecision::Captured { reference: reference.to_string() })
    }

    fn refund(
        &self,
        _reference: &str,
        _amount: Option<Decimal>,
        _currency: &str,
        idempotency_key: &str,
    ) -> Result<ProviderDecision> {
        Ok(ProviderDecision::Captured { reference: format!("re_{idempotency_key}") })
    }
}

#[test]
fn routed_card_failover_capture_and_exact_partial_refund_guard() {
    let commerce = Commerce::new(":memory:").expect("open in-memory commerce");
    let customer = commerce
        .customers()
        .create(CreateCustomer {
            email: "failover@resilience.test".into(),
            first_name: "Ada".into(),
            last_name: "Lovelace".into(),
            ..Default::default()
        })
        .expect("create customer");

    let payment = commerce
        .payments()
        .create(CreatePayment {
            customer_id: Some(customer.id),
            amount: dec!(100.00),
            currency: Some(CurrencyCode::USD),
            payment_method: PaymentMethodType::CreditCard,
            ..Default::default()
        })
        .expect("create payment");

    let primary = ReconcilableApprovingProvider::new("pi_primary_unused");
    let backup = ReconcilableApprovingProvider::new("pi_backup_001");

    let routes = [
        ProcessorRoute {
            account: "acct_primary_down",
            provider: &primary,
            currencies: &["USD"],
            methods: &[PaymentMethodType::CreditCard],
            available: false, // Primary processor marked unavailable -> must fail over cleanly
            token: "pm_tok_primary",
        },
        ProcessorRoute {
            account: "acct_backup_healthy",
            provider: &backup,
            currencies: &["USD"],
            methods: &[PaymentMethodType::CreditCard],
            available: true,
            token: "pm_tok_backup",
        },
    ];

    let decision = commerce
        .payments()
        .authorize_routed(payment.id, &routes)
        .expect("authorize_routed should fail over to healthy backup route");
    assert!(matches!(decision, ProviderDecision::Authorized { .. }));

    // Verify the engine pinned the winning backup processor account durably.
    let (account, provider_name, _reference) = commerce
        .payments()
        .selected_processor(payment.id)
        .expect("selected_processor lookup")
        .expect("processor must be pinned");
    assert_eq!(account, "acct_backup_healthy");
    assert_eq!(provider_name, "reconcilable_mock");
    assert_eq!(primary.auth_calls.load(Ordering::SeqCst), 0);
    assert_eq!(backup.auth_calls.load(Ordering::SeqCst), 1);

    // Capture full $100.00 through pinned route.
    let captured = commerce
        .payments()
        .capture_routed(payment.id, &routes)
        .expect("capture_routed must settle against pinned processor");
    assert!(matches!(captured, ProviderDecision::Captured { .. }));

    // Execute two exact partial refunds ($33.33 + $16.67 = $50.00) with distinct request keys.
    let r1 = commerce
        .payments()
        .refund_routed(payment.id, &routes, dec!(33.33), "req-refund-1", "partial adjustment 1")
        .expect("first partial refund");
    assert_eq!(r1.amount, dec!(33.33));

    // Replaying the same request_key must be idempotent (return same refund id, no double-debit).
    let r1_replay = commerce
        .payments()
        .refund_routed(payment.id, &routes, dec!(33.33), "req-refund-1", "partial adjustment 1")
        .expect("idempotent replay of first partial refund");
    assert_eq!(r1_replay.id, r1.id);

    let r2 = commerce
        .payments()
        .refund_routed(payment.id, &routes, dec!(16.67), "req-refund-2", "partial adjustment 2")
        .expect("second partial refund");
    assert_eq!(r2.amount, dec!(16.67));

    // Attempting to refund $50.01 (1 cent above the $50.00 remaining) must fail closed.
    let over = commerce.payments().refund_routed(
        payment.id,
        &routes,
        dec!(50.01),
        "req-refund-over",
        "excessive refund",
    );
    assert!(over.is_err(), "Over-refund ($50.01 > $50.00 remaining) must be rejected");
    assert_eq!(backup.capture_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        backup.refund_calls.load(Ordering::SeqCst),
        2,
        "Idempotent replay and over-refund guard must never trigger extra upstream refunds"
    );
}

#[test]
fn routed_card_timeout_reconciliation_recovers_without_double_charge() {
    let commerce = Commerce::new(":memory:").expect("open in-memory commerce");
    let customer = commerce
        .customers()
        .create(CreateCustomer {
            email: "timeout@resilience.test".into(),
            first_name: "Grace".into(),
            last_name: "Hopper".into(),
            ..Default::default()
        })
        .expect("create customer");

    let payment = commerce
        .payments()
        .create(CreatePayment {
            customer_id: Some(customer.id),
            amount: dec!(75.25),
            currency: Some(CurrencyCode::USD),
            payment_method: PaymentMethodType::CreditCard,
            ..Default::default()
        })
        .expect("create payment");

    let chaos = ChaosTimeoutProvider::new("pi_chaos_recovered_001");
    let routes = [ProcessorRoute {
        account: "acct_chaos_1",
        provider: &chaos,
        currencies: &["USD"],
        methods: &[PaymentMethodType::CreditCard],
        available: true,
        token: "pm_chaos_tok",
    }];

    // Initial authorize times out mid-flight.
    let timed_out = commerce.payments().authorize_routed(payment.id, &routes);
    assert!(timed_out.is_err(), "Simulated network timeout must return an error");
    assert_eq!(chaos.auth_calls.load(Ordering::SeqCst), 1);

    // Operator reconciles using upstream processor reference without issuing a second charge!
    let reconciled = commerce
        .payments()
        .reconcile_routed_authorization(
            payment.id,
            &routes,
            "acct_chaos_1",
            "pi_chaos_recovered_001",
        )
        .expect("reconcile_routed_authorization must recover timed-out authorization");
    assert!(matches!(
        reconciled,
        RoutedAuthorization::Decision {
            decision: ProviderDecision::Authorized { ref reference },
            ..
        } if reference == "pi_chaos_recovered_001"
    ));
    assert_eq!(
        chaos.auth_calls.load(Ordering::SeqCst),
        1,
        "Reconciliation must never re-invoke authorize"
    );

    // Reconciled payment can now be captured cleanly.
    let captured = commerce
        .payments()
        .capture_routed(payment.id, &routes)
        .expect("capture after reconciliation");
    assert!(matches!(captured, ProviderDecision::Captured { .. }));
}

#[cfg(feature = "events")]
#[test]
fn webhook_ssrf_strict_guard_blocks_private_and_metadata_targets() {
    let commerce = Commerce::new(":memory:").expect("open in-memory commerce");

    for blocked in [
        "http://127.0.0.1:8080/hook",
        "http://localhost/hook",
        "http://169.254.169.254/latest/meta-data/",
        "http://10.0.0.1/internal",
        "http://192.168.1.50/hook",
        "http://[::1]:8080/hook",
    ] {
        let res = commerce.register_webhook_strict(Webhook::new("blocked", blocked));
        assert!(res.is_err(), "Expected SSRF-strict webhook guard to reject {blocked}");
    }

    let ok_id = commerce
        .register_webhook_strict(Webhook::new("public-https", "https://hooks.example.com/stateset"))
        .expect("Public HTTPS webhook should be accepted");
    assert!(!ok_id.is_nil());
    assert!(commerce.unregister_webhook(ok_id));
}
