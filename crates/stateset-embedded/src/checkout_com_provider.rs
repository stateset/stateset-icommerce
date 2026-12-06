//! Checkout.com delayed capture with processor-native payment tokens.
//!
//! Speaks Checkout.com's Payments API (NAS and compatible endpoints) in sandbox
//! (`https://api.sandbox.checkout.com`) or live (`https://api.checkout.com`)
//! mode. Secrets are supplied by the host; nothing in this module reads process
//! environment.

use crate::{PaymentProvider, ProviderCharge, ProviderDecision};
use hmac::{Hmac, Mac};
use reqwest::{Method, blocking::Client};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stateset_core::{CommerceError, Result};

const ZERO_DECIMAL: &[&str] = &[
    "bif", "clp", "djf", "gnf", "jpy", "kmf", "krw", "mga", "pyg", "rwf", "ugx", "uyi", "vnd",
    "vuv", "xaf", "xof", "xpf",
];
const THREE_DECIMAL: &[&str] = &["bhd", "iqd", "jod", "kwd", "lyd", "omr", "tnd"];

/// Convert exact major units to Checkout.com minor units.
///
/// Rejects negative amounts and sub-minor-unit precision rather than rounding.
fn cko_minor_units(amount: Decimal, currency: &str) -> Result<i64> {
    let code = currency.to_ascii_lowercase();
    if amount < Decimal::ZERO {
        return Err(CommerceError::ValidationError("charge amount is negative".into()));
    }
    let scale = if ZERO_DECIMAL.contains(&code.as_str()) {
        1
    } else if THREE_DECIMAL.contains(&code.as_str()) {
        1000
    } else {
        100
    };
    let minor = amount * Decimal::from(scale);
    if minor.fract() != Decimal::ZERO {
        return Err(CommerceError::ValidationError(format!(
            "amount {amount} is finer than the minor unit of {currency}"
        )));
    }
    minor.trunc().to_string().parse::<i64>().map_err(|_| {
        CommerceError::ValidationError(format!("amount {amount} {currency} overflows minor units"))
    })
}

fn fault(message: impl Into<String>) -> CommerceError {
    CommerceError::ExternalServiceError(message.into())
}

fn idempotency_hash(value: &str) -> String {
    // Checkout.com Cko-Idempotency-Key allows up to 50 characters.
    format!("{:x}", Sha256::digest(value.as_bytes()))[..40].to_owned()
}

fn valid_ref(reference: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= 128
        && reference.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn is_soft_decline_code(code: &str) -> bool {
    matches!(
        code,
        "20005" // Do not honour
            | "20051" // Insufficient funds
            | "20054" // Expired card
            | "20061" // Exceeds withdrawal limit
            | "20065" // Exceeds withdrawal frequency
            | "20014" // Invalid card number
            | "card_declined"
            | "insufficient_funds"
            | "do_not_honor"
            | "expired_card"
            | "Declined"
            | "Canceled"
            | "Voided"
            | "Expired"
    )
}

/// Checkout.com Payments API provider (manual/delayed capture).
#[derive(Clone)]
pub struct CheckoutComProvider {
    client: Client,
    origin: String,
    secret_key: String,
    processing_channel_id: Option<String>,
}

impl std::fmt::Debug for CheckoutComProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckoutComProvider")
            .field("origin", &self.origin)
            .field("processing_channel_id", &self.processing_channel_id)
            .finish_non_exhaustive()
    }
}

impl CheckoutComProvider {
    /// Construct a sandbox or live Checkout.com provider.
    pub fn new(secret_key: impl Into<String>, sandbox: bool) -> Result<Self> {
        let secret_key = secret_key.into();
        if secret_key.trim().is_empty() {
            return Err(CommerceError::ValidationError(
                "Checkout.com secret key is required".into(),
            ));
        }
        crate::payment_providers::ensure_tls_provider();
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| fault(format!("checkout.com client: {e}")))?;
        let origin =
            if sandbox { "https://api.sandbox.checkout.com" } else { "https://api.checkout.com" };
        Ok(Self { client, origin: origin.into(), secret_key, processing_channel_id: None })
    }

    /// Attach a Checkout.com NAS processing channel ID (`pc_...`).
    pub fn with_processing_channel_id(mut self, channel_id: impl Into<String>) -> Result<Self> {
        let channel_id = channel_id.into();
        if !valid_ref(&channel_id) {
            return Err(CommerceError::ValidationError(
                "Invalid Checkout.com processing channel ID".into(),
            ));
        }
        self.processing_channel_id = Some(channel_id);
        Ok(self)
    }

    /// Point at a different base URL (tests, mock server).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.origin = base_url.into().trim_end_matches('/').to_owned();
        self
    }

    /// Verify a Checkout.com `Cko-Signature` HMAC-SHA256 webhook signature (hex-encoded).
    pub fn verify_webhook_signature(raw_body: &[u8], signature_header: &str, secret: &str) -> bool {
        if raw_body.is_empty() || signature_header.trim().is_empty() || secret.is_empty() {
            return false;
        }
        let Ok(sig_bytes) = hex::decode(signature_header.trim()) else {
            return false;
        };
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
            return false;
        };
        mac.update(raw_body);
        mac.verify_slice(&sig_bytes).is_ok()
    }

    /// Void an authorized Checkout.com payment (`POST /payments/{id}/voids`).
    pub fn void(&self, reference: &str, idempotency_key: &str) -> Result<ProviderDecision> {
        if !valid_ref(reference) {
            return Err(CommerceError::ValidationError(
                "Invalid Checkout.com payment reference".into(),
            ));
        }
        let body = json!({ "reference": idempotency_hash(idempotency_key) });
        let response = self.request(
            Method::POST,
            &format!("/payments/{reference}/voids"),
            Some(&body),
            Some(&idempotency_hash(&format!("void:{reference}:{idempotency_key}"))),
        )?;
        let action_id = response["action_id"]
            .as_str()
            .filter(|s| valid_ref(s))
            .ok_or_else(|| fault("Checkout.com void response missing action_id"))?;
        Ok(ProviderDecision::Pending { reference: action_id.to_owned() })
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        let mut req = self
            .client
            .request(method, format!("{}{path}", self.origin))
            .bearer_auth(&self.secret_key);
        if let Some(key) = idempotency_key {
            req = req.header("Cko-Idempotency-Key", key);
        }
        if let Some(payload) = body {
            req = req.json(payload);
        }
        let response = req.send().map_err(|e| fault(format!("Checkout.com transport: {e}")))?;
        let status = response.status();
        let text = response.text().map_err(|e| fault(format!("Checkout.com read: {e}")))?;
        let parsed: Option<Value> = serde_json::from_str(&text).ok();

        if !status.is_success() {
            // Definitive payment-method refusals returned as 402/422 are declines, not faults.
            if status.is_client_error() {
                if let Some(ref val) = parsed {
                    if val["error_codes"].as_array().is_some_and(|codes| {
                        !codes.is_empty()
                            && codes.iter().all(|c| c.as_str().is_some_and(is_soft_decline_code))
                    }) {
                        let code =
                            val["error_codes"][0].as_str().unwrap_or("card_declined").to_owned();
                        return Ok(json!({
                            "__cko_declined": true,
                            "code": code,
                            "message": val["error_type"].as_str().unwrap_or("Checkout.com declined the payment"),
                        }));
                    }
                }
            }
            let detail = parsed
                .as_ref()
                .and_then(|v| {
                    v["error_codes"]
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(Value::as_str)
                        .or_else(|| v["error_type"].as_str())
                })
                .unwrap_or("unknown");
            return Err(fault(format!("Checkout.com HTTP {status} on {path}: {detail}")));
        }

        parsed.ok_or_else(|| fault(format!("Checkout.com returned non-JSON body on {path}")))
    }

    fn fetch_payment(&self, reference: &str, currency: &str) -> Result<Value> {
        if !valid_ref(reference) {
            return Err(CommerceError::ValidationError(
                "Invalid Checkout.com payment reference".into(),
            ));
        }
        let response = self.request(Method::GET, &format!("/payments/{reference}"), None, None)?;
        let id = response["id"].as_str().unwrap_or_default();
        let remote_currency = response["currency"].as_str().unwrap_or_default();
        if id != reference || !remote_currency.eq_ignore_ascii_case(currency) {
            return Err(fault("Checkout.com payment does not match reference or currency"));
        }
        if let (Some(channel), Some(remote_channel)) =
            (self.processing_channel_id.as_deref(), response["processing_channel_id"].as_str())
        {
            if remote_channel != channel {
                return Err(fault("Checkout.com payment belongs to another processing channel"));
            }
        }
        Ok(response)
    }

    fn payment_decision(
        response: &Value,
        expected_reference: Option<&str>,
        expected_currency: &str,
        expected_amount: Option<i64>,
    ) -> Result<ProviderDecision> {
        if response["__cko_declined"].as_bool() == Some(true) {
            return Ok(ProviderDecision::Declined {
                code: response["code"].as_str().unwrap_or("card_declined").to_owned(),
                message: response["message"]
                    .as_str()
                    .unwrap_or("Checkout.com declined the payment")
                    .to_owned(),
            });
        }

        let id = response["id"]
            .as_str()
            .filter(|s| valid_ref(s))
            .ok_or_else(|| fault("Checkout.com payment response missing valid id"))?
            .to_owned();

        if expected_reference.is_some_and(|expected_ref| id != expected_ref) {
            return Err(fault("Checkout.com payment id mismatch"));
        }

        if response["currency"]
            .as_str()
            .is_some_and(|remote_currency| !remote_currency.eq_ignore_ascii_case(expected_currency))
        {
            return Err(fault("Checkout.com payment currency mismatch"));
        }

        if let (Some(expected), Some(actual)) = (expected_amount, response["amount"].as_i64()) {
            if actual != expected {
                return Err(fault("Checkout.com payment amount mismatch"));
            }
        }

        let status = response["status"].as_str().unwrap_or_default();
        let approved = response["approved"].as_bool();

        match status {
            "Authorized" | "Card Verified" => {
                if approved == Some(false) {
                    return Ok(Self::decline_from_body(response, "card_declined"));
                }
                Ok(ProviderDecision::Authorized { reference: id })
            }
            "Captured" | "Paid" => {
                if let (Some(expected), Some(captured)) =
                    (expected_amount, response["balances"]["total_captured"].as_i64())
                {
                    if captured != expected {
                        return Err(fault(
                            "Checkout.com captured balance differs from expected amount",
                        ));
                    }
                }
                Ok(ProviderDecision::Captured { reference: id })
            }
            "Partially Captured" => {
                if expected_amount.is_some_and(|expected| {
                    response["balances"]["total_captured"].as_i64() == Some(expected)
                }) {
                    return Ok(ProviderDecision::Captured { reference: id });
                }
                Err(fault("Checkout.com payment is only partially captured"))
            }
            "Pending" => {
                let redirect = response["_links"]["redirect"]["href"].as_str().map(str::to_owned);
                if redirect.is_some() {
                    Ok(ProviderDecision::RequiresAction { reference: id, action_url: redirect })
                } else {
                    Ok(ProviderDecision::Pending { reference: id })
                }
            }
            "Declined" | "Canceled" | "Voided" | "Expired" => {
                Ok(Self::decline_from_body(response, status))
            }
            _ if approved == Some(false) => Ok(Self::decline_from_body(response, "card_declined")),
            _ => Err(fault(format!("Unrecognized Checkout.com payment status: {status}"))),
        }
    }

    fn decline_from_body(response: &Value, fallback_code: &str) -> ProviderDecision {
        let raw_code = response["response_code"].as_str().unwrap_or(fallback_code);
        let code = match raw_code {
            "20051" => "insufficient_funds",
            "20005" | "Declined" => "card_declined",
            "Canceled" | "Voided" => "canceled",
            other => other,
        };
        let message = response["response_summary"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("Checkout.com declined the payment")
            .to_owned();
        ProviderDecision::Declined { code: code.to_owned(), message }
    }

    fn submit_capture(
        &self,
        reference: &str,
        requested: Option<Decimal>,
        expected_hold: Option<Decimal>,
        currency: &str,
    ) -> Result<ProviderDecision> {
        let current_payment = self.fetch_payment(reference, currency)?;
        let held = current_payment["amount"]
            .as_i64()
            .ok_or_else(|| fault("Missing Checkout.com payment amount"))?;
        let requested_units = requested.map(|a| cko_minor_units(a, currency)).transpose()?;
        if let Some(expected) = expected_hold {
            let expected_units = cko_minor_units(expected, currency)?;
            if expected_units != held {
                return Err(fault("Checkout.com authorization differs from local payment amount"));
            }
        }

        let current_decision = Self::payment_decision(
            &current_payment,
            Some(reference),
            currency,
            requested_units.or(Some(held)),
        )?;
        if !matches!(current_decision, ProviderDecision::Authorized { .. }) {
            return Ok(current_decision);
        }

        let capture_units = requested_units.unwrap_or(held);
        if capture_units <= 0 || capture_units > held {
            return Err(CommerceError::ValidationError(
                "Invalid Checkout.com capture amount".into(),
            ));
        }

        let idem = idempotency_hash(&format!("capture:{reference}:{capture_units}"));
        let body = json!({
            "amount": capture_units,
            "reference": idem,
        });
        let capture_reply = self.request(
            Method::POST,
            &format!("/payments/{reference}/captures"),
            Some(&body),
            Some(&idem),
        )?;

        if capture_reply["__cko_declined"].as_bool() == Some(true) {
            return Self::payment_decision(&capture_reply, None, currency, None);
        }

        // Checkout.com capture returns HTTP 202 with `action_id`; only mark
        // Captured immediately when the processor explicitly reports settlement.
        if matches!(capture_reply["status"].as_str(), Some("Captured" | "Paid")) {
            return Ok(ProviderDecision::Captured { reference: reference.to_owned() });
        }
        let action_id = capture_reply["action_id"]
            .as_str()
            .filter(|s| valid_ref(s))
            .ok_or_else(|| fault("Checkout.com capture response missing action_id"))?;
        let _ = action_id;
        Ok(ProviderDecision::Pending { reference: reference.to_owned() })
    }
}

impl PaymentProvider for CheckoutComProvider {
    fn name(&self) -> &'static str {
        "checkout_com"
    }

    fn authorize(&self, charge: &ProviderCharge) -> Result<ProviderDecision> {
        let token =
            charge.payment_method.as_deref().filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                CommerceError::ValidationError(
                    "Checkout.com requires a tokenized payment method (tok_... or src_...)".into(),
                )
            })?;
        let units = cko_minor_units(charge.amount, &charge.currency)?;
        let source = if token.starts_with("src_") {
            json!({ "type": "id", "id": token })
        } else {
            json!({ "type": "token", "token": token })
        };
        let mut body = json!({
            "source": source,
            "amount": units,
            "currency": charge.currency.to_ascii_uppercase(),
            "capture": false,
            "reference": idempotency_hash(&charge.idempotency_key),
            "metadata": {
                "stateset_request": charge.idempotency_key,
            },
        });
        if let Some(ref channel_id) = self.processing_channel_id {
            body["processing_channel_id"] = json!(channel_id);
        }
        if let Some(ref desc) = charge.description {
            body["description"] = json!(desc);
        }
        let response = self.request(
            Method::POST,
            "/payments",
            Some(&body),
            Some(&idempotency_hash(&charge.idempotency_key)),
        )?;
        Self::payment_decision(&response, None, &charge.currency, Some(units))
    }

    fn lookup_authorization(
        &self,
        reference: &str,
        charge: &ProviderCharge,
    ) -> Result<ProviderDecision> {
        let payment = self.fetch_payment(reference, &charge.currency)?;
        let expected = cko_minor_units(charge.amount, &charge.currency)?;
        Self::payment_decision(&payment, Some(reference), &charge.currency, Some(expected))
    }

    fn lookup_owned_authorization(
        &self,
        reference: &str,
        charge: &ProviderCharge,
    ) -> Result<ProviderDecision> {
        let payment = self.fetch_payment(reference, &charge.currency)?;
        let expected_hash = idempotency_hash(&charge.idempotency_key);
        let owner_matches = payment["metadata"]["stateset_request"]
            .as_str()
            .is_some_and(|v| v == charge.idempotency_key)
            || payment["reference"].as_str().is_some_and(|v| v == expected_hash);
        if !owner_matches {
            return Err(CommerceError::ValidationError(
                "Checkout.com payment belongs to another request".into(),
            ));
        }
        let expected = cko_minor_units(charge.amount, &charge.currency)?;
        Self::payment_decision(&payment, Some(reference), &charge.currency, Some(expected))
    }

    fn capture(
        &self,
        reference: &str,
        amount: Option<Decimal>,
        currency: &str,
    ) -> Result<ProviderDecision> {
        self.submit_capture(reference, amount, None, currency)
    }

    fn capture_full(
        &self,
        reference: &str,
        expected: Decimal,
        currency: &str,
    ) -> Result<ProviderDecision> {
        self.submit_capture(reference, None, Some(expected), currency)
    }

    fn refund(
        &self,
        reference: &str,
        amount: Option<Decimal>,
        currency: &str,
        idempotency_key: &str,
    ) -> Result<ProviderDecision> {
        let payment = self.fetch_payment(reference, currency)?;
        let units = match amount {
            Some(a) => cko_minor_units(a, currency)?,
            None => payment["balances"]["available_to_refund"]
                .as_i64()
                .or_else(|| payment["amount"].as_i64())
                .ok_or_else(|| fault("Missing Checkout.com refundable amount"))?,
        };
        if units <= 0 {
            return Err(CommerceError::ValidationError("No Checkout.com amount to refund".into()));
        }
        let idem = idempotency_hash(idempotency_key);
        let body = json!({
            "amount": units,
            "reference": idem,
        });
        let response = self.request(
            Method::POST,
            &format!("/payments/{reference}/refunds"),
            Some(&body),
            Some(&idem),
        )?;
        if response["__cko_declined"].as_bool() == Some(true) {
            return Self::payment_decision(&response, None, currency, None);
        }
        let action_id = response["action_id"]
            .as_str()
            .filter(|s| valid_ref(s))
            .ok_or_else(|| fault("Checkout.com refund response missing action_id"))?
            .to_owned();
        if response["approved"].as_bool() == Some(true)
            && response["status"].as_str() == Some("Refunded")
        {
            return Ok(ProviderDecision::Captured { reference: action_id });
        }
        Ok(ProviderDecision::Pending { reference: action_id })
    }

    fn lookup_refund(
        &self,
        refund: &str,
        payment: &str,
        amount: Decimal,
        currency: &str,
    ) -> Result<ProviderDecision> {
        if !valid_ref(refund) || !valid_ref(payment) {
            return Err(CommerceError::ValidationError(
                "Invalid Checkout.com refund or payment reference".into(),
            ));
        }
        // Confirm payment exists and currency matches before trusting the action list.
        let _ = self.fetch_payment(payment, currency)?;
        let expected_units = cko_minor_units(amount, currency)?;
        let actions =
            self.request(Method::GET, &format!("/payments/{payment}/actions"), None, None)?;
        let list = actions
            .as_array()
            .ok_or_else(|| fault("Checkout.com payment actions response was not an array"))?;
        let Some(action) = list.iter().find(|entry| entry["id"].as_str() == Some(refund)) else {
            return Ok(ProviderDecision::Pending { reference: refund.to_owned() });
        };
        if action["type"].as_str() != Some("Refund") {
            return Err(fault("Checkout.com action is not a Refund"));
        }
        if action["amount"].as_i64() != Some(expected_units) {
            return Err(fault("Checkout.com refund amount differs from local refund"));
        }
        if action["currency"]
            .as_str()
            .is_some_and(|action_currency| !action_currency.eq_ignore_ascii_case(currency))
        {
            return Err(fault("Checkout.com refund currency differs from local refund"));
        }
        match action["approved"].as_bool() {
            Some(true) => Ok(ProviderDecision::Captured { reference: refund.to_owned() }),
            Some(false) => Ok(Self::decline_from_body(action, "refund_declined")),
            None => Ok(ProviderDecision::Pending { reference: refund.to_owned() }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn cko_minor_units_handles_zero_two_and_three_decimal_currencies() {
        assert_eq!(cko_minor_units(dec!(19.99), "USD").unwrap(), 1999);
        assert_eq!(cko_minor_units(dec!(2000), "JPY").unwrap(), 2000);
        assert_eq!(cko_minor_units(dec!(12.345), "KWD").unwrap(), 12345);
        assert!(cko_minor_units(dec!(19.995), "USD").is_err());
        assert!(cko_minor_units(dec!(-1), "USD").is_err());
    }

    #[test]
    fn checkout_com_webhook_signature_verification() {
        let secret = "whsec_cko_test_secret";
        let payload = br#"{"id":"evt_1","type":"payment_captured","data":{"id":"pay_1"}}"#;
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(payload);
        let sig = hex::encode(mac.finalize().into_bytes());

        assert!(CheckoutComProvider::verify_webhook_signature(payload, &sig, secret));
        assert!(CheckoutComProvider::verify_webhook_signature(
            payload,
            &sig.to_uppercase(),
            secret
        ));
        assert!(!CheckoutComProvider::verify_webhook_signature(payload, "deadbeef", secret));
        assert!(!CheckoutComProvider::verify_webhook_signature(payload, &sig, "wrong"));
        assert!(!CheckoutComProvider::verify_webhook_signature(b"", &sig, secret));
    }

    #[test]
    fn checkout_com_authorize_capture_refund_and_reconcile_roundtrip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let owner_for_server = idempotency_hash("cko-attempt-1");

        let worker = std::thread::spawn(move || {
            let steps: Vec<(&str, &str, u16, Value)> = vec![
                (
                    "POST",
                    "/payments",
                    201,
                    json!({
                        "id": "pay_cko_1",
                        "status": "Authorized",
                        "approved": true,
                        "amount": 1525,
                        "currency": "USD",
                        "processing_channel_id": "pc_test_1",
                        "reference": owner_for_server,
                        "metadata": { "stateset_request": "cko-attempt-1" }
                    }),
                ),
                (
                    "GET",
                    "/payments/pay_cko_1",
                    200,
                    json!({
                        "id": "pay_cko_1",
                        "status": "Authorized",
                        "approved": true,
                        "amount": 1525,
                        "currency": "USD",
                        "processing_channel_id": "pc_test_1",
                        "reference": owner_for_server,
                        "metadata": { "stateset_request": "cko-attempt-1" }
                    }),
                ),
                (
                    "GET",
                    "/payments/pay_cko_1",
                    200,
                    json!({
                        "id": "pay_cko_1",
                        "status": "Authorized",
                        "approved": true,
                        "amount": 1525,
                        "currency": "USD",
                        "processing_channel_id": "pc_test_1"
                    }),
                ),
                (
                    "POST",
                    "/payments/pay_cko_1/captures",
                    202,
                    json!({ "action_id": "act_cap_1", "reference": "cap-ref" }),
                ),
                (
                    "GET",
                    "/payments/pay_cko_1",
                    200,
                    json!({
                        "id": "pay_cko_1",
                        "status": "Captured",
                        "approved": true,
                        "amount": 1525,
                        "currency": "USD",
                        "balances": { "total_captured": 1525, "available_to_refund": 1525 }
                    }),
                ),
                (
                    "GET",
                    "/payments/pay_cko_1",
                    200,
                    json!({
                        "id": "pay_cko_1",
                        "status": "Captured",
                        "approved": true,
                        "amount": 1525,
                        "currency": "USD",
                        "balances": { "total_captured": 1525, "available_to_refund": 1525 }
                    }),
                ),
                (
                    "POST",
                    "/payments/pay_cko_1/refunds",
                    202,
                    json!({ "action_id": "act_ref_1", "reference": "ref-ref" }),
                ),
                (
                    "GET",
                    "/payments/pay_cko_1",
                    200,
                    json!({
                        "id": "pay_cko_1",
                        "status": "Captured",
                        "approved": true,
                        "amount": 1525,
                        "currency": "USD"
                    }),
                ),
                (
                    "GET",
                    "/payments/pay_cko_1/actions",
                    200,
                    json!([
                        {
                            "id": "act_ref_1",
                            "type": "Refund",
                            "amount": 250,
                            "approved": true,
                            "response_code": "10000",
                            "response_summary": "Approved"
                        }
                    ]),
                ),
            ];

            for (verb, path, status, reply) in steps {
                let mut line = String::new();
                let mut reader = loop {
                    let (stream, _) = listener.accept().unwrap();
                    let mut reader = BufReader::new(stream);
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line.trim() == "GET / HTTP/1.1" {
                        reader
                            .get_mut()
                            .write_all(
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            )
                            .unwrap();
                        continue;
                    }
                    break reader;
                };
                assert_eq!(line.trim(), format!("{verb} {path} HTTP/1.1"));
                let mut len = 0usize;
                let mut auth_seen = false;
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    if lower.starts_with("authorization: bearer sk_sbox_test") {
                        auth_seen = true;
                    }
                }
                assert!(auth_seen, "missing bearer auth header");
                let mut buf = vec![0u8; len];
                reader.read_exact(&mut buf).unwrap();
                if path == "/payments" {
                    let body: Value = serde_json::from_slice(&buf).unwrap();
                    assert_eq!(body["capture"], false);
                    assert_eq!(body["amount"], 1525);
                    assert_eq!(body["currency"], "USD");
                    assert_eq!(body["source"]["type"], "token");
                    assert_eq!(body["source"]["token"], "tok_test_visa");
                    assert_eq!(body["processing_channel_id"], "pc_test_1");
                }
                let text = reply.to_string();
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{text}",
                    text.len()
                )
                .unwrap();
            }
        });

        let provider = CheckoutComProvider::new("sk_sbox_test", true)
            .unwrap()
            .with_processing_channel_id("pc_test_1")
            .unwrap()
            .with_base_url(origin);

        let charge = ProviderCharge {
            amount: dec!(15.25),
            currency: "USD".into(),
            payment_method: Some("tok_test_visa".into()),
            idempotency_key: "cko-attempt-1".into(),
            description: Some("Order 1".into()),
        };

        assert_eq!(
            provider.authorize(&charge).unwrap(),
            ProviderDecision::Authorized { reference: "pay_cko_1".into() }
        );
        assert_eq!(
            provider.lookup_owned_authorization("pay_cko_1", &charge).unwrap(),
            ProviderDecision::Authorized { reference: "pay_cko_1".into() }
        );
        assert_eq!(
            provider.capture_full("pay_cko_1", dec!(15.25), "USD").unwrap(),
            ProviderDecision::Pending { reference: "pay_cko_1".into() }
        );
        assert_eq!(
            provider.lookup_authorization("pay_cko_1", &charge).unwrap(),
            ProviderDecision::Captured { reference: "pay_cko_1".into() }
        );
        assert_eq!(
            provider.refund("pay_cko_1", Some(dec!(2.50)), "USD", "ref-1").unwrap(),
            ProviderDecision::Pending { reference: "act_ref_1".into() }
        );
        assert_eq!(
            provider.lookup_refund("act_ref_1", "pay_cko_1", dec!(2.50), "USD").unwrap(),
            ProviderDecision::Captured { reference: "act_ref_1".into() }
        );

        worker.join().unwrap();
    }

    #[test]
    fn checkout_com_declines_and_3ds_redirect_map_cleanly() {
        let declined = json!({
            "id": "pay_declined",
            "status": "Declined",
            "approved": false,
            "amount": 1000,
            "currency": "USD",
            "response_code": "20051",
            "response_summary": "Insufficient Funds"
        });
        assert_eq!(
            CheckoutComProvider::payment_decision(&declined, None, "USD", Some(1000)).unwrap(),
            ProviderDecision::Declined {
                code: "insufficient_funds".into(),
                message: "Insufficient Funds".into(),
            }
        );

        let pending_3ds = json!({
            "id": "pay_3ds",
            "status": "Pending",
            "amount": 1000,
            "currency": "USD",
            "_links": {
                "redirect": { "href": "https://3ds.checkout.com/challenge/123" }
            }
        });
        assert_eq!(
            CheckoutComProvider::payment_decision(&pending_3ds, None, "USD", Some(1000)).unwrap(),
            ProviderDecision::RequiresAction {
                reference: "pay_3ds".into(),
                action_url: Some("https://3ds.checkout.com/challenge/123".into()),
            }
        );
    }
}
