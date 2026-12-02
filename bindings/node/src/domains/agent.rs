//! Governed economic agent runtime (`Commerce.agent`) and engine introspection
//! outputs (`Commerce.healthCheck`, `Commerce.metricsSnapshot`).
#![allow(clippy::wildcard_imports)]

use super::*;

fn count_to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct RedSnapshotOutput {
    pub requests: i64,
    pub errors: i64,
    pub duration_total_ms: f64,
    pub error_rate: f64,
    pub avg_duration_ms: f64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct MetricsSnapshotOutput {
    pub enabled: bool,
    pub orders_created: i64,
    pub customers_created: i64,
    pub products_created: i64,
    pub returns_requested: i64,
    pub carts_created: i64,
    pub cart_checkouts_completed: i64,
    pub shipments_created: i64,
    pub shipments_delivered: i64,
    pub subscriptions_created: i64,
    pub payments_completed: i64,
    pub inventory_adjustments: i64,
    pub a2a_quotes_created: i64,
    pub a2a_purchases_created: i64,
    pub x402_intents_created: i64,
    pub x402_intents_settled: i64,
    pub policy_evaluations: i64,
    pub policy_denials: i64,
    pub agent_registrations: i64,
    pub webhook_deliveries: i64,
    pub webhook_failures: i64,
    pub order_amount_total: f64,
    pub payment_amount_total: f64,
    pub inventory_delta_total: f64,
    pub red_global: RedSnapshotOutput,
}

impl From<stateset_embedded::MetricsSnapshot> for MetricsSnapshotOutput {
    fn from(m: stateset_embedded::MetricsSnapshot) -> Self {
        Self {
            enabled: m.enabled,
            orders_created: count_to_i64(m.orders_created),
            customers_created: count_to_i64(m.customers_created),
            products_created: count_to_i64(m.products_created),
            returns_requested: count_to_i64(m.returns_requested),
            carts_created: count_to_i64(m.carts_created),
            cart_checkouts_completed: count_to_i64(m.cart_checkouts_completed),
            shipments_created: count_to_i64(m.shipments_created),
            shipments_delivered: count_to_i64(m.shipments_delivered),
            subscriptions_created: count_to_i64(m.subscriptions_created),
            payments_completed: count_to_i64(m.payments_completed),
            inventory_adjustments: count_to_i64(m.inventory_adjustments),
            a2a_quotes_created: count_to_i64(m.a2a_quotes_created),
            a2a_purchases_created: count_to_i64(m.a2a_purchases_created),
            x402_intents_created: count_to_i64(m.x402_intents_created),
            x402_intents_settled: count_to_i64(m.x402_intents_settled),
            policy_evaluations: count_to_i64(m.policy_evaluations),
            policy_denials: count_to_i64(m.policy_denials),
            agent_registrations: count_to_i64(m.agent_registrations),
            webhook_deliveries: count_to_i64(m.webhook_deliveries),
            webhook_failures: count_to_i64(m.webhook_failures),
            order_amount_total: m.order_amount_total,
            payment_amount_total: m.payment_amount_total,
            inventory_delta_total: m.inventory_delta_total,
            red_global: RedSnapshotOutput {
                requests: count_to_i64(m.red_global.requests),
                errors: count_to_i64(m.red_global.errors),
                duration_total_ms: m.red_global.duration_total_ms,
                error_rate: m.red_global.error_rate,
                avg_duration_ms: m.red_global.avg_duration_ms,
                p50_ms: m.red_global.p50_ms,
                p95_ms: m.red_global.p95_ms,
                p99_ms: m.red_global.p99_ms,
            },
        }
    }
}

#[napi(object)]
#[derive(Serialize, Deserialize, Clone)]
pub struct CommerceHealthOutput {
    pub healthy: bool,
    pub backend: String,
    pub database_reachable: bool,
    pub database_error: Option<String>,
    pub metrics: MetricsSnapshotOutput,
    pub event_subscribers: u32,
    pub checked_at: String,
}

pub(crate) fn backend_name(backend: stateset_embedded::CommerceBackend) -> String {
    match backend {
        stateset_embedded::CommerceBackend::Sqlite => "sqlite".to_owned(),
        stateset_embedded::CommerceBackend::Postgres => "postgres".to_owned(),
        stateset_embedded::CommerceBackend::External => "external".to_owned(),
        other => format!("{other:?}").to_lowercase(),
    }
}

impl From<stateset_embedded::CommerceHealth> for CommerceHealthOutput {
    fn from(h: stateset_embedded::CommerceHealth) -> Self {
        Self {
            healthy: h.healthy,
            backend: backend_name(h.backend),
            database_reachable: h.database_reachable,
            database_error: h.database_error,
            metrics: h.metrics.into(),
            event_subscribers: u32::try_from(h.event_subscribers).unwrap_or(u32::MAX),
            checked_at: h.checked_at.to_rfc3339(),
        }
    }
}

/// An autonomous economic agent bound to its operator-owned authority and
/// governed kernel executor (`stateset_embedded::EconomicAgentRuntime`).
#[napi]
pub struct EconomicAgentRuntime {
    pub(crate) commerce: Handle,
    pub(crate) agent: stateset_core::EconomicAgent,
    pub(crate) authority: stateset_core::EconomicAuthority,
}

#[napi]
impl EconomicAgentRuntime {
    /// Operator-owned identity bound to this agent runtime.
    #[napi(getter, ts_return_type = "EconomicAgent")]
    pub fn identity(&self) -> Result<serde_json::Value> {
        guard(|| {
            serde_json::to_value(&self.agent).map_err(|error| {
                wrap(ErrCode::Internal, "Agent identity serialization failed", error)
            })
        })
    }

    /// Preview one canonical economic intent through the governed kernel.
    ///
    /// Supported atomic verbs (`buy`, `pay`, `return`, `refund`) validate
    /// authority and return a durable preview receipt without mutating state.
    /// Unsupported verbs fail closed.
    #[napi(ts_args_type = "intent: EconomicIntent", ts_return_type = "Promise<KernelReceipt>")]
    pub async fn preview_intent(&self, intent: serde_json::Value) -> Result<serde_json::Value> {
        let agent = self.agent.clone();
        let authority = self.authority.clone();
        let handle = self.commerce.clone();
        guard_async(async move {
            let intent: stateset_core::EconomicIntent = serde_json::from_value(intent)
                .map_err(|error| wrap(ErrCode::Validation, "Invalid economic intent", error))?;
            let commerce = handle.get()?;
            let runtime = commerce
                .agent(agent, &authority)
                .map_err(|error| from_cause(ErrCode::Validation, error))?;
            runtime.preview_intent(&intent).map_err(|error| from_cause(ErrCode::Validation, error))
        })
        .await
    }

    /// Apply one canonical economic intent through the governed kernel.
    ///
    /// Applying the same intent after preview promotes the durable preview
    /// under the kernel's idempotency and policy rules.
    #[napi(ts_args_type = "intent: EconomicIntent", ts_return_type = "Promise<KernelReceipt>")]
    pub async fn apply_intent(&self, intent: serde_json::Value) -> Result<serde_json::Value> {
        let agent = self.agent.clone();
        let authority = self.authority.clone();
        let handle = self.commerce.clone();
        guard_async(async move {
            let intent: stateset_core::EconomicIntent = serde_json::from_value(intent)
                .map_err(|error| wrap(ErrCode::Validation, "Invalid economic intent", error))?;
            let commerce = handle.get()?;
            let runtime = commerce
                .agent(agent, &authority)
                .map_err(|error| from_cause(ErrCode::Validation, error))?;
            runtime.apply_intent(&intent).map_err(|error| from_cause(ErrCode::Validation, error))
        })
        .await
    }
}
