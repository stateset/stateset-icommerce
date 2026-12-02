use rust_decimal::Decimal;
use stateset_sdk::core::{
    AuthorityAmount, CurrencyCode, EconomicAgent, EconomicReceipt, EconomicTaxEvidence,
    ExecutionReceipt, Money, MoneyWire, ProductTaxCategory, TaxAddress,
};
use stateset_sdk::db::{backend_capability_matrix, check_postgres_migration_readiness};
use stateset_sdk::embedded::{Commerce, MockTaxProvider, TaxQuoteLine, TaxQuoteRequest};

#[test]
fn sdk_exposes_tax_provider_tax_receipt_and_backend_capability_matrix() {
    let commerce = Commerce::new(":memory:").expect("commerce");
    let provider = MockTaxProvider::default();
    let quote = commerce
        .tax()
        .calculate_with_provider(
            &provider,
            &TaxQuoteRequest {
                currency: "USD".into(),
                shipping_address: TaxAddress {
                    country: "US".into(),
                    state: Some("CA".into()),
                    ..Default::default()
                },
                origin_address: None,
                line_items: vec![TaxQuoteLine {
                    id: "item-1".into(),
                    quantity: Decimal::from(1),
                    unit_price: Decimal::new(10000, 2),
                    tax_category: ProductTaxCategory::Standard,
                    tax_code: None,
                }],
                shipping_amount: Decimal::ZERO,
                customer_reference: None,
                reference_id: None,
            },
        )
        .expect("quote");
    assert_eq!(quote.total_tax, Decimal::new(825, 2));

    let agent = EconomicAgent::new("agent:sdk:1", "org:sdk", "buyer", "tenant:sdk", "store:sdk");
    let cmd = agent.command("payments.create", "sdk-1", ());
    let exec = ExecutionReceipt::succeeded(&cmd, true);
    let receipt =
        EconomicReceipt::from_execution(&exec).expect("receipt").with_tax(EconomicTaxEvidence {
            jurisdiction: quote.jurisdiction,
            tax_collected: AuthorityAmount::Money(MoneyWire::from(Money::new(
                quote.total_tax,
                CurrencyCode::USD,
            ))),
            taxable_amount: None,
            tax_rate_bps: Some(quote.effective_rate_bps),
            tax_id: None,
            reporting_reference: Some(quote.calculation_id),
        });
    assert!(receipt.signing_hash().is_ok());

    assert!(!backend_capability_matrix().is_empty());
    let readiness = check_postgres_migration_readiness(&["orders", "payments", "tax"]);
    assert!(readiness.ready);
}
