//! Adyen Checkout API v71 delayed capture with processor-native encrypted card /
//! stored payment method tokens.
//!
//! Speaks Adyen Checkout v71 in test (`https://checkout-test.adyen.com/v71`) or
//! live (`https://{live_prefix}-checkout-live.adyenpayments.com/checkout/v71`)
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

/// Convert exact major units to Adyen minor units.
///
/// Rejects negative amounts and sub-minor-unit precision rather than rounding.
fn adyen_minor_units(amount: Decimal, currency: &str) -> Result<i64> {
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

fn idempotency_key(value: &str) -> String {
    // Adyen Idempotency-Key accepts up to 64 characters; hash deterministically.
    format!("{:x}", Sha256::digest(value.as_bytes()))[..40].to_owned()
}

fn valid_ref(reference: &str) -> bool {
    !reference.is_empty()
        && reference.len() <= 128
        && reference.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

fn valid_live_prefix(prefix: &str) -> bool {
    !prefix.is_empty()
        && prefix.len() <= 128
        && prefix.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

fn escape_adyen_hmac_part(part: &str) -> String {
    part.replace('\\', "\\\\").replace(':', "\\:")
}

/// Standard RFC 4648 Base64 encoding for 32-byte HMAC digests without adding a crate dependency.
fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
        let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn parse_payment_method(raw: &str) -> Result<Value> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CommerceError::ValidationError(
            "Adyen requires an encrypted paymentMethod JSON payload or storedPaymentMethodId"
                .into(),
        ));
    }
    if trimmed.starts_with('{') {
        let value: Value = serde_json::from_str(trimmed).map_err(|_| {
            CommerceError::ValidationError("Invalid Adyen paymentMethod JSON".into())
        })?;
        let obj = value.as_object().ok_or_else(|| {
            CommerceError::ValidationError("Adyen paymentMethod must be a JSON object".into())
        })?;
        // Refuse raw unencrypted card data (PCI DSS boundary).
        for forbidden in ["number", "cardNumber", "cvc", "cvv", "expiryMonth", "expiryYear"] {
            if obj.contains_key(forbidden) {
                return Err(CommerceError::ValidationError(
                    "Never send raw card data; use Adyen encrypted card fields or storedPaymentMethodId"
                        .into(),
                ));
            }
        }
        if !obj.contains_key("type") {
            return Err(CommerceError::ValidationError(
                "Adyen paymentMethod object must include a `type` field".into(),
            ));
        }
        return Ok(value);
    }
    Ok(json!({
        "type": "scheme",
        "storedPaymentMethodId": trimmed,
    }))
}

fn normalize_refusal_code(
    result_code: &str,
    refusal_code: Option<&str>,
    reason: Option<&str>,
) -> String {
    if let Some(rc) = refusal_code {
        match rc {
            "2" | "12" => return "insufficient_funds".into(),
            "0" | "3" | "4" | "5" | "6" | "7" | "8" | "14" | "15" | "17" => {
                return "card_declined".into();
            }
            _ => {}
        }
    }
    if let Some(r) = reason {
        let lower = r.to_ascii_lowercase();
        if lower.contains("not enough balance") || lower.contains("insufficient") {
            return "insufficient_funds".into();
        }
        if lower.contains("refused") || lower.contains("declined") || lower.contains("expired") {
            return "card_declined".into();
        }
    }
    match result_code {
        "Refused" => "card_declined".into(),
        "Cancelled" => "canceled".into(),
        other => other.to_ascii_lowercase(),
    }
}

/// Adyen Checkout API v71 provider (manual/delayed capture).
#[derive(Clone)]
pub struct AdyenProvider {
    client: Client,
    origin: String,
    api_key: String,
    merchant_account: String,
    return_url: Option<String>,
    shopper_reference: Option<String>,
    sandbox: bool,
    live_prefix: Option<String>,
}

impl std::fmt::Debug for AdyenProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdyenProvider")
            .field("origin", &self.origin)
            .field("merchant_account", &self.merchant_account)
            .field("sandbox", &self.sandbox)
            .finish_non_exhaustive()
    }
}

impl AdyenProvider {
    /// Construct a sandbox or live Adyen Checkout v71 client.
    ///
    /// For live mode (`sandbox = false`), call [`Self::with_live_prefix`] (or
    /// [`Self::with_base_url`]) before dispatching requests — Adyen requires a
    /// merchant-specific live URL prefix.
    pub fn new(
        api_key: impl Into<String>,
        merchant_account: impl Into<String>,
        sandbox: bool,
    ) -> Result<Self> {
        let api_key = api_key.into();
        let merchant_account = merchant_account.into();
        if api_key.trim().is_empty() || merchant_account.trim().is_empty() {
            return Err(CommerceError::ValidationError(
                "Adyen API key and merchant account are required".into(),
            ));
        }
        crate::payment_providers::ensure_tls_provider();
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| fault(format!("adyen client: {e}")))?;
        let origin =
            if sandbox { "https://checkout-test.adyen.com/v71".into() } else { String::new() };
        Ok(Self {
            client,
            origin,
            api_key,
            merchant_account,
            return_url: None,
            shopper_reference: None,
            sandbox,
            live_prefix: None,
        })
    }

    /// Configure the Adyen live URL prefix (`https://{prefix}-checkout-live.adyenpayments.com/checkout/v71`).
    pub fn with_live_prefix(mut self, prefix: impl Into<String>) -> Result<Self> {
        let prefix = prefix.into();
        if !valid_live_prefix(&prefix) {
            return Err(CommerceError::ValidationError("Invalid Adyen live URL prefix".into()));
        }
        if !self.sandbox {
            self.origin = format!("https://{prefix}-checkout-live.adyenpayments.com/checkout/v71");
        }
        self.live_prefix = Some(prefix);
        Ok(self)
    }

    /// Configure the shopper return URL for 3-D Secure / redirect flows.
    pub fn with_return_url(mut self, return_url: impl Into<String>) -> Self {
        self.return_url = Some(return_url.into());
        self
    }

    /// Configure the shopper reference required when reusing stored payment methods.
    pub fn with_shopper_reference(mut self, shopper_reference: impl Into<String>) -> Self {
        self.shopper_reference = Some(shopper_reference.into());
        self
    }

    /// Point at a different base URL (tests, mock server).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.origin = base_url.into().trim_end_matches('/').to_owned();
        self
    }

    /// Verify an Adyen `NotificationRequestItem` HMAC-SHA256 webhook signature.
    ///
    /// Implements Adyen's official colon-delimited escaped signing payload:
    /// `pspReference:originalReference:merchantAccountCode:merchantReference:value:currency:eventCode:success`
    pub fn verify_webhook_hmac(item: &Value, hmac_key_hex: &str) -> bool {
        let Some(expected_sig) = item["additionalData"]["hmacSignature"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return false;
        };
        let Ok(key_bytes) = hex::decode(hmac_key_hex.trim()) else {
            return false;
        };
        if key_bytes.is_empty() {
            return false;
        }
        let amount_value = item["amount"]["value"]
            .as_i64()
            .map(|n| n.to_string())
            .or_else(|| item["amount"]["value"].as_str().map(str::to_owned))
            .unwrap_or_default();
        let success = match &item["success"] {
            Value::Bool(b) => b.to_string(),
            Value::String(s) => s.clone(),
            _ => String::new(),
        };
        let parts = [
            item["pspReference"].as_str().unwrap_or_default(),
            item["originalReference"].as_str().unwrap_or_default(),
            item["merchantAccountCode"].as_str().unwrap_or_default(),
            item["merchantReference"].as_str().unwrap_or_default(),
            amount_value.as_str(),
            item["amount"]["currency"].as_str().unwrap_or_default(),
            item["eventCode"].as_str().unwrap_or_default(),
            success.as_str(),
        ];
        let payload = parts.iter().map(|p| escape_adyen_hmac_part(p)).collect::<Vec<_>>().join(":");
        let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(&key_bytes) else {
            return false;
        };
        mac.update(payload.as_bytes());
        let computed = base64_encode(&mac.finalize().into_bytes());
        constant_time_eq(computed.as_bytes(), expected_sig.as_bytes())
    }

    /// Cancel an authorized Adyen payment (`POST /payments/{pspReference}/cancels`).
    pub fn cancel(&self, reference: &str, idempotency: &str) -> Result<ProviderDecision> {
        if !valid_ref(reference) {
            return Err(CommerceError::ValidationError("Invalid Adyen pspReference".into()));
        }
        let idem = idempotency_key(&format!("cancel:{reference}:{idempotency}"));
        let body = json!({
            "merchantAccount": self.merchant_account,
            "reference": idem,
        });
        let response =
            self.request(Method::POST, &format!("/payments/{reference}/cancels"), &body, &idem)?;
        self.verify_modification_envelope(&response, reference, None, None)?;
        let cancel_ref = response["pspReference"]
            .as_str()
            .filter(|s| valid_ref(s))
            .ok_or_else(|| fault("Adyen cancel response missing pspReference"))?;
        Ok(ProviderDecision::Pending { reference: cancel_ref.to_owned() })
    }

    /// Submit additional 3DS2 / redirect details (`POST /payments/details`).
    pub fn submit_details(
        &self,
        details: Value,
        payment_data: Option<&str>,
        idempotency: &str,
    ) -> Result<ProviderDecision> {
        let mut body = json!({ "details": details });
        if let Some(pd) = payment_data {
            body["paymentData"] = json!(pd);
        }
        let response =
            self.request(Method::POST, "/payments/details", &body, &idempotency_key(idempotency))?;
        Self::payment_decision(&response, None, None)
    }

    fn request(&self, method: Method, path: &str, body: &Value, idem: &str) -> Result<Value> {
        if self.origin.is_empty() {
            return Err(CommerceError::ValidationError(
                "Adyen live mode requires with_live_prefix(...) or with_base_url(...)".into(),
            ));
        }
        let response = self
            .client
            .request(method, format!("{}{path}", self.origin))
            .header("X-API-Key", &self.api_key)
            .header("Idempotency-Key", idem)
            .json(body)
            .send()
            .map_err(|e| fault(format!("Adyen transport: {e}")))?;
        let status = response.status();
        let text = response.text().map_err(|e| fault(format!("Adyen read: {e}")))?;
        let parsed: Option<Value> = serde_json::from_str(&text).ok();
        if !status.is_success() {
            let detail = parsed
                .as_ref()
                .and_then(|v| {
                    v["message"]
                        .as_str()
                        .or_else(|| v["errorCode"].as_str())
                        .or_else(|| v["detail"].as_str())
                })
                .unwrap_or("unknown");
            return Err(fault(format!("Adyen HTTP {status} on {path}: {detail}")));
        }
        parsed.ok_or_else(|| fault(format!("Adyen returned non-JSON body on {path}")))
    }

    fn verify_modification_envelope(
        &self,
        response: &Value,
        payment_reference: &str,
        expected_amount: Option<i64>,
        expected_currency: Option<&str>,
    ) -> Result<()> {
        if response["merchantAccount"].as_str().is_some_and(|m| m != self.merchant_account) {
            return Err(fault("Adyen modification merchantAccount mismatch"));
        }
        if response["paymentPspReference"].as_str().is_some_and(|p| p != payment_reference) {
            return Err(fault("Adyen modification paymentPspReference mismatch"));
        }
        if expected_amount
            .is_some_and(|expected| response["amount"]["value"].as_i64() != Some(expected))
        {
            return Err(fault("Adyen modification amount differs from requested amount"));
        }
        if expected_currency.is_some_and(|currency| {
            !response["amount"]["currency"]
                .as_str()
                .is_some_and(|c| c.eq_ignore_ascii_case(currency))
        }) {
            return Err(fault("Adyen modification currency differs from requested currency"));
        }
        Ok(())
    }

    fn payment_decision(
        response: &Value,
        expected_amount: Option<i64>,
        expected_currency: Option<&str>,
    ) -> Result<ProviderDecision> {
        if let (Some(expected), Some(actual)) =
            (expected_amount, response["amount"]["value"].as_i64())
        {
            if actual != expected {
                return Err(fault("Adyen payment amount mismatch"));
            }
        }
        if let (Some(currency), Some(actual_currency)) =
            (expected_currency, response["amount"]["currency"].as_str())
        {
            if !actual_currency.eq_ignore_ascii_case(currency) {
                return Err(fault("Adyen payment currency mismatch"));
            }
        }

        let result_code = response["resultCode"]
            .as_str()
            .ok_or_else(|| fault("Adyen response missing resultCode"))?;
        let psp_reference = response["pspReference"].as_str().filter(|s| valid_ref(s));

        match result_code {
            "Authorised" => {
                let reference = psp_reference
                    .ok_or_else(|| fault("Adyen Authorised response missing valid pspReference"))?;
                Ok(ProviderDecision::Authorized { reference: reference.to_owned() })
            }
            "RedirectShopper" | "IdentifyShopper" | "ChallengeShopper" | "PresentToShopper"
            | "Await" => {
                let reference = psp_reference
                    .or_else(|| response["merchantReference"].as_str().filter(|s| valid_ref(s)))
                    .unwrap_or("adyen_action")
                    .to_owned();
                let action_url = response["action"]["url"].as_str().map(str::to_owned);
                Ok(ProviderDecision::RequiresAction { reference, action_url })
            }
            "Pending" | "Received" => {
                let reference = psp_reference
                    .ok_or_else(|| fault("Adyen Pending response missing valid pspReference"))?;
                Ok(ProviderDecision::Pending { reference: reference.to_owned() })
            }
            "Refused" | "Cancelled" | "Error" => {
                let refusal_code = response["refusalReasonCode"].as_str();
                let refusal_reason = response["refusalReason"].as_str();
                let code = normalize_refusal_code(result_code, refusal_code, refusal_reason);
                let message =
                    refusal_reason.filter(|s| !s.is_empty()).unwrap_or(result_code).to_owned();
                Ok(ProviderDecision::Declined { code, message })
            }
            other => Err(fault(format!("Unrecognized Adyen resultCode: {other}"))),
        }
    }

    fn submit_capture(
        &self,
        reference: &str,
        amount: Decimal,
        currency: &str,
    ) -> Result<ProviderDecision> {
        if !valid_ref(reference) {
            return Err(CommerceError::ValidationError("Invalid Adyen pspReference".into()));
        }
        let units = adyen_minor_units(amount, currency)?;
        if units <= 0 {
            return Err(CommerceError::ValidationError(
                "Adyen capture amount must be positive".into(),
            ));
        }
        let idem = idempotency_key(&format!("capture:{reference}:{units}"));
        let body = json!({
            "merchantAccount": self.merchant_account,
            "amount": {
                "currency": currency.to_ascii_uppercase(),
                "value": units,
            },
            "reference": idem,
        });
        let response =
            self.request(Method::POST, &format!("/payments/{reference}/captures"), &body, &idem)?;
        self.verify_modification_envelope(&response, reference, Some(units), Some(currency))?;
        let _capture_ref = response["pspReference"]
            .as_str()
            .filter(|s| valid_ref(s))
            .ok_or_else(|| fault("Adyen capture response missing pspReference"))?;
        match response["status"].as_str() {
            Some("captured" | "completed") => {
                Ok(ProviderDecision::Captured { reference: reference.to_owned() })
            }
            Some("received") => Ok(ProviderDecision::Pending { reference: reference.to_owned() }),
            other => Err(fault(format!("Unexpected Adyen capture status: {other:?}"))),
        }
    }
}

impl PaymentProvider for AdyenProvider {
    fn name(&self) -> &'static str {
        "adyen"
    }

    fn authorize(&self, charge: &ProviderCharge) -> Result<ProviderDecision> {
        let raw_method = charge.payment_method.as_deref().ok_or_else(|| {
            CommerceError::ValidationError(
                "Adyen requires an encrypted paymentMethod JSON payload or storedPaymentMethodId"
                    .into(),
            )
        })?;
        let payment_method = parse_payment_method(raw_method)?;
        let units = adyen_minor_units(charge.amount, &charge.currency)?;
        let idem = idempotency_key(&charge.idempotency_key);
        let mut body = json!({
            "merchantAccount": self.merchant_account,
            "amount": {
                "currency": charge.currency.to_ascii_uppercase(),
                "value": units,
            },
            "reference": idem,
            "paymentMethod": payment_method,
            "additionalData": {
                "manualCapture": "true",
            },
            "metadata": {
                "stateset_request": charge.idempotency_key,
            },
        });
        if let Some(ref return_url) = self.return_url {
            body["returnUrl"] = json!(return_url);
        }
        if let Some(ref shopper_reference) = self.shopper_reference {
            body["shopperReference"] = json!(shopper_reference);
        }
        if let Some(ref desc) = charge.description {
            body["shopperStatement"] = json!(desc);
        }
        let response = self.request(Method::POST, "/payments", &body, &idem)?;
        Self::payment_decision(&response, Some(units), Some(&charge.currency))
    }

    fn capture(
        &self,
        reference: &str,
        amount: Option<Decimal>,
        currency: &str,
    ) -> Result<ProviderDecision> {
        let amount = amount.ok_or_else(|| {
            CommerceError::ValidationError(
                "Adyen capture requires an explicit amount; use capture_full or supply amount"
                    .into(),
            )
        })?;
        self.submit_capture(reference, amount, currency)
    }

    fn capture_full(
        &self,
        reference: &str,
        expected: Decimal,
        currency: &str,
    ) -> Result<ProviderDecision> {
        self.submit_capture(reference, expected, currency)
    }

    fn refund(
        &self,
        reference: &str,
        amount: Option<Decimal>,
        currency: &str,
        idempotency: &str,
    ) -> Result<ProviderDecision> {
        if !valid_ref(reference) {
            return Err(CommerceError::ValidationError("Invalid Adyen pspReference".into()));
        }
        let amount = amount.ok_or_else(|| {
            CommerceError::ValidationError("Adyen refund requires an explicit amount".into())
        })?;
        let units = adyen_minor_units(amount, currency)?;
        if units <= 0 {
            return Err(CommerceError::ValidationError(
                "Adyen refund amount must be positive".into(),
            ));
        }
        let idem = idempotency_key(idempotency);
        let body = json!({
            "merchantAccount": self.merchant_account,
            "amount": {
                "currency": currency.to_ascii_uppercase(),
                "value": units,
            },
            "reference": idem,
        });
        let response =
            self.request(Method::POST, &format!("/payments/{reference}/refunds"), &body, &idem)?;
        self.verify_modification_envelope(&response, reference, Some(units), Some(currency))?;
        let refund_ref = response["pspReference"]
            .as_str()
            .filter(|s| valid_ref(s))
            .ok_or_else(|| fault("Adyen refund response missing pspReference"))?
            .to_owned();
        match response["status"].as_str() {
            Some("completed" | "refunded") => {
                Ok(ProviderDecision::Captured { reference: refund_ref })
            }
            Some("received") => Ok(ProviderDecision::Pending { reference: refund_ref }),
            other => Err(fault(format!("Unexpected Adyen refund status: {other:?}"))),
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
    fn adyen_minor_units_supports_zero_two_and_three_decimal_currencies() {
        assert_eq!(adyen_minor_units(dec!(19.99), "EUR").unwrap(), 1999);
        assert_eq!(adyen_minor_units(dec!(2000), "JPY").unwrap(), 2000);
        assert_eq!(adyen_minor_units(dec!(12.345), "KWD").unwrap(), 12345);
        assert!(adyen_minor_units(dec!(19.995), "EUR").is_err());
        assert!(adyen_minor_units(dec!(-5), "USD").is_err());
    }

    #[test]
    fn adyen_rejects_raw_unencrypted_card_fields() {
        let provider = AdyenProvider::new("AQE_test", "StateSetECOM", true).unwrap();
        let charge = ProviderCharge {
            amount: dec!(10.00),
            currency: "USD".into(),
            payment_method: Some(
                r#"{"type":"scheme","number":"4111111111111111","cvc":"123"}"#.into(),
            ),
            idempotency_key: "raw-pan-test".into(),
            description: None,
        };
        let err = provider.authorize(&charge).expect_err("raw PAN must be refused");
        assert!(matches!(err, CommerceError::ValidationError(_)));
    }

    #[test]
    fn adyen_live_mode_requires_live_prefix_or_base_url() {
        let provider = AdyenProvider::new("AQE_live", "StateSetECOM", false).unwrap();
        let charge = ProviderCharge {
            amount: dec!(10.00),
            currency: "EUR".into(),
            payment_method: Some("stored_pm_1".into()),
            idempotency_key: "live-prefix-check".into(),
            description: None,
        };
        let err = provider.authorize(&charge).expect_err("live mode without prefix must fail");
        assert!(matches!(err, CommerceError::ValidationError(_)));

        let with_prefix = provider.with_live_prefix("1797a841fbb37ca7-AdyenDemo").unwrap();
        assert_eq!(
            with_prefix.origin,
            "https://1797a841fbb37ca7-AdyenDemo-checkout-live.adyenpayments.com/checkout/v71"
        );
    }

    #[test]
    fn adyen_webhook_hmac_verification_handles_escaping_and_tampering() {
        let hmac_key_hex = "44782DEF547AAA06C910C43932B1EB0C71FC68D9D0C057550C48EC2ACF6BA056";
        let item = json!({
            "pspReference": "7914073381342284",
            "originalReference": "",
            "merchantAccountCode": "Test:Merchant\\EU",
            "merchantReference": "order:42",
            "amount": { "value": 1999, "currency": "EUR" },
            "eventCode": "AUTHORISATION",
            "success": "true"
        });
        let signing_string =
            "7914073381342284::Test\\:Merchant\\\\EU:order\\:42:1999:EUR:AUTHORISATION:true";
        let key_bytes = hex::decode(hmac_key_hex).unwrap();
        let mut mac = Hmac::<Sha256>::new_from_slice(&key_bytes).unwrap();
        mac.update(signing_string.as_bytes());
        let expected_b64 = base64_encode(&mac.finalize().into_bytes());

        let mut signed = item;
        signed["additionalData"] = json!({ "hmacSignature": expected_b64 });
        assert!(AdyenProvider::verify_webhook_hmac(&signed, hmac_key_hex));

        let mut tampered = signed.clone();
        tampered["amount"]["value"] = json!(2000);
        assert!(!AdyenProvider::verify_webhook_hmac(&tampered, hmac_key_hex));
        assert!(!AdyenProvider::verify_webhook_hmac(&signed, "deadbeef"));
    }

    #[test]
    fn adyen_authorize_capture_and_refund_roundtrip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());

        let worker = std::thread::spawn(move || {
            let steps: Vec<(&str, &str, u16, Value)> = vec![
                (
                    "POST",
                    "/payments",
                    200,
                    json!({
                        "pspReference": "8835998556664444",
                        "resultCode": "Authorised",
                        "amount": { "currency": "EUR", "value": 1525 }
                    }),
                ),
                (
                    "POST",
                    "/payments/8835998556664444/captures",
                    201,
                    json!({
                        "merchantAccount": "StateSetECOM",
                        "paymentPspReference": "8835998556664444",
                        "pspReference": "8835998556669999",
                        "status": "received",
                        "amount": { "currency": "EUR", "value": 1525 }
                    }),
                ),
                (
                    "POST",
                    "/payments/8835998556664444/refunds",
                    201,
                    json!({
                        "merchantAccount": "StateSetECOM",
                        "paymentPspReference": "8835998556664444",
                        "pspReference": "8835998556667777",
                        "status": "received",
                        "amount": { "currency": "EUR", "value": 250 }
                    }),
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
                let mut api_key_seen = false;
                let mut idem_seen = false;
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
                    if lower.starts_with("x-api-key: aqe_test_key") {
                        api_key_seen = true;
                    }
                    if lower.starts_with("idempotency-key:") {
                        idem_seen = true;
                    }
                }
                assert!(api_key_seen, "missing X-API-Key header");
                assert!(idem_seen, "missing Idempotency-Key header");
                let mut buf = vec![0u8; len];
                reader.read_exact(&mut buf).unwrap();
                if path == "/payments" {
                    let body: Value = serde_json::from_slice(&buf).unwrap();
                    assert_eq!(body["merchantAccount"], "StateSetECOM");
                    assert_eq!(body["amount"]["currency"], "EUR");
                    assert_eq!(body["amount"]["value"], 1525);
                    assert_eq!(body["additionalData"]["manualCapture"], "true");
                    assert_eq!(body["paymentMethod"]["type"], "scheme");
                    assert_eq!(body["paymentMethod"]["encryptedCardNumber"], "adyenjs_0_1_25$enc");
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

        let provider =
            AdyenProvider::new("AQE_test_key", "StateSetECOM", true).unwrap().with_base_url(origin);

        let charge = ProviderCharge {
            amount: dec!(15.25),
            currency: "EUR".into(),
            payment_method: Some(
                r#"{"type":"scheme","encryptedCardNumber":"adyenjs_0_1_25$enc"}"#.into(),
            ),
            idempotency_key: "adyen-attempt-1".into(),
            description: Some("Order 1".into()),
        };

        assert_eq!(
            provider.authorize(&charge).unwrap(),
            ProviderDecision::Authorized { reference: "8835998556664444".into() }
        );
        assert_eq!(
            provider.capture_full("8835998556664444", dec!(15.25), "EUR").unwrap(),
            ProviderDecision::Pending { reference: "8835998556664444".into() }
        );
        assert_eq!(
            provider.refund("8835998556664444", Some(dec!(2.50)), "EUR", "adyen-ref-1").unwrap(),
            ProviderDecision::Pending { reference: "8835998556667777".into() }
        );

        worker.join().unwrap();
    }

    #[test]
    fn adyen_redirect_and_refusal_map_cleanly() {
        let refused = json!({
            "pspReference": "8835998556660000",
            "resultCode": "Refused",
            "refusalReason": "Not enough balance",
            "refusalReasonCode": "12"
        });
        assert_eq!(
            AdyenProvider::payment_decision(&refused, None, None).unwrap(),
            ProviderDecision::Declined {
                code: "insufficient_funds".into(),
                message: "Not enough balance".into(),
            }
        );

        let redirect = json!({
            "pspReference": "8835998556661111",
            "resultCode": "RedirectShopper",
            "action": {
                "type": "redirect",
                "url": "https://checkoutshopper-test.adyen.com/checkoutshopper/threeDS2"
            }
        });
        assert_eq!(
            AdyenProvider::payment_decision(&redirect, None, None).unwrap(),
            ProviderDecision::RequiresAction {
                reference: "8835998556661111".into(),
                action_url: Some(
                    "https://checkoutshopper-test.adyen.com/checkoutshopper/threeDS2".into()
                ),
            }
        );
    }
}
