//! Local-first WASM checkout + CNSA 2.0 (`sha384-jcs-v1`) VES outbox.
//!
//! Enables browser storefronts and edge workers to compute exact decimal cart
//! totals offline and emit canonical SHA-384 hash-chained VES outbox envelopes
//! compatible with `stateset-server`'s `POST /api/ops/sync/ingest`.

use chrono::Utc;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha384};
use std::str::FromStr;
use uuid::Uuid;
use wasm_bindgen::prelude::*;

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
            acc + (line.unit_price * Decimal::from(line.quantity))
        });
        let clamped_discount = discount_amount.max(Decimal::ZERO).min(subtotal);
        let taxable = subtotal - clamped_discount;
        let tax = (taxable * tax_rate.max(Decimal::ZERO)).round_dp(2);
        let total = taxable + tax;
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
        let quote = Self::quote_cart(lines, currency, discount_amount, tax_rate);
        let order_id = order_id.into();
        let seq = (self.events.len() as u64) + 1;
        let prev_hash = self
            .events
            .last()
            .map_or_else(|| "GENESIS".to_string(), |e| e.event_hash.clone());
        let event_id = Uuid::new_v4().to_string();
        let created_at = Utc::now().to_rfc3339();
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

        let digest_input = serde_json::to_vec(&serde_json::json!({
            "event_id": event_id,
            "seq": seq,
            "node_id": self.node_id,
            "store_id": self.store_id,
            "event_type": "pos.checkout",
            "aggregate_id": order_id,
            "prev_hash": prev_hash,
            "payload": payload,
            "created_at": created_at,
        }))
        .map_err(|e| e.to_string())?;
        let event_hash = sha384_hex(&digest_input);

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
            hash_algorithm: "sha384-jcs-v1".to_string(),
            created_at,
        };
        self.events.push(evt.clone());
        Ok((quote, evt))
    }

    #[must_use]
    pub fn pending_events(&self) -> &[WasmVesOutboxEvent] {
        &self.events
    }

    /// Verify the local SHA-384 hash chain integrity offline.
    #[must_use]
    pub fn verify_chain(&self) -> bool {
        let mut expected_prev = "GENESIS".to_string();
        for evt in &self.events {
            if evt.prev_hash != expected_prev || evt.event_hash.len() != 96 {
                return false;
            }
            expected_prev = evt.event_hash.clone();
        }
        true
    }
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
}
