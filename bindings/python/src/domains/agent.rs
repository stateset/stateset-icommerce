#![allow(clippy::wildcard_imports)]
#![allow(clippy::too_many_arguments)]

use super::*;

pub(crate) fn backend_name(backend: ::stateset_embedded::CommerceBackend) -> String {
    match backend {
        ::stateset_embedded::CommerceBackend::Sqlite => "sqlite".to_owned(),
        ::stateset_embedded::CommerceBackend::Postgres => "postgres".to_owned(),
        ::stateset_embedded::CommerceBackend::External => "external".to_owned(),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// RED latency & error-rate snapshot for engine operations.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct RedSnapshot {
    #[pyo3(get)]
    pub(crate) requests: u64,
    #[pyo3(get)]
    pub(crate) errors: u64,
    #[pyo3(get)]
    pub(crate) duration_total_ms: f64,
    #[pyo3(get)]
    pub(crate) error_rate: f64,
    #[pyo3(get)]
    pub(crate) avg_duration_ms: f64,
    #[pyo3(get)]
    pub(crate) p50_ms: f64,
    #[pyo3(get)]
    pub(crate) p95_ms: f64,
    #[pyo3(get)]
    pub(crate) p99_ms: f64,
}

#[pymethods]
impl RedSnapshot {
    fn __repr__(&self) -> String {
        format!(
            "RedSnapshot(requests={}, errors={}, avg_duration_ms={:.3})",
            self.requests, self.errors, self.avg_duration_ms
        )
    }
}

/// Point-in-time snapshot of engine counters and RED latency metrics.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct MetricsSnapshot {
    #[pyo3(get)]
    pub(crate) enabled: bool,
    #[pyo3(get)]
    pub(crate) orders_created: u64,
    #[pyo3(get)]
    pub(crate) customers_created: u64,
    #[pyo3(get)]
    pub(crate) products_created: u64,
    #[pyo3(get)]
    pub(crate) returns_requested: u64,
    #[pyo3(get)]
    pub(crate) carts_created: u64,
    #[pyo3(get)]
    pub(crate) cart_checkouts_completed: u64,
    #[pyo3(get)]
    pub(crate) shipments_created: u64,
    #[pyo3(get)]
    pub(crate) shipments_delivered: u64,
    #[pyo3(get)]
    pub(crate) subscriptions_created: u64,
    #[pyo3(get)]
    pub(crate) payments_completed: u64,
    #[pyo3(get)]
    pub(crate) inventory_adjustments: u64,
    #[pyo3(get)]
    pub(crate) a2a_quotes_created: u64,
    #[pyo3(get)]
    pub(crate) a2a_purchases_created: u64,
    #[pyo3(get)]
    pub(crate) x402_intents_created: u64,
    #[pyo3(get)]
    pub(crate) x402_intents_settled: u64,
    #[pyo3(get)]
    pub(crate) policy_evaluations: u64,
    #[pyo3(get)]
    pub(crate) policy_denials: u64,
    #[pyo3(get)]
    pub(crate) agent_registrations: u64,
    #[pyo3(get)]
    pub(crate) webhook_deliveries: u64,
    #[pyo3(get)]
    pub(crate) webhook_failures: u64,
    #[pyo3(get)]
    pub(crate) order_amount_total: f64,
    #[pyo3(get)]
    pub(crate) payment_amount_total: f64,
    #[pyo3(get)]
    pub(crate) inventory_delta_total: f64,
    #[pyo3(get)]
    pub(crate) red_global: RedSnapshot,
}

#[pymethods]
impl MetricsSnapshot {
    fn __repr__(&self) -> String {
        format!(
            "MetricsSnapshot(enabled={}, orders_created={}, customers_created={})",
            self.enabled, self.orders_created, self.customers_created
        )
    }
}

impl From<::stateset_embedded::MetricsSnapshot> for MetricsSnapshot {
    fn from(m: ::stateset_embedded::MetricsSnapshot) -> Self {
        Self {
            enabled: m.enabled,
            orders_created: m.orders_created,
            customers_created: m.customers_created,
            products_created: m.products_created,
            returns_requested: m.returns_requested,
            carts_created: m.carts_created,
            cart_checkouts_completed: m.cart_checkouts_completed,
            shipments_created: m.shipments_created,
            shipments_delivered: m.shipments_delivered,
            subscriptions_created: m.subscriptions_created,
            payments_completed: m.payments_completed,
            inventory_adjustments: m.inventory_adjustments,
            a2a_quotes_created: m.a2a_quotes_created,
            a2a_purchases_created: m.a2a_purchases_created,
            x402_intents_created: m.x402_intents_created,
            x402_intents_settled: m.x402_intents_settled,
            policy_evaluations: m.policy_evaluations,
            policy_denials: m.policy_denials,
            agent_registrations: m.agent_registrations,
            webhook_deliveries: m.webhook_deliveries,
            webhook_failures: m.webhook_failures,
            order_amount_total: m.order_amount_total,
            payment_amount_total: m.payment_amount_total,
            inventory_delta_total: m.inventory_delta_total,
            red_global: RedSnapshot {
                requests: m.red_global.requests,
                errors: m.red_global.errors,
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

/// Runtime health status returned by `Commerce.health_check()`.
#[pyclass(skip_from_py_object)]
#[derive(Clone)]
pub struct CommerceHealth {
    #[pyo3(get)]
    pub(crate) healthy: bool,
    #[pyo3(get)]
    pub(crate) backend: String,
    #[pyo3(get)]
    pub(crate) database_reachable: bool,
    #[pyo3(get)]
    pub(crate) database_error: Option<String>,
    #[pyo3(get)]
    pub(crate) metrics: MetricsSnapshot,
    #[pyo3(get)]
    pub(crate) event_subscribers: usize,
    #[pyo3(get)]
    pub(crate) checked_at: String,
}

#[pymethods]
impl CommerceHealth {
    fn __repr__(&self) -> String {
        format!(
            "CommerceHealth(healthy={}, backend='{}', database_reachable={})",
            self.healthy, self.backend, self.database_reachable
        )
    }
}

impl From<::stateset_embedded::CommerceHealth> for CommerceHealth {
    fn from(h: ::stateset_embedded::CommerceHealth) -> Self {
        Self {
            healthy: h.healthy,
            backend: backend_name(h.backend),
            database_reachable: h.database_reachable,
            database_error: h.database_error,
            metrics: h.metrics.into(),
            event_subscribers: h.event_subscribers,
            checked_at: h.checked_at.to_rfc3339(),
        }
    }
}

/// An autonomous economic agent bound to its operator-owned authority and
/// governed kernel executor (`stateset_embedded::EconomicAgentRuntime`).
#[pyclass]
pub struct EconomicAgentRuntime {
    pub(crate) commerce: Arc<Mutex<RustCommerce>>,
    pub(crate) agent: stateset_core::EconomicAgent,
    pub(crate) authority: stateset_core::EconomicAuthority,
}

#[pymethods]
impl EconomicAgentRuntime {
    /// Operator-owned identity bound to this agent runtime, encoded as JSON.
    #[getter]
    fn identity(&self) -> PyResult<String> {
        serialize_json(&self.agent, "economic agent identity")
    }

    /// Preview one canonical economic intent through the governed kernel and
    /// return its durable receipt as JSON without mutating state.
    fn preview_intent(&self, intent_json: String) -> PyResult<String> {
        let intent: stateset_core::EconomicIntent =
            serde_json::from_str(&intent_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid economic intent JSON: {error}"))
            })?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let runtime = commerce.agent(self.agent.clone(), &self.authority).map_err(|error| {
            PyRuntimeError::new_err(format!("Failed to initialize agent runtime: {error}"))
        })?;
        let receipt = runtime.preview_intent(&intent).map_err(|error| {
            PyRuntimeError::new_err(format!("Economic intent preview failed: {error}"))
        })?;
        serialize_json(&receipt, "economic intent receipt")
    }

    /// Apply one canonical economic intent through the governed kernel and
    /// return its durable receipt as JSON.
    fn apply_intent(&self, intent_json: String) -> PyResult<String> {
        let intent: stateset_core::EconomicIntent =
            serde_json::from_str(&intent_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid economic intent JSON: {error}"))
            })?;
        let commerce = self
            .commerce
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let runtime = commerce.agent(self.agent.clone(), &self.authority).map_err(|error| {
            PyRuntimeError::new_err(format!("Failed to initialize agent runtime: {error}"))
        })?;
        let receipt = runtime.apply_intent(&intent).map_err(|error| {
            PyRuntimeError::new_err(format!("Economic intent apply failed: {error}"))
        })?;
        serialize_json(&receipt, "economic intent receipt")
    }
}
