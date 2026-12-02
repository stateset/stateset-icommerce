//! End-to-end Rust example showcasing:
//!   1. Upstream `TaxProvider` calculation & commit (`MockTaxProvider`)
//!   2. Cryptographically bound `EconomicReceipt` with `EconomicTaxEvidence`
//!      and deterministic SHA-256 `signing_hash()` tamper detection
//!   3. SQLite -> PostgreSQL backend migration readiness check
//!
//! Run with:
//! `cargo run -p stateset-embedded --example tax_and_receipt_workflow`

use rust_decimal_macros::dec;
use serde_json::json;
use stateset_core::{
    AuthorityAmount, CurrencyCode, EconomicAgent, EconomicReceipt, EconomicSettlement,
    EconomicTaxEvidence, ExecutionReceipt, Money, MoneyWire, ProductTaxCategory, TaxAddress,
};
use stateset_db::check_postgres_migration_readiness;
use stateset_embedded::{Commerce, MockTaxProvider, TaxQuoteLine, TaxQuoteRequest};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let commerce = Commerce::new(":memory:")?;

    // 1. Quote & commit tax via TaxProvider (exact Decimal end-to-end)
    let provider = MockTaxProvider::default();
    let quote = commerce.tax().calculate_with_provider(
        &provider,
        &TaxQuoteRequest {
            currency: "USD".into(),
            shipping_address: TaxAddress {
                country: "US".into(),
                state: Some("CA".into()),
                city: Some("San Francisco".into()),
                postal_code: Some("94107".into()),
                line1: Some("100 Main St".into()),
                ..Default::default()
            },
            origin_address: None,
            line_items: vec![TaxQuoteLine {
                id: "SKU-001".into(),
                quantity: dec!(2),
                unit_price: dec!(50.00),
                tax_category: ProductTaxCategory::Standard,
                tax_code: None,
            }],
            shipping_amount: dec!(0.00),
            customer_reference: Some("cust-ada".into()),
            reference_id: Some("ord-demo-1".into()),
        },
    )?;
    let committed =
        commerce.tax().commit_with_provider(&provider, &quote.calculation_id, "ord-demo-1")?;

    // 2. Build a portable EconomicReceipt with bound tax & settlement evidence
    let agent = EconomicAgent::new(
        "agent:acme:buyer:1",
        "company:acme",
        "buyer",
        "tenant:acme",
        "store:production",
    )
    .with_capabilities(["payments.create"]);

    let command = agent.command("payments.create", "pay-demo-1", json!({ "order": "ord-demo-1" }));
    let execution = ExecutionReceipt::succeeded(&command, json!({ "order_id": "ord-demo-1" }));

    let receipt = EconomicReceipt::from_execution(&execution)?
        .with_settlement(EconomicSettlement {
            rail: "stripe".into(),
            amount: AuthorityAmount::Money(MoneyWire::from(Money::new(
                quote.total,
                CurrencyCode::USD,
            ))),
            transaction_id: "pi_demo_1".into(),
            status: "settled".into(),
        })
        .with_tax(EconomicTaxEvidence {
            jurisdiction: quote.jurisdiction.clone(),
            tax_collected: AuthorityAmount::Money(MoneyWire::from(Money::new(
                quote.total_tax,
                CurrencyCode::USD,
            ))),
            taxable_amount: Some(AuthorityAmount::Money(MoneyWire::from(Money::new(
                quote.subtotal,
                CurrencyCode::USD,
            )))),
            tax_rate_bps: Some(quote.effective_rate_bps),
            tax_id: Some("US-CA-94-1234567".into()),
            reporting_reference: Some(committed.transaction_id),
        });

    let original_hash = receipt.signing_hash()?;
    let mut tampered = receipt.clone();
    if let Some(tax) = tampered.tax.as_mut() {
        tax.jurisdiction = "US-OR".into();
    }
    assert_ne!(original_hash, tampered.signing_hash()?, "tax tamper must change signing hash");

    // 3. Check PostgreSQL migration readiness before scaling out
    let pg = check_postgres_migration_readiness(&[
        "customers",
        "orders",
        "payments",
        "tax",
        "general_ledger",
    ]);
    assert!(pg.ready);

    println!(
        "PASS: quoted {} tax={} total={} | receipt={} hash_bound=true | postgres_ready={}",
        quote.jurisdiction, quote.total_tax, quote.total, receipt.receipt_id, pg.ready
    );
    Ok(())
}
