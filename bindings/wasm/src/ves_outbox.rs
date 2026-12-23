//! Local-first WASM checkout + CNSA 2.0 (`sha384-jcs-v1`) VES outbox.
//!
//! Enables browser storefronts and edge workers to compute exact decimal cart
//! totals offline and emit canonical RFC 8785 JCS + SHA-384 hash-chained VES
//! outbox envelopes compatible with `stateset-server`'s `POST /api/ops/sync/ingest`.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha384};
use stateset_crypto::canonicalize::canonicalize_json_bytes;
use stateset_primitives::Timestamp;
use std::str::FromStr;
use uuid::Uuid;
use wasm_bindgen::prelude::*;

const HASH_ALGORITHM_SHA384_JCS: &str = "sha384-jcs-v1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalCartLine {
    pub sku: String,
    pub quantity: u32,
    pub unit_price: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LocalCheckoutQuote {
    pub currency: String,
    pub subtotal: Decimal,
    pub discount: Decimal,
    pub tax: Decimal,
    pub total: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WasmVesOutboxEvent {
    pub event_id: String,
    pub seq: u64,
    pub node_id: String,
    pub store_id: String,
    pub event_type: String,
    pub aggregate_type: String,
    pub aggregate_id: String,
    pub prev_hash: String,
    pub payload: serde_json::Value,
    pub event_hash: String,
    pub hash_algorithm: String,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct WasmLocalCheckoutOutbox {
    node_id: String,
    store_id: String,
    events: Vec<WasmVesOutboxEvent>,
}

fn sha384_hex(input: &[u8]) -> String {
    let mut hasher = Sha384::new();
    hasher.update(input);
    hex::encode(hasher.finalize())
}

struct OutboxHashFields<'a> {
    event_id: &'a str,
    seq: u64,
    node_id: &'a str,
    store_id: &'a str,
    event_type: &'a str,
    aggregate_id: &'a str,
    prev_hash: &'a str,
    payload: &'a serde_json::Value,
    created_at: &'a str,
}

fn compute_outbox_event_hash(fields: &OutboxHashFields<'_>) -> Result<String, String> {
    let canonical_payload = serde_json::json!({
        "event_id": fields.event_id,
        "seq": fields.seq,
        "node_id": fields.node_id,
        "store_id": fields.store_id,
        "event_type": fields.event_type,
        "aggregate_id": fields.aggregate_id,
        "prev_hash": fields.prev_hash,
        "payload": fields.payload,
        "created_at": fields.created_at,
    });
    let digest_input = canonicalize_json_bytes(&canonical_payload)
        .map_err(|e| format!("JCS canonicalization failed: {e}"))?;
    Ok(sha384_hex(&digest_input))
}

/// Verify an exported sequence of [`WasmVesOutboxEvent`] records completely offline,
/// checking monotonic sequence numbers, `GENESIS` linkage, `sha384-jcs-v1` algorithm
/// tag, and recomputing every event's canonical RFC 8785 JCS + SHA-384 digest.
#[must_use]
pub fn verify_outbox_events(
    events: &[WasmVesOutboxEvent],
    expected_node_id: Option<&str>,
    expected_store_id: Option<&str>,
) -> bool {
    let mut expected_prev = "GENESIS".to_string();
    for (idx, evt) in events.iter().enumerate() {
        let expected_seq = (idx as u64) + 1;
        if evt.seq != expected_seq
            || evt.prev_hash != expected_prev
            || evt.hash_algorithm != HASH_ALGORITHM_SHA384_JCS
            || evt.event_hash.len() != 96
            || !evt.event_hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return false;
        }
        if let Some(node_id) = expected_node_id {
            if evt.node_id != node_id {
                return false;
            }
        }
        if let Some(store_id) = expected_store_id {
            if evt.store_id != store_id {
                return false;
            }
        }
        let Ok(recomputed) = compute_outbox_event_hash(&OutboxHashFields {
            event_id: &evt.event_id,
            seq: evt.seq,
            node_id: &evt.node_id,
            store_id: &evt.store_id,
            event_type: &evt.event_type,
            aggregate_id: &evt.aggregate_id,
            prev_hash: &evt.prev_hash,
            payload: &evt.payload,
            created_at: &evt.created_at,
        }) else {
            return false;
        };
        if recomputed != evt.event_hash {
            return false;
        }
        expected_prev = evt.event_hash.clone();
    }
    true
}

impl WasmLocalCheckoutOutbox {
    #[must_use]
    pub fn new(node_id: impl Into<String>, store_id: impl Into<String>) -> Self {
        Self { node_id: node_id.into(), store_id: store_id.into(), events: Vec::new() }
    }

    /// Compute an exact decimal checkout quote locally (zero floats).
    #[must_use]
    pub fn quote_cart(
        lines: &[LocalCartLine],
        currency: &str,
        discount_amount: Decimal,
        tax_rate: Decimal,
    ) -> LocalCheckoutQuote {
        let subtotal = lines.iter().fold(Decimal::ZERO, |acc, line| {
            let line_total = line
                .unit_price
                .max(Decimal::ZERO)
                .checked_mul(Decimal::from(line.quantity))
                .unwrap_or(Decimal::MAX);
            acc.checked_add(line_total).unwrap_or(Decimal::MAX)
        });
        let clamped_discount = discount_amount.max(Decimal::ZERO).min(subtotal);
        let taxable = subtotal - clamped_discount;
        let tax = taxable
            .checked_mul(tax_rate.max(Decimal::ZERO))
            .map_or(Decimal::ZERO, |raw| raw.round_dp(2));
        let total = taxable.checked_add(tax).unwrap_or(Decimal::MAX);
        LocalCheckoutQuote {
            currency: currency.to_string(),
            subtotal,
            discount: clamped_discount,
            tax,
            total,
        }
    }

    /// Commit a local-first checkout into the SHA-384 hash-chained VES outbox.
    pub fn record_checkout(
        &mut self,
        order_id: impl Into<String>,
        lines: &[LocalCartLine],
        currency: &str,
        discount_amount: Decimal,
        tax_rate: Decimal,
    ) -> Result<(LocalCheckoutQuote, WasmVesOutboxEvent), String> {
        let order_id = order_id.into();
        if order_id.trim().is_empty() {
            return Err("order_id must not be empty".to_string());
        }
        if lines.is_empty() {
            return Err("checkout must contain at least one line item".to_string());
        }
        for line in lines {
            if line.unit_price.is_sign_negative() {
                return Err(format!("line item {} has negative unit_price", line.sku));
            }
        }
        let normalized_currency = stateset_core::CurrencyCode::from_str(currency)
            .map(|c| c.as_str().to_string())
            .map_err(|_| format!("invalid currency code '{currency}'"))?;

        let quote = Self::quote_cart(lines, &normalized_currency, discount_amount, tax_rate);
        let seq = (self.events.len() as u64) + 1;
        let prev_hash =
            self.events.last().map_or_else(|| "GENESIS".to_string(), |e| e.event_hash.clone());
        let event_id = Uuid::new_v4().to_string();
        let created_at = Timestamp::now().to_rfc3339();
        let payload = serde_json::json!({
            "orderId": order_id,
            "currency": quote.currency,
            "subtotal": quote.subtotal.normalize().to_string(),
            "discount": quote.discount.normalize().to_string(),
            "tax": quote.tax.normalize().to_string(),
            "total": quote.total.normalize().to_string(),
            "items": lines.iter().map(|l| serde_json::json!({
                "sku": l.sku,
                "qty": l.quantity,
                "unitPrice": l.unit_price.normalize().to_string(),
            })).collect::<Vec<_>>(),
        });

        let event_hash = compute_outbox_event_hash(&OutboxHashFields {
            event_id: &event_id,
            seq,
            node_id: &self.node_id,
            store_id: &self.store_id,
            event_type: "pos.checkout",
            aggregate_id: &order_id,
            prev_hash: &prev_hash,
            payload: &payload,
            created_at: &created_at,
        })?;

        let evt = WasmVesOutboxEvent {
            event_id,
            seq,
            node_id: self.node_id.clone(),
            store_id: self.store_id.clone(),
            event_type: "pos.checkout".to_string(),
            aggregate_type: "order".to_string(),
            aggregate_id: order_id,
            prev_hash,
            payload,
            event_hash,
            hash_algorithm: HASH_ALGORITHM_SHA384_JCS.to_string(),
            created_at,
        };
        self.events.push(evt.clone());
        Ok((quote, evt))
    }

    #[must_use]
    pub fn pending_events(&self) -> &[WasmVesOutboxEvent] {
        &self.events
    }

    /// Verify the local SHA-384 JCS hash chain integrity offline, recomputing
    /// every event's canonical digest to detect any payload or metadata tampering.
    #[must_use]
    pub fn verify_chain(&self) -> bool {
        verify_outbox_events(&self.events, Some(&self.node_id), Some(&self.store_id))
    }
}

/// Verify a serialized JSON array of [`WasmVesOutboxEvent`] records completely offline.
#[wasm_bindgen(js_name = verifyVesOutboxChain)]
pub fn verify_ves_outbox_chain_js(events_json: &str) -> Result<bool, JsError> {
    let events: Vec<WasmVesOutboxEvent> = serde_json::from_str(events_json)
        .map_err(|e| JsError::new(&format!("invalid VES outbox events JSON: {e}")))?;
    Ok(verify_outbox_events(&events, None, None))
}

/// JS/WASM-callable wrapper over [`WasmLocalCheckoutOutbox`].
#[wasm_bindgen]
pub struct WasmCheckoutOutbox {
    inner: WasmLocalCheckoutOutbox,
}

#[wasm_bindgen]
impl WasmCheckoutOutbox {
    #[wasm_bindgen(constructor)]
    pub fn new(node_id: String, store_id: String) -> Self {
        Self { inner: WasmLocalCheckoutOutbox::new(node_id, store_id) }
    }

    #[wasm_bindgen(js_name = quoteCart)]
    pub fn quote_cart_js(
        &self,
        lines_json: &str,
        currency: &str,
        discount_amount: &str,
        tax_rate: &str,
    ) -> Result<String, JsValue> {
        let lines: Vec<LocalCartLine> = serde_json::from_str(lines_json)
            .map_err(|e| JsValue::from_str(&format!("invalid lines JSON: {e}")))?;
        let discount = Decimal::from_str(discount_amount)
            .map_err(|e| JsValue::from_str(&format!("invalid discount: {e}")))?;
        let rate = Decimal::from_str(tax_rate)
            .map_err(|e| JsValue::from_str(&format!("invalid tax_rate: {e}")))?;
        let quote = WasmLocalCheckoutOutbox::quote_cart(&lines, currency, discount, rate);
        serde_json::to_string(&quote).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = recordCheckout)]
    pub fn record_checkout_js(
        &mut self,
        order_id: String,
        lines_json: &str,
        currency: &str,
        discount_amount: &str,
        tax_rate: &str,
    ) -> Result<String, JsValue> {
        let lines: Vec<LocalCartLine> = serde_json::from_str(lines_json)
            .map_err(|e| JsValue::from_str(&format!("invalid lines JSON: {e}")))?;
        let discount = Decimal::from_str(discount_amount)
            .map_err(|e| JsValue::from_str(&format!("invalid discount: {e}")))?;
        let rate = Decimal::from_str(tax_rate)
            .map_err(|e| JsValue::from_str(&format!("invalid tax_rate: {e}")))?;
        let (quote, event) = self
            .inner
            .record_checkout(order_id, &lines, currency, discount, rate)
            .map_err(|e| JsValue::from_str(&e))?;
        serde_json::to_string(&serde_json::json!({ "quote": quote, "event": event }))
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = pendingEvents)]
    pub fn pending_events_js(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.inner.pending_events())
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen(js_name = verifyChain)]
    pub fn verify_chain_js(&self) -> bool {
        self.inner.verify_chain()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn wasm_local_checkout_computes_exact_decimal_and_chains_sha384_ves_outbox() {
        let mut outbox = WasmLocalCheckoutOutbox::new("edge-browser-1", "store:web-flagship");
        let lines = vec![
            LocalCartLine {
                sku: "TEE-BLK-M".into(),
                quantity: 2,
                unit_price: Decimal::from_str("35.00").expect("dec"),
            },
            LocalCartLine {
                sku: "CAP-NVY-OS".into(),
                quantity: 1,
                unit_price: Decimal::from_str("25.00").expect("dec"),
            },
        ];

        let (quote1, evt1) = outbox
            .record_checkout(
                "ord-wasm-1",
                &lines,
                "USD",
                Decimal::from_str("10.00").expect("dec"),
                Decimal::from_str("0.0825").expect("dec"),
            )
            .expect("checkout 1");
        assert_eq!(quote1.subtotal, Decimal::from_str("95.00").expect("dec"));
        assert_eq!(quote1.discount, Decimal::from_str("10.00").expect("dec"));
        assert_eq!(quote1.tax, Decimal::from_str("7.01").expect("dec"));
        assert_eq!(quote1.total, Decimal::from_str("92.01").expect("dec"));
        assert_eq!(evt1.prev_hash, "GENESIS");
        assert_eq!(evt1.event_hash.len(), 96);
        assert_eq!(evt1.hash_algorithm, "sha384-jcs-v1");

        let (_quote2, evt2) = outbox
            .record_checkout("ord-wasm-2", &lines, "USD", Decimal::ZERO, Decimal::ZERO)
            .expect("checkout 2");
        assert_eq!(evt2.prev_hash, evt1.event_hash);
        assert_eq!(outbox.pending_events().len(), 2);
        assert!(outbox.verify_chain());
    }

    #[test]
    fn verify_chain_recomputes_sha384_digest_and_rejects_payload_tampering() {
        let mut outbox = WasmLocalCheckoutOutbox::new("edge-browser-1", "store:web-flagship");
        let lines = vec![LocalCartLine {
            sku: "SKU-1".into(),
            quantity: 1,
            unit_price: Decimal::from_str("50.00").expect("dec"),
        }];
        outbox
            .record_checkout("ord-1", &lines, "usd", Decimal::ZERO, Decimal::ZERO)
            .expect("checkout");
        assert!(outbox.verify_chain());

        // Tampering payload total without updating hash must fail verification
        outbox.events[0].payload["total"] = serde_json::json!("0.01");
        assert!(!outbox.verify_chain());
    }

    #[test]
    fn record_checkout_rejects_negative_price_and_invalid_currency() {
        let mut outbox = WasmLocalCheckoutOutbox::new("edge-browser-1", "store:web-flagship");
        let bad_lines = vec![LocalCartLine {
            sku: "SKU-NEG".into(),
            quantity: 1,
            unit_price: Decimal::from_str("-5.00").expect("dec"),
        }];
        assert!(
            outbox
                .record_checkout("ord-bad", &bad_lines, "USD", Decimal::ZERO, Decimal::ZERO)
                .is_err()
        );

        let good_lines = vec![LocalCartLine {
            sku: "SKU-1".into(),
            quantity: 1,
            unit_price: Decimal::from_str("10.00").expect("dec"),
        }];
        assert!(
            outbox
                .record_checkout("ord-bad-cur", &good_lines, "EURO", Decimal::ZERO, Decimal::ZERO)
                .is_err()
        );
    }
}
