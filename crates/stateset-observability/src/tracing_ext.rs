//! Tracing helpers for StateSet iCommerce.
//!
//! This module intentionally keeps initialization lightweight to avoid
//! imposing a tracing backend on downstream applications. It configures a
//! global `tracing_subscriber` formatter that respects the `RUST_LOG`
//! environment variable (defaulting to `info`).
//!
//! If the host application has already set a global subscriber, initialization
//! is a no-op — this avoids double-init panics in test and library contexts.

use crate::conventions;
use crate::{ObservabilityError, Result};
use tracing_subscriber::EnvFilter;

/// Tracing configuration parameters.
#[derive(Debug, Clone)]
pub struct TracingConfig {
    /// Service name for trace attribution.
    pub service_name: String,
    /// Deployment environment (e.g. production, staging).
    pub environment: String,
    /// Region or cluster identifier.
    pub region: String,
}

impl TracingConfig {
    /// Create a new tracing configuration.
    pub fn new(
        service_name: impl Into<String>,
        environment: impl Into<String>,
        region: impl Into<String>,
    ) -> Self {
        Self {
            service_name: service_name.into(),
            environment: environment.into(),
            region: region.into(),
        }
    }
}

/// Initialize tracing with the provided identifiers.
///
/// This function configures a global `tracing_subscriber` formatter using
/// `RUST_LOG` if present, or `info` as a default level.
///
/// If a global subscriber is already configured by the host application,
/// this function is a no-op and returns `Ok(())`.
pub fn init_tracing(service_name: &str, environment: &str, region: &str) -> Result<()> {
    if service_name.is_empty() {
        return Err(ObservabilityError::InvalidConfig(
            "service_name must be non-empty".to_string(),
        ));
    }
    if environment.is_empty() {
        return Err(ObservabilityError::InvalidConfig("environment must be non-empty".to_string()));
    }
    if region.is_empty() {
        return Err(ObservabilityError::InvalidConfig("region must be non-empty".to_string()));
    }

    if tracing::dispatcher::has_been_set() {
        return Ok(());
    }

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let subscriber = tracing_subscriber::fmt().with_env_filter(filter).with_target(true).finish();

    match tracing::subscriber::set_global_default(subscriber) {
        Ok(()) => {
            tracing::info!(
                service_name = service_name,
                environment = environment,
                region = region,
                "initialized tracing subscriber"
            );
            Ok(())
        }
        Err(_err) if tracing::dispatcher::has_been_set() => Ok(()),
        Err(err) => Err(ObservabilityError::TracingInitError(err.to_string())),
    }
}

/// Initialize tracing from a configuration struct.
pub fn init_tracing_with(config: TracingConfig) -> Result<()> {
    init_tracing(&config.service_name, &config.environment, &config.region)
}

/// Build a canonical StateSet span name for an operation.
#[must_use]
pub fn canonical_span_name(operation: &str) -> String {
    conventions::operation_span_name(operation)
}

/// The tracer provider `init_tracing_otel` installed, kept so
/// [`shutdown_otel`] can flush it: since `opentelemetry` 0.28 the global
/// provider can no longer be shut down through `opentelemetry::global`.
#[cfg(feature = "otel")]
static OTEL_PROVIDER: std::sync::OnceLock<opentelemetry_sdk::trace::SdkTracerProvider> =
    std::sync::OnceLock::new();

/// Initialize tracing with `OpenTelemetry` OTLP export.
///
/// Sends traces to an OTLP-compatible collector (e.g. Jaeger, Tempo, Datadog).
/// The endpoint defaults to `http://localhost:4317` and can be overridden via
/// the `OTEL_EXPORTER_OTLP_ENDPOINT` environment variable.
///
/// Requires the `otel` feature flag.
///
/// # Errors
///
/// Returns an error if the OTLP exporter or tracer pipeline cannot be initialized.
#[cfg(feature = "otel")]
pub fn init_tracing_otel(config: &TracingConfig) -> Result<()> {
    use opentelemetry::KeyValue;
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_otlp::WithExportConfig;
    use opentelemetry_sdk::Resource;
    use opentelemetry_sdk::trace::span_processor_with_async_runtime::BatchSpanProcessor;
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;

    if config.service_name.trim().is_empty() {
        return Err(ObservabilityError::InvalidConfig(
            "service_name must be non-empty".to_string(),
        ));
    }
    if config.environment.trim().is_empty() {
        return Err(ObservabilityError::InvalidConfig("environment must be non-empty".to_string()));
    }
    if config.region.trim().is_empty() {
        return Err(ObservabilityError::InvalidConfig("region must be non-empty".to_string()));
    }

    if tracing::dispatcher::has_been_set() {
        return Ok(());
    }

    let endpoint = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
        .unwrap_or_else(|_| "http://localhost:4317".to_string());

    let exporter = opentelemetry_otlp::SpanExporter::builder()
        .with_tonic()
        .with_endpoint(endpoint.clone())
        .build()
        .map_err(|e| ObservabilityError::ExporterError(e.to_string()))?;
    let resource = Resource::builder()
        .with_service_name(config.service_name.clone())
        .with_attributes([
            KeyValue::new("deployment.environment", config.environment.clone()),
            KeyValue::new("cloud.region", config.region.clone()),
        ])
        .build();
    // The tonic exporter needs a Tokio reactor, so batch on the Tokio runtime
    // (as `install_batch(runtime::Tokio)` did) rather than on the SDK's own
    // background thread.
    let processor =
        BatchSpanProcessor::builder(exporter, opentelemetry_sdk::runtime::Tokio).build();
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder()
        .with_span_processor(processor)
        .with_resource(resource)
        .build();
    let tracer = provider.tracer(config.service_name.clone());

    let otel_layer = tracing_opentelemetry::layer().with_tracer(tracer);
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let fmt_layer = tracing_subscriber::fmt::layer().with_target(true);

    if let Err(err) =
        tracing_subscriber::registry().with(filter).with(fmt_layer).with(otel_layer).try_init()
    {
        let _ = provider.shutdown();
        return Err(ObservabilityError::TracingInitError(err.to_string()));
    }

    opentelemetry::global::set_tracer_provider(provider.clone());
    let _ = OTEL_PROVIDER.set(provider);

    tracing::info!(
        service_name = config.service_name.as_str(),
        environment = config.environment.as_str(),
        endpoint = endpoint.as_str(),
        "initialized OpenTelemetry OTLP tracing"
    );

    Ok(())
}

/// Flush and shut down the `OpenTelemetry` tracer provider.
///
/// Call this during graceful shutdown to ensure all pending spans are exported.
#[cfg(feature = "otel")]
pub fn shutdown_otel() {
    if let Some(provider) = OTEL_PROVIDER.get() {
        if let Err(error) = provider.shutdown() {
            tracing::warn!(%error, "OpenTelemetry tracer provider did not shut down cleanly");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_service_name() {
        let result = init_tracing("", "test", "local");
        assert!(matches!(result, Err(ObservabilityError::InvalidConfig(_))));
    }

    #[test]
    fn rejects_empty_environment() {
        let result = init_tracing("stateset", "", "local");
        assert!(matches!(result, Err(ObservabilityError::InvalidConfig(_))));
    }

    #[test]
    fn rejects_empty_region() {
        let result = init_tracing("stateset", "test", "");
        assert!(matches!(result, Err(ObservabilityError::InvalidConfig(_))));
    }

    #[test]
    fn canonical_span_name_is_normalized() {
        assert_eq!(canonical_span_name("Order Created"), "stateset.order_created");
    }

    // ── TracingConfig ──────────────────────────────────────────────────

    #[test]
    fn tracing_config_new_str() {
        let cfg = TracingConfig::new("svc", "prod", "us-east-1");
        assert_eq!(cfg.service_name, "svc");
        assert_eq!(cfg.environment, "prod");
        assert_eq!(cfg.region, "us-east-1");
    }

    #[test]
    fn tracing_config_new_string() {
        let cfg = TracingConfig::new(
            String::from("my-svc"),
            String::from("staging"),
            String::from("eu-west-1"),
        );
        assert_eq!(cfg.service_name, "my-svc");
        assert_eq!(cfg.environment, "staging");
        assert_eq!(cfg.region, "eu-west-1");
    }

    #[test]
    fn tracing_config_debug() {
        let cfg = TracingConfig::new("svc", "prod", "us-east-1");
        let debug = format!("{cfg:?}");
        assert!(debug.contains("TracingConfig"));
        assert!(debug.contains("svc"));
    }

    #[test]
    fn tracing_config_clone() {
        let cfg = TracingConfig::new("svc", "prod", "us-east-1");
        #[allow(clippy::redundant_clone)]
        let cloned = cfg.clone();
        assert_eq!(cloned.service_name, "svc");
        assert_eq!(cloned.environment, "prod");
        assert_eq!(cloned.region, "us-east-1");
    }

    // ── init_tracing validation ────────────────────────────────────────

    #[test]
    fn rejects_all_empty_fields() {
        assert!(init_tracing("", "", "").is_err());
    }

    #[test]
    fn rejects_empty_service_only() {
        let r = init_tracing("", "env", "region");
        assert!(r.is_err());
        let msg = r.unwrap_err().to_string();
        assert!(msg.contains("service_name"), "Error should mention service_name: {msg}");
    }

    #[test]
    fn rejects_empty_environment_only() {
        let r = init_tracing("svc", "", "region");
        assert!(r.is_err());
        let msg = r.unwrap_err().to_string();
        assert!(msg.contains("environment"), "Error should mention environment: {msg}");
    }

    #[test]
    fn rejects_empty_region_only() {
        let r = init_tracing("svc", "env", "");
        assert!(r.is_err());
        let msg = r.unwrap_err().to_string();
        assert!(msg.contains("region"), "Error should mention region: {msg}");
    }

    #[test]
    fn init_tracing_with_rejects_empty_service() {
        let cfg = TracingConfig::new("", "test", "local");
        assert!(init_tracing_with(cfg).is_err());
    }

    #[test]
    fn init_tracing_with_rejects_empty_env() {
        let cfg = TracingConfig::new("svc", "", "local");
        assert!(init_tracing_with(cfg).is_err());
    }

    #[test]
    fn init_tracing_with_rejects_empty_region() {
        let cfg = TracingConfig::new("svc", "test", "");
        assert!(init_tracing_with(cfg).is_err());
    }

    // ── init_tracing idempotence ───────────────────────────────────────

    #[test]
    fn init_tracing_succeeds_or_is_noop_when_already_set() {
        // In the test harness, a global subscriber may already be set.
        // init_tracing should return Ok in that case.
        let result = init_tracing("stateset-test", "test", "local");
        assert!(result.is_ok());
    }

    #[test]
    fn init_tracing_with_succeeds_or_is_noop() {
        let cfg = TracingConfig::new("stateset-test", "test", "local");
        assert!(init_tracing_with(cfg).is_ok());
    }

    // ── canonical_span_name ────────────────────────────────────────────

    #[test]
    fn canonical_span_name_empty() {
        assert_eq!(canonical_span_name(""), "stateset.unknown");
    }

    #[test]
    fn canonical_span_name_with_dots() {
        assert_eq!(canonical_span_name("order.create"), "stateset.order_create");
    }

    #[test]
    fn canonical_span_name_with_slashes() {
        assert_eq!(canonical_span_name("api/v1/orders"), "stateset.api_v1_orders");
    }

    #[test]
    fn canonical_span_name_uppercase() {
        assert_eq!(canonical_span_name("ORDER"), "stateset.order");
    }

    #[test]
    fn canonical_span_name_mixed_separators() {
        assert_eq!(canonical_span_name("Order---Created"), "stateset.order_created");
    }

    // ── Error variant matching ─────────────────────────────────────────

    #[test]
    fn init_tracing_error_is_invalid_config_variant() {
        let err = init_tracing("", "env", "region").unwrap_err();
        assert!(matches!(err, ObservabilityError::InvalidConfig(_)));
    }

    #[test]
    fn error_display_includes_field_name() {
        let err = init_tracing("", "env", "region").unwrap_err();
        let display = err.to_string();
        assert!(display.contains("Invalid configuration"));
        assert!(display.contains("service_name"));
    }
}
