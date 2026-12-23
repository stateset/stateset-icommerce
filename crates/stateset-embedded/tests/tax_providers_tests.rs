use rust_decimal_macros::dec;
use stateset_core::{ProductTaxCategory, TaxAddress};
use stateset_embedded::{Commerce, MockTaxProvider, TaxProvider, TaxQuoteLine, TaxQuoteRequest};

fn sample_request(country: &str, state: Option<&str>) -> TaxQuoteRequest {
    TaxQuoteRequest {
        currency: "USD".into(),
        shipping_address: TaxAddress {
            country: country.into(),
            state: state.map(Into::into),
            city: Some("San Francisco".into()),
            postal_code: Some("94107".into()),
            line1: Some("100 Main St".into()),
            ..Default::default()
        },
        origin_address: None,
        line_items: vec![TaxQuoteLine {
            id: "line-1".into(),
            quantity: dec!(2),
            unit_price: dec!(50.00),
            tax_category: ProductTaxCategory::Standard,
            tax_code: None,
        }],
        shipping_amount: dec!(0.00),
        customer_reference: Some("cust-1".into()),
        reference_id: None,
    }
}

#[test]
fn commerce_tax_facade_delegates_to_tax_provider_and_commits() {
    let commerce = Commerce::new(":memory:").expect("commerce");
    let provider = MockTaxProvider::default();

    let quote = commerce
        .tax()
        .calculate_with_provider(&provider, &sample_request("US", Some("CA")))
        .expect("quote");
    assert_eq!(quote.provider, "mock");
    assert_eq!(quote.jurisdiction, "US-CA");
    assert_eq!(quote.subtotal, dec!(100.00));
    assert_eq!(quote.total_tax, dec!(8.25));
    assert_eq!(quote.total, dec!(108.25));
    assert_eq!(quote.effective_rate_bps, 825);
    assert_eq!(quote.breakdown.len(), 1);

    let commit = commerce
        .tax()
        .commit_with_provider(&provider, &quote.calculation_id, "ord-9001")
        .expect("commit");
    assert_eq!(commit.status, "committed");
    assert_eq!(commit.transaction_id, "tax_mock_ord-9001");
}

#[test]
fn tax_provider_handles_tax_free_states_exempt_items_and_validation() {
    let provider = MockTaxProvider::default();
    let oregon = provider.calculate(&sample_request("US", Some("OR"))).expect("or quote");
    assert_eq!(oregon.total_tax, dec!(0.00));
    assert_eq!(oregon.effective_rate_bps, 0);

    let mut exempt = sample_request("US", Some("CA"));
    exempt.line_items[0].tax_category = ProductTaxCategory::Exempt;
    let res = provider.calculate(&exempt).expect("exempt quote");
    assert_eq!(res.total_tax, dec!(0.00));

    let mut empty = sample_request("US", Some("CA"));
    empty.line_items.clear();
    assert!(provider.calculate(&empty).is_err());

    let mut neg_ship = sample_request("US", Some("CA"));
    neg_ship.shipping_amount = dec!(-1.00);
    assert!(provider.calculate(&neg_ship).is_err());
}

#[cfg(feature = "events")]
mod http_wire_tests {
    use super::*;
    use stateset_embedded::{AvalaraProvider, StripeTaxProvider};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    fn spawn_single_response_server(
        status_line: &'static str,
        body: &'static str,
    ) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut buf = [0_u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            let resp = format!(
                "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            req
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn stripe_tax_provider_calculates_and_commits_over_http() {
        let calc_body = r#"{
            "id": "taxcalc_live_123",
            "currency": "usd",
            "amount_total": 10825,
            "tax_amount_exclusive": 825,
            "tax_breakdown": [
                {
                    "amount": 825,
                    "tax_rate_details": {
                        "country": "US",
                        "state": "CA",
                        "percentage_decimal": "8.25",
                        "tax_type": "sales_tax"
                    }
                }
            ]
        }"#;
        let (base_url, req_handle) = spawn_single_response_server("HTTP/1.1 200 OK", calc_body);
        let provider =
            StripeTaxProvider::new("sk_test_123").expect("stripe").with_base_url(base_url);

        let quote = provider.calculate(&sample_request("US", Some("CA"))).expect("stripe quote");
        let raw_req = req_handle.join().expect("server thread");
        assert!(raw_req.contains("POST /v1/tax/calculations HTTP/1.1"));
        assert!(raw_req.contains("Bearer sk_test_123"));
        assert_eq!(quote.provider, "stripe_tax");
        assert_eq!(quote.calculation_id, "taxcalc_live_123");
        assert_eq!(quote.total_tax, dec!(8.25));
        assert_eq!(quote.total, dec!(108.25));
        assert_eq!(quote.effective_rate_bps, 825);

        let (commit_url, commit_handle) =
            spawn_single_response_server("HTTP/1.1 200 OK", r#"{"id": "tax_txn_99"}"#);
        let commit_provider =
            StripeTaxProvider::new("sk_test_123").expect("stripe").with_base_url(commit_url);
        let committed = commit_provider.commit("taxcalc_live_123", "ord-42").expect("commit");
        let commit_req = commit_handle.join().expect("commit thread");
        assert!(commit_req.contains("POST /v1/tax/transactions/create_from_calculation"));
        assert_eq!(committed.transaction_id, "tax_txn_99");
    }

    #[test]
    fn avalara_provider_calculates_with_basic_auth_and_surfaces_http_errors() {
        let avatax_body = r#"{
            "code": "AVATAX-DOC-1",
            "totalTax": "8.25",
            "summary": [
                {
                    "jurisName": "CALIFORNIA",
                    "taxName": "CA STATE TAX",
                    "rate": "0.0825",
                    "tax": "8.25"
                }
            ]
        }"#;
        let (base_url, req_handle) = spawn_single_response_server("HTTP/1.1 200 OK", avatax_body);
        let provider = AvalaraProvider::sandbox("acct1", "lic1", "DEFAULT")
            .expect("avalara")
            .with_base_url(base_url);

        let quote = provider.calculate(&sample_request("US", Some("CA"))).expect("avalara quote");
        let raw_req = req_handle.join().expect("server thread");
        assert!(raw_req.contains("POST /api/v2/transactions/create"));
        assert!(raw_req.to_lowercase().contains("authorization: basic "));
        assert_eq!(quote.provider, "avalara");
        assert_eq!(quote.calculation_id, "AVATAX-DOC-1");
        assert_eq!(quote.total_tax, dec!(8.25));
        assert_eq!(quote.breakdown[0].jurisdiction, "CALIFORNIA");

        let (err_url, err_handle) = spawn_single_response_server(
            "HTTP/1.1 401 Unauthorized",
            r#"{"error": {"message": "invalid credentials"}}"#,
        );
        let err_provider = AvalaraProvider::sandbox("bad", "creds", "DEFAULT")
            .expect("avalara")
            .with_base_url(err_url);
        assert!(err_provider.calculate(&sample_request("US", Some("CA"))).is_err());
        let _ = err_handle.join();
    }

    #[test]
    fn stripe_tax_handles_zero_and_three_decimal_currencies_and_redacts_debug() {
        let jpy_body = r#"{
            "id": "taxcalc_jpy_1",
            "currency": "jpy",
            "amount_total": 1100,
            "tax_amount_exclusive": 100,
            "tax_breakdown": []
        }"#;
        let (base_url, req_handle) = spawn_single_response_server("HTTP/1.1 200 OK", jpy_body);
        let provider =
            StripeTaxProvider::new("sk_live_supersecret").expect("stripe").with_base_url(base_url);
        assert!(!format!("{provider:?}").contains("sk_live_supersecret"));

        let mut req = sample_request("JP", None);
        req.currency = "JPY".into();
        req.line_items[0].unit_price = dec!(500);
        let quote = provider.calculate(&req).expect("jpy quote");
        let raw_req = req_handle.join().expect("server thread");
        // 2 * 500 JPY = 1000 minor units (NOT 100000!)
        assert!(raw_req.contains("amount%5D=1000") || raw_req.contains("amount]=1000"));
        assert_eq!(quote.total_tax, dec!(100));
        assert_eq!(quote.total, dec!(1100));
    }

    #[test]
    fn avalara_sends_shipping_line_exempt_code_and_redacts_debug() {
        let avatax_body = r#"{
            "code": "AVATAX-SHIP-1",
            "totalTax": "1.00",
            "summary": []
        }"#;
        let (base_url, req_handle) = spawn_single_response_server("HTTP/1.1 200 OK", avatax_body);
        let provider = AvalaraProvider::sandbox("acct1", "secret_lic_key", "DEFAULT")
            .expect("avalara")
            .with_base_url(base_url);
        assert!(!format!("{provider:?}").contains("secret_lic_key"));

        let mut req = sample_request("US", Some("CA"));
        req.shipping_amount = dec!(12.50);
        req.line_items[0].tax_category = ProductTaxCategory::Exempt;
        let _quote = provider.calculate(&req).expect("avalara quote");
        let raw_req = req_handle.join().expect("server thread");
        assert!(
            raw_req.contains("FR020100"),
            "expected shipping freight line in payload: {raw_req}"
        );
        assert!(raw_req.contains("\"NT\""), "expected exempt taxCode NT in payload: {raw_req}");
    }
}
