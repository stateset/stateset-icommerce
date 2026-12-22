//! Server builder for configuring and running the HTTP service.

use std::{
    collections::{HashMap, HashSet},
    fmt,
    future::Future,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    time::Duration,
};

use axum::{Router, middleware::from_fn_with_state};
use stateset_authz::AuthzEngine;
use stateset_embedded::Commerce;
use stateset_primitives::CustomerId;
use uuid::Uuid;

use crate::error::HttpError;
use crate::middleware::{self, AuthzConfig, BearerAuthBinding, RateLimitConfig};
use crate::ownership::{OwnershipConfig, enforce_ownership};
use crate::routes::{self, DEFAULT_REQUEST_BODY_LIMIT_BYTES, DEFAULT_REQUEST_TIMEOUT};
use crate::state::{AppState, IpCidr, MetricsHeaderLimits};
use crate::sweeps::{SweepConfig, spawn_background_sweeps};

/// Default bind address.
const DEFAULT_ADDR: ([u8; 4], u16) = ([127, 0, 0, 1], 3000);
const METRICS_IP_ALLOWLIST_ENV: &str = "STATESET_HTTP_METRICS_IP_ALLOWLIST";
const METRICS_IP_CIDR_ALLOWLIST_ENV: &str = "STATESET_HTTP_METRICS_IP_CIDR_ALLOWLIST";
const METRICS_TRUSTED_PROXIES_ENV: &str = "STATESET_HTTP_METRICS_TRUSTED_PROXIES";
const METRICS_FORWARDED_HEADER_MAX_BYTES_ENV: &str = "STATESET_HTTP_METRICS_FORWARDED_MAX_BYTES";
const METRICS_X_FORWARDED_FOR_HEADER_MAX_BYTES_ENV: &str =
    "STATESET_HTTP_METRICS_X_FORWARDED_FOR_MAX_BYTES";
const METRICS_X_REAL_IP_HEADER_MAX_BYTES_ENV: &str = "STATESET_HTTP_METRICS_X_REAL_IP_MAX_BYTES";
const METRICS_AUTHORIZATION_HEADER_MAX_BYTES_ENV: &str =
    "STATESET_HTTP_METRICS_AUTHORIZATION_MAX_BYTES";
const REQUEST_BODY_MAX_BYTES_ENV: &str = "STATESET_HTTP_MAX_BODY_BYTES";
const REQUEST_TIMEOUT_SECS_ENV: &str = "STATESET_HTTP_REQUEST_TIMEOUT_SECS";
const ALLOW_UNAUTHENTICATED_ENV: &str = "STATESET_HTTP_ALLOW_UNAUTHENTICATED";
const REQUIRE_IDEMPOTENCY_KEYS_ENV: &str = "STATESET_HTTP_REQUIRE_IDEMPOTENCY_KEYS";

#[derive(Clone, PartialEq, Eq)]
struct AdditionalApiBearerBinding {
    token: String,
    bound_tenant_id: Option<String>,
    bound_actor_id: Option<String>,
}

impl std::fmt::Debug for AdditionalApiBearerBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdditionalApiBearerBinding")
            .field("token", &"<redacted>")
            .field("bound_tenant_id", &self.bound_tenant_id)
            .field("bound_actor_id", &self.bound_actor_id)
            .finish()
    }
}

impl AdditionalApiBearerBinding {
    const fn new(
        token: String,
        bound_tenant_id: Option<String>,
        bound_actor_id: Option<String>,
    ) -> Self {
        Self { token, bound_tenant_id, bound_actor_id }
    }
}

fn parse_ip_allowlist_csv(env_var: &str, value: &str) -> Result<Vec<IpAddr>, HttpError> {
    let mut ips = value
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            entry.parse::<IpAddr>().map_err(|error| {
                HttpError::BadRequest(format!("invalid IP '{entry}' in {env_var}: {error}"))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    ips.sort_unstable();
    ips.dedup();
    Ok(ips)
}

fn parse_ip_cidr_allowlist_csv(env_var: &str, value: &str) -> Result<Vec<IpCidr>, HttpError> {
    let mut cidrs = value
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            entry.parse::<IpCidr>().map_err(|error| {
                HttpError::BadRequest(format!("invalid CIDR '{entry}' in {env_var}: {error}"))
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    cidrs.sort_unstable();
    cidrs.dedup();
    Ok(cidrs)
}

fn parse_positive_usize_env(env_var: &str, value: &str) -> Result<usize, HttpError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(HttpError::BadRequest(format!(
            "{env_var} must be a positive integer greater than zero"
        )));
    }
    let parsed = trimmed.parse::<usize>().map_err(|error| {
        HttpError::BadRequest(format!("invalid value '{trimmed}' in {env_var}: {error}"))
    })?;
    if parsed == 0 {
        return Err(HttpError::BadRequest(format!("{env_var} must be greater than zero")));
    }
    Ok(parsed)
}

fn parse_bool_env(env_var: &str, value: &str) -> Result<bool, HttpError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" => Ok(true),
        "0" | "false" | "no" | "" => Ok(false),
        other => Err(HttpError::BadRequest(format!(
            "invalid value '{other}' in {env_var}: expected true/false"
        ))),
    }
}

/// Builder for configuring and launching the HTTP server.
///
/// # Example
///
/// ```rust,ignore
/// use stateset_embedded::Commerce;
/// use stateset_http::ServerBuilder;
///
/// let commerce = Commerce::new(":memory:")?;
///
/// ServerBuilder::new_from_env(commerce)?
///     .bind("127.0.0.1:8080".parse()?)
///     .with_cors()
///     .with_request_id()
///     .with_bearer_auth("replace-me-with-a-secret")
///     .serve()
///     .await?;
/// ```
pub struct ServerBuilder {
    state: AppState,
    addr: SocketAddr,
    enable_cors: bool,
    enable_request_id: bool,
    api_bearer_token: Option<String>,
    bound_tenant_id: Option<String>,
    bound_actor_id: Option<String>,
    additional_api_bearer_bindings: Vec<AdditionalApiBearerBinding>,
    generated_default_token: bool,
    max_request_body_bytes: usize,
    request_timeout: Duration,
    authz_config: Option<AuthzConfig>,
    trust_actor_headers_for_authz: bool,
    authz_allow_unmapped_routes: bool,
    allow_unauthenticated: bool,
    trusted_gateway_controls: bool,
    rate_limit: Option<RateLimitConfig>,
    require_idempotency_keys: bool,
    background_sweeps: Option<SweepConfig>,
    /// Operator-configured `(actor id, customer id)` bindings that make an
    /// actor a customer-scoped principal.
    customer_principals: Vec<(String, String)>,
}

impl fmt::Debug for ServerBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerBuilder")
            .field("state", &"AppState { .. }")
            .field("addr", &self.addr)
            .field("enable_cors", &self.enable_cors)
            .field("enable_request_id", &self.enable_request_id)
            .field("api_bearer_token", &self.api_bearer_token.as_ref().map(|_| "<redacted>"))
            .field(
                "metrics_bearer_token",
                &self.state.metrics_bearer_auth_token().map(|_| "<redacted>"),
            )
            .field("bound_tenant_id", &self.bound_tenant_id.as_ref().map(|_| "<redacted>"))
            .field("bound_actor_id", &self.bound_actor_id.as_ref().map(|_| "<redacted>"))
            .field("additional_api_bearer_bindings", &self.additional_api_bearer_bindings.len())
            .field("generated_default_token", &self.generated_default_token)
            .field("max_request_body_bytes", &self.max_request_body_bytes)
            .field("request_timeout", &self.request_timeout)
            .field("authz_enabled", &self.authz_config.is_some())
            .field("trust_actor_headers_for_authz", &self.trust_actor_headers_for_authz)
            .field("authz_allow_unmapped_routes", &self.authz_allow_unmapped_routes)
            .field("allow_unauthenticated", &self.allow_unauthenticated)
            .field("trusted_gateway_controls", &self.trusted_gateway_controls)
            .field("rate_limit", &self.rate_limit)
            .field("require_idempotency_keys", &self.require_idempotency_keys)
            .field("background_sweeps", &self.background_sweeps)
            .field("customer_principals", &self.customer_principals.len())
            .finish()
    }
}

impl ServerBuilder {
    fn api_bearer_bindings(&self) -> Vec<AdditionalApiBearerBinding> {
        let mut bindings = Vec::with_capacity(
            usize::from(self.api_bearer_token.is_some())
                + self.additional_api_bearer_bindings.len(),
        );
        if let Some(token) = self.api_bearer_token.clone() {
            bindings.push(AdditionalApiBearerBinding::new(
                token,
                self.bound_tenant_id.clone(),
                self.bound_actor_id.clone(),
            ));
        }
        bindings.extend(self.additional_api_bearer_bindings.iter().cloned());
        bindings
    }

    fn tenant_routing_auth_error(&self) -> Option<&'static str> {
        self.state.tenant_db_dir()?;
        let bindings = self.api_bearer_bindings();
        if bindings.is_empty() {
            return Some("per-tenant database routing requires API auth to remain enabled");
        }
        if bindings.iter().any(|binding| binding.bound_tenant_id.is_none()) {
            return Some(
                "per-tenant database routing requires binding every API bearer token to a single tenant",
            );
        }
        None
    }

    /// Validate the customer-principal bindings and return them keyed by actor.
    fn customer_principal_map(&self) -> Result<HashMap<String, CustomerId>, String> {
        let mut map = HashMap::with_capacity(self.customer_principals.len());
        for (actor_id, customer_id) in &self.customer_principals {
            if !middleware::is_valid_actor_id(actor_id) {
                return Err("customer principal actor ID is invalid".to_string());
            }
            let customer =
                customer_id.trim().parse::<Uuid>().map(CustomerId::from).map_err(|_| {
                    format!("customer principal for actor '{actor_id}' is not a customer UUID")
                })?;
            match map.insert(actor_id.trim().to_owned(), customer) {
                Some(previous) if previous != customer => {
                    return Err(format!("actor '{actor_id}' is bound to more than one customer"));
                }
                _ => {}
            }
        }
        Ok(map)
    }

    fn customer_principal_error(&self) -> Option<String> {
        if self.customer_principals.is_empty() {
            return None;
        }
        if let Err(message) = self.customer_principal_map() {
            return Some(message);
        }
        if self.api_bearer_bindings().is_empty() && !self.trust_actor_headers_for_authz {
            return Some(
                "customer-scoped principals require actor-bound API authentication or explicitly \
                 trusted x-actor-id headers"
                    .to_string(),
            );
        }
        None
    }

    fn api_auth_error(&self) -> Option<String> {
        if let Some(message) = self.tenant_routing_auth_error() {
            return Some(message.to_string());
        }
        if let Some(message) = self.customer_principal_error() {
            return Some(message);
        }
        let bindings = self.api_bearer_bindings();
        if bindings.is_empty() {
            if self.authz_config.is_some() && !self.trust_actor_headers_for_authz {
                return Some(
                    "request authorization requires actor-bound API authentication or explicitly trusted x-actor-id headers"
                        .to_string(),
                );
            }
            if self.bound_actor_id.is_some() {
                return Some(
                    "actor-bound API authentication requires API auth to remain enabled"
                        .to_string(),
                );
            }
            return None;
        }

        let mut seen_tokens = HashSet::with_capacity(bindings.len());
        for binding in &bindings {
            if binding.token.trim().is_empty() {
                return Some("API bearer tokens must not be empty".to_string());
            }
            if !seen_tokens.insert(binding.token.clone()) {
                return Some("duplicate API bearer tokens are not allowed".to_string());
            }
            if let Some(bound_actor_id) = binding.bound_actor_id.as_deref()
                && !middleware::is_valid_actor_id(bound_actor_id)
            {
                return Some("bound actor ID is invalid".to_string());
            }
        }
        if self.authz_config.is_some()
            && !self.trust_actor_headers_for_authz
            && bindings.iter().any(|binding| binding.bound_actor_id.is_none())
        {
            return Some(
                "request authorization requires binding every API bearer token to a single actor or explicitly trusting x-actor-id headers"
                    .to_string(),
            );
        }
        None
    }

    /// Create a new server builder wrapping a [`Commerce`] instance.
    #[must_use]
    pub fn new(commerce: Commerce) -> Self {
        let generated_token = Uuid::new_v4().to_string();
        Self {
            state: AppState::new(commerce).with_metrics_bearer_auth(generated_token.clone()),
            addr: SocketAddr::from(DEFAULT_ADDR),
            enable_cors: false,
            enable_request_id: false,
            // Secure-by-default: API routes require an auth token unless
            // explicitly disabled.
            api_bearer_token: Some(generated_token),
            bound_tenant_id: None,
            bound_actor_id: None,
            additional_api_bearer_bindings: Vec::new(),
            generated_default_token: true,
            max_request_body_bytes: DEFAULT_REQUEST_BODY_LIMIT_BYTES,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            authz_config: None,
            trust_actor_headers_for_authz: false,
            authz_allow_unmapped_routes: false,
            allow_unauthenticated: false,
            trusted_gateway_controls: false,
            rate_limit: None,
            // Secure-by-default: money-moving create endpoints require an
            // Idempotency-Key header (HTTP 428 when missing).
            require_idempotency_keys: true,
            // Correct-by-default: the engine only expires inventory holds,
            // backorder allocations, lots and lot/serial reservations lazily,
            // when traffic touches the same rows. Without a scheduler an idle
            // SKU keeps counting holds that timed out long ago, so the server
            // runs both built-in sweeps unless an operator turns them off.
            background_sweeps: Some(SweepConfig::default()),
            customer_principals: Vec::new(),
        }
    }

    /// Override how the built-in stock and traceability sweeps are scheduled.
    #[must_use]
    pub const fn with_background_sweeps(mut self, config: SweepConfig) -> Self {
        self.background_sweeps = Some(config);
        self
    }

    /// Do not run the built-in sweeps in this process.
    ///
    /// Use this when a separate worker owns them (they are idempotent, but
    /// running them everywhere is wasted work), or when embedding the router
    /// in a host that schedules its own jobs. Expired holds are then only
    /// reclaimed lazily, by traffic on the same SKU, or by
    /// `POST /api/v1/inventory/sweeps/run`.
    #[must_use]
    pub const fn without_background_sweeps(mut self) -> Self {
        self.background_sweeps = None;
        self
    }

    /// How the built-in sweeps are scheduled, if at all.
    #[must_use]
    pub const fn background_sweeps(&self) -> Option<SweepConfig> {
        self.background_sweeps
    }

    /// Create a new server builder and apply `/metrics` network policy from environment.
    ///
    /// This is useful for startup wiring where operators configure network policy via:
    /// - `STATESET_HTTP_METRICS_IP_ALLOWLIST`
    /// - `STATESET_HTTP_METRICS_IP_CIDR_ALLOWLIST`
    /// - `STATESET_HTTP_METRICS_TRUSTED_PROXIES`
    /// - `STATESET_HTTP_METRICS_FORWARDED_MAX_BYTES`
    /// - `STATESET_HTTP_METRICS_X_FORWARDED_FOR_MAX_BYTES`
    /// - `STATESET_HTTP_METRICS_X_REAL_IP_MAX_BYTES`
    /// - `STATESET_HTTP_METRICS_AUTHORIZATION_MAX_BYTES`
    /// - `STATESET_HTTP_ALLOW_UNAUTHENTICATED`
    pub fn new_from_env(commerce: Commerce) -> Result<Self, HttpError> {
        Self::new(commerce)
            .with_metrics_network_policy_from_env()?
            .with_metrics_header_limits_from_env()?
            .with_request_body_limit_from_env()?
            .with_request_timeout_from_env()?
            .with_allow_unauthenticated_from_env()?
            .with_require_idempotency_keys_from_env()
    }

    /// Apply the unauthenticated opt-out from `STATESET_HTTP_ALLOW_UNAUTHENTICATED`.
    ///
    /// Accepts `true`/`false` (also `1`/`0`, `yes`/`no`). Unset or empty leaves
    /// the secure default (`false`) in place.
    pub fn with_allow_unauthenticated_from_env(mut self) -> Result<Self, HttpError> {
        if let Ok(raw) = std::env::var(ALLOW_UNAUTHENTICATED_ENV) {
            self.allow_unauthenticated = parse_bool_env(ALLOW_UNAUTHENTICATED_ENV, &raw)?;
        }
        Ok(self)
    }

    /// Require an `Idempotency-Key` header on money-moving create endpoints
    /// (`POST /orders`, `/payments`, `/payments/{id}/refund`, `/ap/payments`),
    /// returning HTTP 428 (Precondition Required) when it is missing.
    ///
    /// Defaults to `true`; pass `false` to let existing deployments opt out.
    #[must_use]
    pub const fn require_idempotency_keys(mut self, require: bool) -> Self {
        self.require_idempotency_keys = require;
        self
    }

    /// Apply the required-idempotency-key opt-out from
    /// `STATESET_HTTP_REQUIRE_IDEMPOTENCY_KEYS`.
    ///
    /// Accepts `true`/`false` (also `1`/`0`, `yes`/`no`). Unset or empty leaves
    /// the secure default (`true`) in place.
    pub fn with_require_idempotency_keys_from_env(self) -> Result<Self, HttpError> {
        let raw = std::env::var(REQUIRE_IDEMPOTENCY_KEYS_ENV).ok();
        self.with_require_idempotency_keys_from_value(raw.as_deref())
    }

    /// Apply the required-idempotency-key setting from an optional raw value.
    fn with_require_idempotency_keys_from_value(
        mut self,
        raw: Option<&str>,
    ) -> Result<Self, HttpError> {
        if let Some(raw) = raw {
            self.require_idempotency_keys = parse_bool_env(REQUIRE_IDEMPOTENCY_KEYS_ENV, raw)?;
        }
        Ok(self)
    }

    /// Set the bind address.
    #[must_use]
    pub const fn bind(mut self, addr: SocketAddr) -> Self {
        self.addr = addr;
        self
    }

    /// Enable CORS middleware with explicit defaults and optional env override.
    ///
    /// Set `STATESET_HTTP_ALLOWED_ORIGINS` to a comma-separated list of origins
    /// to override the localhost-only defaults.
    #[must_use]
    pub const fn with_cors(mut self) -> Self {
        self.enable_cors = true;
        self
    }

    /// Enable request-ID middleware (generates UUID, propagates in headers).
    #[must_use]
    pub const fn with_request_id(mut self) -> Self {
        self.enable_request_id = true;
        self
    }

    /// Configure bearer authentication for `/api/v1/*` endpoints.
    ///
    /// Requests to API routes must include `Authorization: Bearer <token>`.
    /// This does not change the separate `/metrics` credential. Set a stable
    /// scrape token with [`Self::with_metrics_bearer_auth`] when exposing metrics.
    #[must_use]
    pub fn with_bearer_auth(mut self, token: impl Into<String>) -> Self {
        self.api_bearer_token = Some(token.into());
        self.generated_default_token = false;
        self
    }

    fn push_bearer_auth_binding(
        &mut self,
        token: impl Into<String>,
        bound_tenant_id: Option<String>,
        bound_actor_id: Option<String>,
    ) {
        self.additional_api_bearer_bindings.push(AdditionalApiBearerBinding::new(
            token.into(),
            bound_tenant_id,
            bound_actor_id,
        ));
    }

    /// Configure bearer authentication for `/metrics`.
    #[must_use]
    pub fn with_metrics_bearer_auth(mut self, token: impl Into<String>) -> Self {
        self.state = self.state.with_metrics_bearer_auth(token);
        self
    }

    /// Disable authentication for `/metrics`.
    #[must_use]
    pub fn without_metrics_auth(mut self) -> Self {
        self.state = self.state.without_metrics_auth();
        self
    }

    /// Configure a client IP allowlist for `/metrics`.
    #[must_use]
    pub fn with_metrics_ip_allowlist<I>(mut self, ips: I) -> Self
    where
        I: IntoIterator<Item = IpAddr>,
    {
        self.state = self.state.with_metrics_ip_allowlist(ips);
        self
    }

    /// Disable `/metrics` IP allowlist checks.
    #[must_use]
    pub fn without_metrics_ip_allowlist(mut self) -> Self {
        self.state = self.state.without_metrics_ip_allowlist();
        self
    }

    /// Configure a CIDR-based client IP allowlist for `/metrics`.
    #[must_use]
    pub fn with_metrics_ip_cidr_allowlist<I>(mut self, cidrs: I) -> Self
    where
        I: IntoIterator<Item = IpCidr>,
    {
        self.state = self.state.with_metrics_ip_cidr_allowlist(cidrs);
        self
    }

    /// Disable CIDR-based `/metrics` IP allowlist checks.
    #[must_use]
    pub fn without_metrics_ip_cidr_allowlist(mut self) -> Self {
        self.state = self.state.without_metrics_ip_cidr_allowlist();
        self
    }

    /// Configure trusted proxy CIDRs for `/metrics`.
    #[must_use]
    pub fn with_metrics_trusted_proxies<I>(mut self, cidrs: I) -> Self
    where
        I: IntoIterator<Item = IpCidr>,
    {
        self.state = self.state.with_metrics_trusted_proxies(cidrs);
        self
    }

    /// Configure max accepted forwarding header lengths for `/metrics`.
    #[must_use]
    pub fn with_metrics_header_limits(mut self, limits: MetricsHeaderLimits) -> Self {
        self.state = self.state.with_metrics_header_limits(limits);
        self
    }

    /// Apply `/metrics` network policy from environment variables.
    ///
    /// Supported variables (comma-separated entries):
    /// - `STATESET_HTTP_METRICS_IP_ALLOWLIST` (exact IPs)
    /// - `STATESET_HTTP_METRICS_IP_CIDR_ALLOWLIST` (CIDRs and/or IPs)
    /// - `STATESET_HTTP_METRICS_TRUSTED_PROXIES` (CIDRs and/or IPs)
    ///
    /// If a variable is present but empty, the corresponding config is disabled.
    pub fn with_metrics_network_policy_from_env(self) -> Result<Self, HttpError> {
        let ip_allowlist = std::env::var(METRICS_IP_ALLOWLIST_ENV).ok();
        let ip_cidr_allowlist = std::env::var(METRICS_IP_CIDR_ALLOWLIST_ENV).ok();
        let trusted_proxies = std::env::var(METRICS_TRUSTED_PROXIES_ENV).ok();
        self.with_metrics_network_policy_from_values(
            ip_allowlist.as_deref(),
            ip_cidr_allowlist.as_deref(),
            trusted_proxies.as_deref(),
        )
    }

    /// Apply `/metrics` forwarding header limits from environment variables.
    ///
    /// Supported variables (positive integers in bytes):
    /// - `STATESET_HTTP_METRICS_FORWARDED_MAX_BYTES`
    /// - `STATESET_HTTP_METRICS_X_FORWARDED_FOR_MAX_BYTES`
    /// - `STATESET_HTTP_METRICS_X_REAL_IP_MAX_BYTES`
    /// - `STATESET_HTTP_METRICS_AUTHORIZATION_MAX_BYTES`
    pub fn with_metrics_header_limits_from_env(self) -> Result<Self, HttpError> {
        let forwarded = std::env::var(METRICS_FORWARDED_HEADER_MAX_BYTES_ENV).ok();
        let x_forwarded_for = std::env::var(METRICS_X_FORWARDED_FOR_HEADER_MAX_BYTES_ENV).ok();
        let x_real_ip = std::env::var(METRICS_X_REAL_IP_HEADER_MAX_BYTES_ENV).ok();
        let authorization = std::env::var(METRICS_AUTHORIZATION_HEADER_MAX_BYTES_ENV).ok();
        self.with_metrics_header_limits_from_values(
            forwarded.as_deref(),
            x_forwarded_for.as_deref(),
            x_real_ip.as_deref(),
            authorization.as_deref(),
        )
    }

    fn with_metrics_network_policy_from_values(
        mut self,
        ip_allowlist: Option<&str>,
        ip_cidr_allowlist: Option<&str>,
        trusted_proxies: Option<&str>,
    ) -> Result<Self, HttpError> {
        if let Some(raw) = ip_allowlist {
            let ips = parse_ip_allowlist_csv(METRICS_IP_ALLOWLIST_ENV, raw)?;
            self = if ips.is_empty() {
                self.without_metrics_ip_allowlist()
            } else {
                self.with_metrics_ip_allowlist(ips)
            };
        }

        if let Some(raw) = ip_cidr_allowlist {
            let cidrs = parse_ip_cidr_allowlist_csv(METRICS_IP_CIDR_ALLOWLIST_ENV, raw)?;
            self = if cidrs.is_empty() {
                self.without_metrics_ip_cidr_allowlist()
            } else {
                self.with_metrics_ip_cidr_allowlist(cidrs)
            };
        }

        if let Some(raw) = trusted_proxies {
            let cidrs = parse_ip_cidr_allowlist_csv(METRICS_TRUSTED_PROXIES_ENV, raw)?;
            self = if cidrs.is_empty() {
                self.without_metrics_trusted_proxies()
            } else {
                self.with_metrics_trusted_proxies(cidrs)
            };
        }

        Ok(self)
    }

    fn with_metrics_header_limits_from_values(
        self,
        forwarded: Option<&str>,
        x_forwarded_for: Option<&str>,
        x_real_ip: Option<&str>,
        authorization: Option<&str>,
    ) -> Result<Self, HttpError> {
        let current = self.metrics_header_limits();
        let forwarded = if let Some(raw) = forwarded {
            parse_positive_usize_env(METRICS_FORWARDED_HEADER_MAX_BYTES_ENV, raw)?
        } else {
            current.forwarded_header_value_bytes()
        };
        let x_forwarded_for = if let Some(raw) = x_forwarded_for {
            parse_positive_usize_env(METRICS_X_FORWARDED_FOR_HEADER_MAX_BYTES_ENV, raw)?
        } else {
            current.x_forwarded_for_header_value_bytes()
        };
        let x_real_ip = if let Some(raw) = x_real_ip {
            parse_positive_usize_env(METRICS_X_REAL_IP_HEADER_MAX_BYTES_ENV, raw)?
        } else {
            current.x_real_ip_header_value_bytes()
        };
        let authorization = if let Some(raw) = authorization {
            parse_positive_usize_env(METRICS_AUTHORIZATION_HEADER_MAX_BYTES_ENV, raw)?
        } else {
            current.authorization_header_value_bytes()
        };
        let limits = MetricsHeaderLimits::new_with_authorization(
            forwarded,
            x_forwarded_for,
            x_real_ip,
            authorization,
        )?;
        Ok(self.with_metrics_header_limits(limits))
    }

    /// Apply the request body size limit from `STATESET_HTTP_MAX_BODY_BYTES`.
    pub fn with_request_body_limit_from_env(self) -> Result<Self, HttpError> {
        let max_body_bytes = std::env::var(REQUEST_BODY_MAX_BYTES_ENV).ok();
        self.with_request_body_limit_from_value(max_body_bytes.as_deref())
    }

    fn with_request_body_limit_from_value(
        mut self,
        max_body_bytes: Option<&str>,
    ) -> Result<Self, HttpError> {
        if let Some(raw) = max_body_bytes {
            self.max_request_body_bytes =
                parse_positive_usize_env(REQUEST_BODY_MAX_BYTES_ENV, raw)?;
        }
        Ok(self)
    }

    /// Apply the request timeout (in seconds) from `STATESET_HTTP_REQUEST_TIMEOUT_SECS`.
    pub fn with_request_timeout_from_env(self) -> Result<Self, HttpError> {
        let timeout_secs = std::env::var(REQUEST_TIMEOUT_SECS_ENV).ok();
        self.with_request_timeout_from_value(timeout_secs.as_deref())
    }

    fn with_request_timeout_from_value(
        mut self,
        timeout_secs: Option<&str>,
    ) -> Result<Self, HttpError> {
        if let Some(raw) = timeout_secs {
            let secs = parse_positive_usize_env(REQUEST_TIMEOUT_SECS_ENV, raw)?;
            self.request_timeout = Duration::from_secs(secs as u64);
        }
        Ok(self)
    }

    /// Disable trusted proxy checks for `/metrics`.
    #[must_use]
    pub fn without_metrics_trusted_proxies(mut self) -> Self {
        self.state = self.state.without_metrics_trusted_proxies();
        self
    }

    /// Bind the configured bearer token to a single tenant.
    ///
    /// Requests using this token must present the same `x-tenant-id`.
    #[must_use]
    pub fn bind_auth_tenant(mut self, tenant_id: impl Into<String>) -> Self {
        self.bound_tenant_id = Some(tenant_id.into());
        self
    }

    /// Bind the configured bearer token to a single actor.
    ///
    /// When set, authenticated API requests are treated as this actor during
    /// authorization checks, and any conflicting `x-actor-id` header is rejected.
    #[must_use]
    pub fn bind_auth_actor(mut self, actor_id: impl Into<String>) -> Self {
        self.bound_actor_id = Some(actor_id.into());
        self
    }

    /// Configure bearer authentication and bind it to a tenant in one call.
    #[must_use]
    pub fn with_bearer_auth_for_tenant(
        self,
        token: impl Into<String>,
        tenant_id: impl Into<String>,
    ) -> Self {
        self.with_bearer_auth(token).bind_auth_tenant(tenant_id)
    }

    /// Configure bearer authentication and bind it to an actor in one call.
    #[must_use]
    pub fn with_bearer_auth_for_actor(
        self,
        token: impl Into<String>,
        actor_id: impl Into<String>,
    ) -> Self {
        self.with_bearer_auth(token).bind_auth_actor(actor_id)
    }

    /// Add an additional bearer token for `/api/v1/*` endpoints.
    ///
    /// This leaves the primary configured API token unchanged.
    #[must_use]
    pub fn add_bearer_auth(mut self, token: impl Into<String>) -> Self {
        self.push_bearer_auth_binding(token, None, None);
        self
    }

    /// Add an additional bearer token bound to a tenant.
    #[must_use]
    pub fn add_bearer_auth_for_tenant(
        mut self,
        token: impl Into<String>,
        tenant_id: impl Into<String>,
    ) -> Self {
        self.push_bearer_auth_binding(token, Some(tenant_id.into()), None);
        self
    }

    /// Add an additional bearer token bound to an actor.
    #[must_use]
    pub fn add_bearer_auth_for_actor(
        mut self,
        token: impl Into<String>,
        actor_id: impl Into<String>,
    ) -> Self {
        self.push_bearer_auth_binding(token, None, Some(actor_id.into()));
        self
    }

    /// Add an additional bearer token bound to both an actor and a tenant.
    #[must_use]
    pub fn add_bearer_auth_for_actor_and_tenant(
        mut self,
        token: impl Into<String>,
        actor_id: impl Into<String>,
        tenant_id: impl Into<String>,
    ) -> Self {
        self.push_bearer_auth_binding(token, Some(tenant_id.into()), Some(actor_id.into()));
        self
    }

    /// Add a bearer token for a **customer-scoped principal**: the token is
    /// bound to `actor_id`, and that actor may only read and mutate records
    /// owned by `customer_id` (a customer UUID).
    ///
    /// Customer-scoped principals are refused on operator-only routes and on
    /// every destructive operation, see another customer's records as `404`,
    /// have list endpoints filtered to their own records, and cannot create a
    /// record for another customer. The binding is server-side
    /// configuration: no request header can select or widen it. See
    /// `docs/src/security/http-authz.md` for the per-route classification.
    ///
    /// When an authz engine is configured, the actor also needs a role there;
    /// ownership narrows what that role allows, it never widens it.
    #[must_use]
    pub fn add_bearer_auth_for_customer(
        mut self,
        token: impl Into<String>,
        actor_id: impl Into<String>,
        customer_id: impl Into<String>,
    ) -> Self {
        let actor_id = actor_id.into();
        self.customer_principals.push((actor_id.clone(), customer_id.into()));
        self.push_bearer_auth_binding(token, None, Some(actor_id));
        self
    }

    /// Make `actor_id` a customer-scoped principal for `customer_id` without
    /// issuing a token — for actors established by an actor-bound token
    /// configured elsewhere, or by a trusted gateway's `x-actor-id` header
    /// (see [`Self::trust_actor_headers_for_authz`]).
    #[must_use]
    pub fn with_customer_principal(
        mut self,
        actor_id: impl Into<String>,
        customer_id: impl Into<String>,
    ) -> Self {
        self.customer_principals.push((actor_id.into(), customer_id.into()));
        self
    }

    /// Enable per-tenant storage using `<base_dir>/<tenant>.db`.
    #[must_use]
    pub fn with_tenant_db_dir(mut self, base_dir: impl Into<PathBuf>) -> Self {
        self.state = self.state.with_tenant_db_dir(base_dir);
        self
    }

    /// Ignore `x-tenant-id` headers when per-tenant routing is disabled.
    ///
    /// By default such requests are rejected with `400` instead of silently
    /// being served shared data. Use this escape hatch only for deployments
    /// that intentionally front a multi-tenant proxy which handles tenant
    /// isolation upstream.
    #[must_use]
    pub fn with_ignore_tenant_header(mut self) -> Self {
        self.state = self.state.with_ignore_tenant_header();
        self
    }

    /// Set the maximum number of lazily created tenant databases kept in-memory.
    #[must_use]
    pub fn with_max_tenant_dbs(mut self, max_tenant_dbs: usize) -> Self {
        self.state = self.state.with_max_tenant_dbs(max_tenant_dbs);
        self
    }

    /// Set the maximum accepted request body size for extractor-based endpoints.
    #[must_use]
    pub const fn with_max_request_body_bytes(mut self, max_request_body_bytes: usize) -> Self {
        self.max_request_body_bytes =
            if max_request_body_bytes == 0 { 1 } else { max_request_body_bytes };
        self
    }

    /// Set the per-request handler timeout duration (defaults to 30 seconds).
    ///
    /// A zero duration is clamped to 1 millisecond so requests cannot fail
    /// instantaneously due to misconfiguration.
    #[must_use]
    pub const fn with_request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = if timeout.is_zero() { Duration::from_millis(1) } else { timeout };
        self
    }

    /// Return the configured per-request timeout duration.
    #[must_use]
    pub const fn request_timeout(&self) -> Duration {
        self.request_timeout
    }

    /// Enable request authorization for `/api/v1/*` using a provided authz engine.
    ///
    /// By default, authorization expects actor identity to come from actor-bound
    /// bearer tokens. If you want to trust `x-actor-id` request headers instead,
    /// also call [`Self::trust_actor_headers_for_authz`].
    #[must_use]
    pub fn with_authz_engine(mut self, engine: AuthzEngine) -> Self {
        self.authz_config = Some(AuthzConfig::new(engine));
        self
    }

    /// Explicitly trust `x-actor-id` request headers for authorization.
    ///
    /// Use this only behind a trusted upstream that authenticates callers and
    /// strips or overwrites any client-supplied actor header. A non-loopback
    /// `serve()` also requires [`Self::with_trusted_gateway_controls`].
    #[must_use]
    pub const fn trust_actor_headers_for_authz(mut self) -> Self {
        self.trust_actor_headers_for_authz = true;
        self
    }

    /// Explicitly opt out of the fail-closed authentication startup check.
    ///
    /// By default the server refuses to start on a non-loopback bind address
    /// when no API bearer tokens are configured. Call this (or set
    /// `STATESET_HTTP_ALLOW_UNAUTHENTICATED=true`) to acknowledge the risk and
    /// serve unauthenticated API traffic anyway.
    #[must_use]
    pub const fn allow_unauthenticated(mut self) -> Self {
        self.allow_unauthenticated = true;
        self
    }

    /// Acknowledge that a trusted gateway provides authorization and rate
    /// limiting before traffic reaches this server.
    ///
    /// This only waives the non-loopback startup requirement for those two
    /// controls. It does not disable API bearer authentication; use
    /// [`Self::allow_unauthenticated`] separately if the gateway also owns
    /// authentication. Configure the gateway to strip client-supplied actor
    /// headers and enforce per-actor permissions and throttling.
    #[must_use]
    pub const fn with_trusted_gateway_controls(mut self) -> Self {
        self.trusted_gateway_controls = true;
        self
    }

    /// Fail closed on authorization for unmapped API paths.
    ///
    /// This is now the default: `/api/v1` requests that the authorization
    /// layer cannot map to a resource/action pair are denied with HTTP 403
    /// (`authz_unmapped_route`). Calling this method re-asserts the default
    /// and is kept only for source compatibility; use
    /// [`Self::allow_unmapped_authz_routes`] to opt out.
    #[deprecated(
        since = "1.26.0",
        note = "fail-closed authorization for unmapped routes is the default; \
                use `allow_unmapped_authz_routes(true)` to opt out"
    )]
    #[must_use]
    pub const fn with_strict_authz(mut self) -> Self {
        self.authz_allow_unmapped_routes = false;
        self
    }

    /// Let `/api/v1` requests with no authorization mapping bypass authz.
    ///
    /// **Security trade-off.** By default the authorization layer fails
    /// closed: a `/api/v1` request that cannot be mapped to a resource/action
    /// pair is denied with HTTP 403 (`authz_unmapped_route`). Passing `true`
    /// here restores the pre-1.25 behaviour where such requests skip
    /// authorization entirely (authentication still applies), which means
    /// every authenticated actor can reach every unmapped route regardless of
    /// role. Only takes effect when authorization is configured via
    /// [`Self::with_authz_engine`].
    #[must_use]
    pub const fn allow_unmapped_authz_routes(mut self, allow: bool) -> Self {
        self.authz_allow_unmapped_routes = allow;
        self
    }

    /// Disable API authentication (not recommended for untrusted networks).
    #[must_use]
    pub fn without_auth(mut self) -> Self {
        self.api_bearer_token = None;
        self.bound_tenant_id = None;
        self.bound_actor_id = None;
        self.additional_api_bearer_bindings.clear();
        self.generated_default_token = false;
        self
    }

    /// Enable global rate limiting with a token bucket.
    ///
    /// `requests_per_second` controls steady-state throughput; `burst_size`
    /// controls how many requests can be served in a burst before throttling.
    /// Requests exceeding the limit receive HTTP 429.
    #[must_use]
    pub const fn with_rate_limit(mut self, requests_per_second: u64, burst_size: u64) -> Self {
        self.rate_limit =
            Some(RateLimitConfig { requests_per_second, burst_size, trust_proxy_headers: false });
        self
    }

    /// Key the rate limiter by the client IP reported in `X-Forwarded-For` /
    /// `Forwarded` rather than the TCP peer address.
    ///
    /// Only enable this when every request reaches this server through a
    /// proxy you control that sets those headers; otherwise clients can choose
    /// their own bucket. Has no effect unless [`Self::with_rate_limit`] is
    /// also called. A non-loopback `serve()` also requires
    /// [`Self::with_trusted_gateway_controls`].
    #[must_use]
    pub const fn with_rate_limit_trusting_proxy_headers(mut self, trust: bool) -> Self {
        if let Some(config) = self.rate_limit.as_mut() {
            config.trust_proxy_headers = trust;
        }
        self
    }

    /// Return the configured bearer token, if auth is enabled.
    #[must_use]
    pub fn bearer_auth_token(&self) -> Option<&str> {
        self.api_bearer_token.as_deref()
    }

    /// Return the configured bearer token for `/metrics`, if enabled.
    #[must_use]
    pub fn metrics_bearer_auth_token(&self) -> Option<&str> {
        self.state.metrics_bearer_auth_token()
    }

    /// Return configured metrics IP allowlist entries, if any.
    #[must_use]
    pub fn metrics_ip_allowlist(&self) -> Option<Vec<IpAddr>> {
        self.state.metrics_ip_allowlist()
    }

    /// Return configured CIDR-based metrics IP allowlist entries, if any.
    #[must_use]
    pub fn metrics_ip_cidr_allowlist(&self) -> Option<Vec<IpCidr>> {
        self.state.metrics_ip_cidr_allowlist()
    }

    /// Return configured trusted proxy CIDRs for `/metrics`, if any.
    #[must_use]
    pub fn metrics_trusted_proxies(&self) -> Option<Vec<IpCidr>> {
        self.state.metrics_trusted_proxies()
    }

    /// Return configured max accepted forwarding header lengths for `/metrics`.
    #[must_use]
    pub const fn metrics_header_limits(&self) -> MetricsHeaderLimits {
        self.state.metrics_header_limits()
    }

    /// Build the axum [`Router`] without starting the server.
    ///
    /// Useful for testing or embedding in a larger application.
    pub fn build(self) -> Router {
        let misconfigured_auth_message = self.api_auth_error();
        let auth_bindings = self
            .api_bearer_bindings()
            .into_iter()
            .map(|binding| {
                BearerAuthBinding::new(
                    binding.token,
                    binding.bound_tenant_id,
                    binding.bound_actor_id,
                )
            })
            .collect::<Vec<_>>();
        let auth_config = if auth_bindings.is_empty() { None } else { Some(auth_bindings) };
        let trust_actor_headers_for_authz = self.trust_actor_headers_for_authz;
        let authz_allow_unmapped_routes = self.authz_allow_unmapped_routes;
        // Object-level authorization for customer-scoped principals. Layered
        // innermost (after authentication and the role check) so it sees the
        // authenticated actor; a configuration error is surfaced through
        // `misconfigured_auth_message` instead.
        let ownership = match self.customer_principal_map() {
            Ok(map) if !map.is_empty() => Some(OwnershipConfig::new(
                self.state.clone(),
                map,
                trust_actor_headers_for_authz,
                self.max_request_body_bytes,
            )),
            _ => None,
        };
        let authz_config = self.authz_config.map(|config| {
            let config = if trust_actor_headers_for_authz {
                config.with_trusted_actor_headers()
            } else {
                config
            };
            config.allow_unmapped_routes(authz_allow_unmapped_routes)
        });
        // Durable, database-backed idempotency store (with the in-memory map as
        // a read-through cache) plus the required-key gate for money-moving
        // create endpoints.
        let idempotency_layer = crate::idempotency::IdempotencyLayer::new()
            .with_required_keys(self.require_idempotency_keys)
            .with_max_body_bytes(self.max_request_body_bytes)
            .with_app_state(self.state.clone());
        let require_tenant_header = self.state.tenant_db_dir().is_some();
        let mut router = routes::api_router_with_options(
            self.max_request_body_bytes,
            idempotency_layer,
            self.request_timeout,
        )
        .with_state(self.state);
        if let Some(ownership) = ownership {
            router = router.layer(from_fn_with_state(ownership, enforce_ownership));
        }
        router = router.layer(axum::middleware::map_response(crate::error::json_client_errors));
        middleware::apply_middleware_with_tenant_requirement(
            router,
            self.enable_cors,
            self.enable_request_id,
            auth_config,
            authz_config,
            misconfigured_auth_message,
            self.rate_limit,
            require_tenant_header,
        )
    }

    /// Build the router and start serving HTTP requests with graceful OS signal
    /// shutdown (`Ctrl+C` and, on Unix, `SIGTERM`).
    ///
    /// In-flight requests are drained and background sweeps are shut down cleanly
    /// before this method returns.
    pub async fn serve(self) -> Result<(), HttpError> {
        self.serve_with_shutdown(os_shutdown_signal()).await
    }

    /// Build the router and serve HTTP requests until `shutdown` resolves.
    ///
    /// Drains in-flight HTTP connections and stops background sweeps cleanly
    /// before returning.
    pub async fn serve_with_shutdown<F>(self, shutdown: F) -> Result<(), HttpError>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let token = self.api_bearer_token.clone();
        let api_token_count = self.api_bearer_bindings().len();
        let metrics_token = self.state.metrics_bearer_auth_token().map(ToOwned::to_owned);
        let trusted_proxy_count = self.state.metrics_trusted_proxies().map_or(0, |v| v.len());
        let metrics_header_limits = self.state.metrics_header_limits();
        let bound_tenant_id = self.bound_tenant_id.clone();
        let bound_actor_id = self.bound_actor_id.clone();
        let generated_default_token = self.generated_default_token;
        let authz_enabled = self.authz_config.is_some();
        let rate_limit_enabled = self.rate_limit.is_some();
        let trusted_gateway_controls = self.trusted_gateway_controls;
        let trust_actor_headers_for_authz = self.trust_actor_headers_for_authz;
        let addr = self.addr;

        if !addr.ip().is_loopback() && generated_default_token {
            return Err(HttpError::BadRequest(format!(
                "Refusing to start with a generated API bearer token on non-loopback address \
                 {addr}. Configure an operator-owned token with \
                 ServerBuilder::with_bearer_auth (or an actor/tenant-bound variant), or \
                 explicitly opt out with ServerBuilder::without_auth().allow_unauthenticated()."
            )));
        }

        if api_token_count == 0 && !self.allow_unauthenticated {
            if addr.ip().is_loopback() {
                tracing::warn!(
                    "No API authentication configured on a loopback bind. Configure a bearer \
                     token with ServerBuilder::with_bearer_auth before exposing this server."
                );
            } else {
                return Err(HttpError::BadRequest(format!(
                    "Refusing to start without API authentication on non-loopback address \
                     {addr}. Configure a bearer token with ServerBuilder::with_bearer_auth (or \
                     add_bearer_auth_for_actor/add_bearer_auth_for_tenant), or explicitly opt \
                     out with ServerBuilder::allow_unauthenticated() or \
                     {ALLOW_UNAUTHENTICATED_ENV}=true."
                )));
            }
        }

        if let Some(message) = self.api_auth_error() {
            return Err(HttpError::BadRequest(format!("Refusing to start: {message}")));
        }

        let strict_cnsa2 = crate::routes::kernel::is_http_cnsa2_strict_enabled();
        let pq_policy_env = std::env::var(crate::routes::kernel::PQ_FINALITY_POLICY_ENV).ok();
        let cors_origins_env = std::env::var("STATESET_HTTP_ALLOWED_ORIGINS").ok();
        validate_startup_security_from_values(
            addr.ip().is_loopback(),
            strict_cnsa2,
            self.allow_unauthenticated,
            self.require_idempotency_keys,
            metrics_token.is_some() || self.state.has_metrics_ip_allowlist(),
            self.trusted_gateway_controls,
            self.enable_cors,
            pq_policy_env.as_deref(),
            cors_origins_env.as_deref(),
        )?;

        if !addr.ip().is_loopback() && !self.trusted_gateway_controls {
            if trust_actor_headers_for_authz {
                return Err(HttpError::BadRequest(
                    "Refusing to trust client-supplied actor headers on a non-loopback address. \
                     Bind bearer tokens to actors or explicitly acknowledge a trusted gateway \
                     with ServerBuilder::with_trusted_gateway_controls."
                        .to_string(),
                ));
            }
            if self.rate_limit.as_ref().is_some_and(|config| config.trust_proxy_headers) {
                return Err(HttpError::BadRequest(
                    "Refusing to trust client-supplied proxy headers for rate limiting on a \
                     non-loopback address. Use peer IPs or explicitly acknowledge a trusted \
                     gateway with ServerBuilder::with_trusted_gateway_controls."
                        .to_string(),
                ));
            }
            if !authz_enabled || self.authz_allow_unmapped_routes {
                return Err(HttpError::BadRequest(
                    "Refusing to start on a non-loopback address without fail-closed API \
                     authorization. Configure ServerBuilder::with_authz_engine or explicitly \
                     acknowledge upstream authorization with \
                     ServerBuilder::with_trusted_gateway_controls."
                        .to_string(),
                ));
            }
            if !rate_limit_enabled {
                return Err(HttpError::BadRequest(
                    "Refusing to start on a non-loopback address without rate limiting. \
                     Configure ServerBuilder::with_rate_limit or explicitly acknowledge \
                     upstream throttling with ServerBuilder::with_trusted_gateway_controls."
                        .to_string(),
                ));
            }
        }

        // Start the built-in sweeps alongside the listener. They run on their
        // own OS thread (blocking repository calls must not sit on an axum
        // worker); the handle is held for the lifetime of `serve` and stops
        // the loop when the server returns.
        let sweeps = match self.background_sweeps {
            Some(config) => match spawn_background_sweeps(&self.state.commerce_arc(), config) {
                Ok(handle) => {
                    tracing::info!(
                        reservation_interval_secs = config.reservation_interval.as_secs(),
                        traceability_interval_secs = config.traceability_interval.as_secs(),
                        "Background inventory and traceability sweeps started"
                    );
                    if self.state.tenant_db_dir().is_some() {
                        tracing::warn!(
                            "Per-tenant database routing is enabled: the background sweeps run \
                             against the DEFAULT engine only. Sweep a tenant database with \
                             POST /api/v1/inventory/sweeps/run and its x-tenant-id header."
                        );
                    }
                    Some(handle)
                }
                Err(err) => {
                    return Err(HttpError::InternalError(format!(
                        "Refusing to start: background sweeps could not be scheduled: {err}"
                    )));
                }
            },
            None => {
                tracing::warn!(
                    "Background sweeps are disabled: expired inventory holds, backorder \
                     allocations and lot/serial reservations are only reclaimed by traffic on \
                     the same rows, or by POST /api/v1/inventory/sweeps/run"
                );
                None
            }
        };

        let app = self.build();

        tracing::info!("StateSet HTTP listening on {addr}");
        if let Some(token) = token.as_deref() {
            tracing::info!("API bearer authentication is enabled for /api/v1/*");
            if api_token_count > 1 {
                tracing::info!(api_token_count, "Multiple API bearer tokens are configured");
            }
            if let Some(bound_tenant_id) = bound_tenant_id.as_deref() {
                tracing::info!(
                    tenant_id = %bound_tenant_id,
                    "API token is bound to a specific tenant"
                );
            }
            if let Some(bound_actor_id) = bound_actor_id.as_deref() {
                tracing::info!(
                    actor_id = %bound_actor_id,
                    "API token is bound to a specific actor"
                );
            }
            if generated_default_token {
                tracing::warn!(
                    "Using generated bearer token. Persist it and rotate for production deployments."
                );
                let preview: String = token.chars().take(8).collect();
                tracing::info!(
                    token_preview = %preview,
                    token_length = token.len(),
                    "Generated API bearer token (redacted preview)"
                );
            }
        } else if api_token_count > 0 {
            tracing::info!("API bearer authentication is enabled for /api/v1/*");
            tracing::info!(api_token_count, "Multiple API bearer tokens are configured");
        } else {
            tracing::warn!("API authentication is disabled for /api/v1/*");
        }
        if authz_enabled && bound_actor_id.is_none() && trust_actor_headers_for_authz {
            tracing::warn!(
                "Request authorization is enabled for /api/v1/*; ensure x-actor-id is set by a trusted upstream"
            );
        }
        if !addr.ip().is_loopback() && trusted_gateway_controls {
            tracing::info!(
                authz_enabled,
                rate_limit_enabled,
                "Trusted gateway authorization and rate limiting acknowledged for public bind"
            );
        }

        if metrics_token.is_some() {
            tracing::info!("Metrics bearer authentication is enabled for /metrics");
        } else if !addr.ip().is_loopback() {
            tracing::warn!(
                "Metrics authentication is disabled for /metrics on a non-loopback bind"
            );
        }
        if trusted_proxy_count > 0 {
            tracing::info!(
                trusted_proxy_count,
                "Metrics forwarded headers are trusted only for configured proxy CIDRs"
            );
        }
        tracing::info!(
            forwarded_header_max_bytes = metrics_header_limits.forwarded_header_value_bytes(),
            x_forwarded_for_header_max_bytes =
                metrics_header_limits.x_forwarded_for_header_value_bytes(),
            x_real_ip_header_max_bytes = metrics_header_limits.x_real_ip_header_value_bytes(),
            authorization_header_max_bytes =
                metrics_header_limits.authorization_header_value_bytes(),
            "Metrics header byte limits configured"
        );

        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .map_err(|e| HttpError::InternalError(format!("Failed to bind: {e}")))?;

        let outcome =
            axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                .with_graceful_shutdown(shutdown)
                .await
                .map_err(|e| HttpError::InternalError(format!("Server error: {e}")));

        if let Some(sweeps) = sweeps {
            sweeps.shutdown().await;
        }
        outcome?;

        Ok(())
    }
}

#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn validate_startup_security_from_values(
    is_loopback: bool,
    strict_cnsa2: bool,
    allow_unauthenticated: bool,
    require_idempotency_keys: bool,
    has_metrics_protection: bool,
    trusted_gateway_controls: bool,
    enable_cors: bool,
    pq_policy_env: Option<&str>,
    cors_origins_env: Option<&str>,
) -> Result<(), HttpError> {
    let trimmed_pq = pq_policy_env.map(str::trim).filter(|s| !s.is_empty());
    if let Some(raw) = trimmed_pq {
        crate::routes::kernel::validate_operator_pq_finality_policy_json(raw, strict_cnsa2)
            .map_err(|err| HttpError::BadRequest(format!("Refusing to start: {err}")))?;
    }

    if !is_loopback && strict_cnsa2 {
        if trimmed_pq.is_none() {
            return Err(HttpError::BadRequest(format!(
                "Refusing to start on a non-loopback address in CNSA 2.0 strict mode without \
                 operator-configured {} witness policy.",
                crate::routes::kernel::PQ_FINALITY_POLICY_ENV
            )));
        }
        if allow_unauthenticated {
            return Err(HttpError::BadRequest(
                "Refusing to start with allow_unauthenticated on a non-loopback address in CNSA \
                 2.0 strict mode."
                    .to_string(),
            ));
        }
        if !require_idempotency_keys {
            return Err(HttpError::BadRequest(
                "Refusing to disable required idempotency keys on a non-loopback address in CNSA \
                 2.0 strict mode."
                    .to_string(),
            ));
        }
    }

    if !is_loopback && !has_metrics_protection && !trusted_gateway_controls {
        return Err(HttpError::BadRequest(
            "Refusing to expose /metrics without authentication or an IP/CIDR allowlist on a \
             non-loopback address. Configure metrics auth, a metrics IP allowlist, or acknowledge \
             upstream gateway controls with ServerBuilder::with_trusted_gateway_controls."
                .to_string(),
        ));
    }

    if !is_loopback
        && enable_cors
        && let Some(raw_origins) = cors_origins_env
        && raw_origins.split(',').any(|origin| origin.trim() == "*")
    {
        return Err(HttpError::BadRequest(
            "Refusing to start on a non-loopback address with wildcard '*' in \
             STATESET_HTTP_ALLOWED_ORIGINS. List explicit allowed origins instead."
                .to_string(),
        ));
    }

    Ok(())
}

async fn os_shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %err, "failed to install Ctrl+C handler");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                let _ = stream.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "failed to install SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("received Ctrl+C, draining StateSet HTTP server"),
        () = terminate => tracing::info!("received SIGTERM, draining StateSet HTTP server"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use stateset_authz::{AuthzEngineBuilder, Role};
    use tower::ServiceExt;
    use uuid::Uuid;

    fn test_commerce() -> Commerce {
        Commerce::new(":memory:").expect("in-memory Commerce")
    }

    #[test]
    fn builder_default_addr() {
        let builder = ServerBuilder::new(test_commerce());
        assert_eq!(builder.addr, SocketAddr::from(DEFAULT_ADDR));
        assert!(!builder.enable_cors);
        assert!(!builder.enable_request_id);
        assert!(builder.api_bearer_token.is_some());
        assert!(builder.metrics_bearer_auth_token().is_some());
        assert_eq!(builder.metrics_header_limits(), MetricsHeaderLimits::default());
        assert!(builder.bound_tenant_id.is_none());
        assert!(builder.bound_actor_id.is_none());
        assert!(builder.additional_api_bearer_bindings.is_empty());
        assert_eq!(builder.max_request_body_bytes, DEFAULT_REQUEST_BODY_LIMIT_BYTES);
        assert!(builder.authz_config.is_none());
        assert!(!builder.trust_actor_headers_for_authz);
    }

    #[test]
    fn builder_runs_background_sweeps_by_default() {
        // The engine only reclaims expired holds lazily, so the sweeps must be
        // on unless an operator turns them off.
        let builder = ServerBuilder::new(test_commerce());
        assert!(builder.background_sweeps().is_some(), "sweeps must default to on");
        assert!(
            ServerBuilder::new(test_commerce())
                .without_background_sweeps()
                .background_sweeps()
                .is_none()
        );
        let custom = SweepConfig::default()
            .with_intervals(std::time::Duration::from_secs(5), std::time::Duration::from_secs(7));
        let builder = ServerBuilder::new(test_commerce()).with_background_sweeps(custom);
        assert_eq!(builder.background_sweeps(), Some(custom));
    }

    #[test]
    fn builder_with_bind() {
        let addr: SocketAddr = "0.0.0.0:8080".parse().unwrap();
        let builder = ServerBuilder::new(test_commerce()).bind(addr);
        assert_eq!(builder.addr, addr);
    }

    #[test]
    fn builder_with_cors() {
        let builder = ServerBuilder::new(test_commerce()).with_cors();
        assert!(builder.enable_cors);
    }

    #[test]
    fn builder_with_request_id() {
        let builder = ServerBuilder::new(test_commerce()).with_request_id();
        assert!(builder.enable_request_id);
    }

    #[test]
    fn builder_with_bearer_auth() {
        let builder = ServerBuilder::new(test_commerce());
        let default_metrics_token = builder
            .metrics_bearer_auth_token()
            .expect("builder should start with metrics auth")
            .to_string();
        let builder = builder.with_bearer_auth("test-token");
        assert_eq!(builder.bearer_auth_token(), Some("test-token"));
        assert_eq!(builder.metrics_bearer_auth_token(), Some(default_metrics_token.as_str()));
        assert!(builder.bound_tenant_id.is_none());
        assert!(builder.bound_actor_id.is_none());
    }

    #[test]
    fn builder_with_metrics_bearer_auth() {
        let builder = ServerBuilder::new(test_commerce()).with_metrics_bearer_auth("metrics-token");
        assert_eq!(builder.metrics_bearer_auth_token(), Some("metrics-token"));
    }

    #[test]
    fn builder_with_bearer_auth_keeps_explicit_metrics_token() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_bearer_auth("metrics-token")
            .with_bearer_auth("api-token");
        assert_eq!(builder.bearer_auth_token(), Some("api-token"));
        assert_eq!(builder.metrics_bearer_auth_token(), Some("metrics-token"));
    }

    #[test]
    fn builder_with_metrics_ip_allowlist() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_ip_allowlist(["127.0.0.1".parse().unwrap(), "10.0.0.1".parse().unwrap()]);

        let allowlist = builder.metrics_ip_allowlist().unwrap();
        assert_eq!(allowlist.len(), 2);
    }

    #[test]
    fn parse_ip_allowlist_csv_parses_and_sorts_unique_values() {
        let parsed =
            parse_ip_allowlist_csv(METRICS_IP_ALLOWLIST_ENV, "127.0.0.1, 10.0.0.1,127.0.0.1")
                .unwrap();
        assert_eq!(
            parsed,
            vec!["10.0.0.1".parse::<IpAddr>().unwrap(), "127.0.0.1".parse::<IpAddr>().unwrap()]
        );
    }

    #[test]
    fn parse_ip_cidr_allowlist_csv_rejects_invalid_entries() {
        let err = parse_ip_cidr_allowlist_csv(METRICS_IP_CIDR_ALLOWLIST_ENV, "10.0.0.0/8,bogus")
            .expect_err("should reject invalid CIDR");
        assert!(err.to_string().contains(METRICS_IP_CIDR_ALLOWLIST_ENV));
    }

    #[test]
    fn builder_with_metrics_ip_cidr_allowlist() {
        let builder = ServerBuilder::new(test_commerce()).with_metrics_ip_cidr_allowlist([
            "10.0.0.0/8".parse().unwrap(),
            "127.0.0.1".parse().unwrap(),
        ]);

        let cidrs = builder.metrics_ip_cidr_allowlist().unwrap();
        assert_eq!(cidrs, vec!["10.0.0.0/8".parse().unwrap(), "127.0.0.1/32".parse().unwrap()]);
    }

    #[test]
    fn builder_with_metrics_trusted_proxies() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_trusted_proxies(["10.0.0.0/8".parse().unwrap()]);
        let proxies = builder.metrics_trusted_proxies().unwrap();
        assert_eq!(proxies, vec!["10.0.0.0/8".parse().unwrap()]);
    }

    #[test]
    fn builder_with_metrics_header_limits() {
        let limits = MetricsHeaderLimits::new(1024, 1536, 256).unwrap();
        let builder = ServerBuilder::new(test_commerce()).with_metrics_header_limits(limits);
        assert_eq!(builder.metrics_header_limits(), limits);
    }

    #[test]
    fn builder_with_metrics_network_policy_from_env() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_network_policy_from_values(
                Some("127.0.0.1"),
                Some("10.0.0.0/8"),
                Some("10.1.0.0/16"),
            )
            .expect("policy should parse");

        assert_eq!(builder.metrics_ip_allowlist(), Some(vec!["127.0.0.1".parse().unwrap()]));
        assert_eq!(builder.metrics_ip_cidr_allowlist(), Some(vec!["10.0.0.0/8".parse().unwrap()]));
        assert_eq!(builder.metrics_trusted_proxies(), Some(vec!["10.1.0.0/16".parse().unwrap()]));
    }

    #[test]
    fn builder_with_metrics_network_policy_from_env_can_disable_lists_with_empty_values() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_ip_allowlist(["127.0.0.1".parse().unwrap()])
            .with_metrics_ip_cidr_allowlist(["10.0.0.0/8".parse().unwrap()])
            .with_metrics_trusted_proxies(["10.1.0.0/16".parse().unwrap()])
            .with_metrics_network_policy_from_values(Some("   "), Some(","), Some("  ,  "))
            .expect("empty policy values should disable lists");

        assert!(builder.metrics_ip_allowlist().is_none());
        assert!(builder.metrics_ip_cidr_allowlist().is_none());
        assert!(builder.metrics_trusted_proxies().is_none());
    }

    #[test]
    fn parse_positive_usize_env_rejects_zero_and_empty_values() {
        let zero =
            parse_positive_usize_env(METRICS_X_REAL_IP_HEADER_MAX_BYTES_ENV, "0").unwrap_err();
        assert!(zero.to_string().contains("greater than zero"));

        let empty =
            parse_positive_usize_env(METRICS_X_REAL_IP_HEADER_MAX_BYTES_ENV, "   ").unwrap_err();
        assert!(empty.to_string().contains("positive integer"));
    }

    #[test]
    fn builder_with_metrics_header_limits_from_values() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_header_limits_from_values(
                Some("1024"),
                Some("1536"),
                Some("256"),
                Some("768"),
            )
            .expect("limits should parse");
        let limits = builder.metrics_header_limits();
        assert_eq!(limits.forwarded_header_value_bytes(), 1024);
        assert_eq!(limits.x_forwarded_for_header_value_bytes(), 1536);
        assert_eq!(limits.x_real_ip_header_value_bytes(), 256);
        assert_eq!(limits.authorization_header_value_bytes(), 768);
    }

    #[test]
    fn builder_with_metrics_header_limits_from_values_applies_partial_overrides() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_header_limits_from_values(None, Some("4096"), None, None)
            .expect("partial limits should parse");
        let limits = builder.metrics_header_limits();
        assert_eq!(
            limits.forwarded_header_value_bytes(),
            MetricsHeaderLimits::DEFAULT_FORWARDED_HEADER_VALUE_BYTES
        );
        assert_eq!(limits.x_forwarded_for_header_value_bytes(), 4096);
        assert_eq!(
            limits.x_real_ip_header_value_bytes(),
            MetricsHeaderLimits::DEFAULT_X_REAL_IP_HEADER_VALUE_BYTES
        );
        assert_eq!(
            limits.authorization_header_value_bytes(),
            MetricsHeaderLimits::DEFAULT_AUTHORIZATION_HEADER_VALUE_BYTES
        );
    }

    #[test]
    fn builder_with_request_body_limit() {
        let builder = ServerBuilder::new(test_commerce()).with_max_request_body_bytes(4096);
        assert_eq!(builder.max_request_body_bytes, 4096);
    }

    #[test]
    fn builder_with_request_body_limit_from_value() {
        let builder = ServerBuilder::new(test_commerce())
            .with_request_body_limit_from_value(Some("8192"))
            .expect("request body limit should parse");
        assert_eq!(builder.max_request_body_bytes, 8192);
    }

    #[test]
    fn builder_with_authz_engine() {
        let engine = AuthzEngineBuilder::new()
            .add_role(Role::viewer())
            .assign_role("viewer-1", "viewer")
            .build();
        let builder = ServerBuilder::new(test_commerce()).with_authz_engine(engine);
        assert!(builder.authz_config.is_some());
    }

    #[test]
    fn builder_trusts_actor_headers_for_authz() {
        let builder = ServerBuilder::new(test_commerce()).trust_actor_headers_for_authz();
        assert!(builder.trust_actor_headers_for_authz);
    }

    #[test]
    fn builder_with_bearer_auth_for_actor() {
        let builder = ServerBuilder::new(test_commerce())
            .with_bearer_auth_for_actor("actor-token", "admin-1");
        assert_eq!(builder.bearer_auth_token(), Some("actor-token"));
        assert_eq!(builder.bound_actor_id.as_deref(), Some("admin-1"));
    }

    #[test]
    fn builder_adds_additional_actor_bound_token() {
        let builder = ServerBuilder::new(test_commerce())
            .without_auth()
            .add_bearer_auth_for_actor("viewer-token", "viewer-1");
        assert!(builder.bearer_auth_token().is_none());
        assert_eq!(builder.additional_api_bearer_bindings.len(), 1);
        assert_eq!(builder.additional_api_bearer_bindings[0].token, "viewer-token");
        assert_eq!(
            builder.additional_api_bearer_bindings[0].bound_actor_id.as_deref(),
            Some("viewer-1")
        );
    }

    #[test]
    fn builder_with_bearer_auth_for_tenant() {
        let builder = ServerBuilder::new(test_commerce())
            .with_bearer_auth_for_tenant("tenant-token", "tenant-1");
        assert_eq!(builder.bearer_auth_token(), Some("tenant-token"));
        assert_eq!(builder.bound_tenant_id.as_deref(), Some("tenant-1"));
    }

    #[test]
    fn builder_without_auth() {
        let builder = ServerBuilder::new(test_commerce())
            .with_bearer_auth_for_tenant("token", "tenant-1")
            .bind_auth_actor("admin-1")
            .without_auth();
        assert!(builder.bearer_auth_token().is_none());
        assert!(builder.metrics_bearer_auth_token().is_some());
        assert!(builder.bound_tenant_id.is_none());
        assert!(builder.bound_actor_id.is_none());
    }

    #[test]
    fn builder_allow_unauthenticated_flag() {
        let builder = ServerBuilder::new(test_commerce());
        assert!(!builder.allow_unauthenticated, "secure default must be false");
        let builder = builder.allow_unauthenticated();
        assert!(builder.allow_unauthenticated);
    }

    #[test]
    fn builder_require_idempotency_keys_flag() {
        let builder = ServerBuilder::new(test_commerce());
        assert!(builder.require_idempotency_keys, "secure default must require keys");
        let builder = builder.require_idempotency_keys(false);
        assert!(!builder.require_idempotency_keys);
    }

    #[test]
    fn builder_require_idempotency_keys_from_value() {
        let builder = ServerBuilder::new(test_commerce())
            .with_require_idempotency_keys_from_value(Some("false"))
            .expect("false should parse");
        assert!(!builder.require_idempotency_keys);

        let builder = ServerBuilder::new(test_commerce())
            .with_require_idempotency_keys_from_value(None)
            .expect("unset keeps default");
        assert!(builder.require_idempotency_keys, "unset must keep the secure default");

        assert!(
            ServerBuilder::new(test_commerce())
                .with_require_idempotency_keys_from_value(Some("banana"))
                .is_err(),
            "invalid values must be rejected"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn built_server_returns_428_on_keyless_payment_create_by_default() {
        use tower::ServiceExt as _;
        let app = ServerBuilder::new(test_commerce()).without_auth().build();
        let response = app
            .oneshot(
                axum::http::Request::post("/api/v1/payments")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::PRECONDITION_REQUIRED);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn built_server_allows_keyless_payment_create_when_opted_out() {
        use tower::ServiceExt as _;
        let app = ServerBuilder::new(test_commerce())
            .without_auth()
            .require_idempotency_keys(false)
            .build();
        let response = app
            .oneshot(
                axum::http::Request::post("/api/v1/payments")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_ne!(
            response.status(),
            axum::http::StatusCode::PRECONDITION_REQUIRED,
            "opt-out must disable the 428 gate"
        );
    }

    #[test]
    fn builder_authz_fails_closed_on_unmapped_routes_by_default() {
        let builder = ServerBuilder::new(test_commerce());
        assert!(!builder.authz_allow_unmapped_routes, "default must fail closed");
        let builder = builder.allow_unmapped_authz_routes(true);
        assert!(builder.authz_allow_unmapped_routes);
        #[allow(deprecated)]
        let builder = builder.with_strict_authz();
        assert!(!builder.authz_allow_unmapped_routes, "with_strict_authz re-asserts the default");
    }

    #[test]
    fn parse_bool_env_accepts_expected_values() {
        for raw in ["1", "true", "TRUE", "yes"] {
            assert!(matches!(parse_bool_env("TEST_ENV", raw), Ok(true)), "raw={raw}");
        }
        for raw in ["0", "false", "no", "", "  "] {
            assert!(matches!(parse_bool_env("TEST_ENV", raw), Ok(false)), "raw={raw}");
        }
        assert!(parse_bool_env("TEST_ENV", "maybe").is_err());
    }

    #[tokio::test]
    async fn serve_refuses_non_loopback_bind_without_auth() {
        let err = ServerBuilder::new(test_commerce())
            .without_auth()
            .bind("192.0.2.1:0".parse().expect("socket addr"))
            .serve()
            .await
            .expect_err("must refuse to start without auth on a non-loopback bind");
        match err {
            HttpError::BadRequest(message) => {
                assert!(message.contains("Refusing to start"), "message: {message}");
                assert!(message.contains("allow_unauthenticated"), "message: {message}");
                assert!(message.contains("STATESET_HTTP_ALLOW_UNAUTHENTICATED"));
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[tokio::test]
    async fn serve_refuses_generated_token_on_non_loopback_bind() {
        let err = ServerBuilder::new(test_commerce())
            .bind("192.0.2.1:0".parse().expect("socket addr"))
            .serve()
            .await
            .expect_err("public bind must require an operator-owned bearer token");
        match err {
            HttpError::BadRequest(message) => {
                assert!(message.contains("generated API bearer token"), "message: {message}");
                assert!(message.contains("with_bearer_auth"), "message: {message}");
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[tokio::test]
    async fn explicit_token_reaches_non_loopback_bind() {
        let err = ServerBuilder::new(test_commerce())
            .with_bearer_auth("operator-token")
            .with_trusted_gateway_controls()
            .bind("192.0.2.1:0".parse().expect("socket addr"))
            .serve()
            .await
            .expect_err("bind to TEST-NET-1 must fail");
        match err {
            HttpError::InternalError(message) => {
                assert!(message.contains("Failed to bind"), "message: {message}");
            }
            other => panic!("expected bind failure, got: {other:?}"),
        }
    }

    #[tokio::test]
    async fn empty_explicit_token_does_not_pass_public_startup() {
        let err = ServerBuilder::new(test_commerce())
            .with_bearer_auth("  ")
            .bind("192.0.2.1:0".parse().expect("socket addr"))
            .serve()
            .await
            .expect_err("blank bearer token must fail before binding");
        match err {
            HttpError::BadRequest(message) => {
                assert!(message.contains("must not be empty"), "message: {message}");
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[tokio::test]
    async fn public_bind_requires_authz_and_rate_limit_or_trusted_gateway() {
        let addr = "192.0.2.1:0".parse().expect("socket addr");
        let no_authz = ServerBuilder::new(test_commerce())
            .with_bearer_auth("operator-token")
            .with_rate_limit(100, 100)
            .bind(addr)
            .serve()
            .await
            .expect_err("public bind without authz must fail");
        assert!(
            matches!(no_authz, HttpError::BadRequest(message) if message.contains("fail-closed API authorization"))
        );

        let engine = AuthzEngineBuilder::new()
            .add_role(Role::viewer())
            .assign_role("viewer-1", "viewer")
            .build();
        let no_rate_limit = ServerBuilder::new(test_commerce())
            .with_bearer_auth_for_actor("viewer-token", "viewer-1")
            .with_authz_engine(engine)
            .bind(addr)
            .serve()
            .await
            .expect_err("public bind without rate limit must fail");
        assert!(
            matches!(no_rate_limit, HttpError::BadRequest(message) if message.contains("without rate limiting"))
        );

        let engine = AuthzEngineBuilder::new()
            .add_role(Role::viewer())
            .assign_role("viewer-1", "viewer")
            .build();
        let unmapped_bypass = ServerBuilder::new(test_commerce())
            .with_bearer_auth_for_actor("viewer-token", "viewer-1")
            .with_authz_engine(engine)
            .with_rate_limit(100, 100)
            .allow_unmapped_authz_routes(true)
            .bind(addr)
            .serve()
            .await
            .expect_err("public bind with unmapped authz bypass must fail");
        assert!(
            matches!(unmapped_bypass, HttpError::BadRequest(message) if message.contains("fail-closed API authorization"))
        );
    }

    #[tokio::test]
    async fn public_bind_with_internal_controls_reaches_listener() {
        let engine = AuthzEngineBuilder::new()
            .add_role(Role::viewer())
            .assign_role("viewer-1", "viewer")
            .build();
        let err = ServerBuilder::new(test_commerce())
            .with_bearer_auth_for_actor("viewer-token", "viewer-1")
            .with_authz_engine(engine)
            .with_rate_limit(100, 100)
            .bind("192.0.2.1:0".parse().expect("socket addr"))
            .serve()
            .await
            .expect_err("bind to TEST-NET-1 must fail");
        assert!(
            matches!(err, HttpError::InternalError(message) if message.contains("Failed to bind"))
        );
    }

    #[tokio::test]
    async fn public_bind_rejects_untrusted_identity_and_rate_limit_headers() {
        let addr = "192.0.2.1:0".parse().expect("socket addr");
        let engine = AuthzEngineBuilder::new()
            .add_role(Role::viewer())
            .assign_role("viewer-1", "viewer")
            .build();
        let actor_header = ServerBuilder::new(test_commerce())
            .with_bearer_auth("operator-token")
            .with_authz_engine(engine)
            .trust_actor_headers_for_authz()
            .with_rate_limit(100, 100)
            .bind(addr)
            .serve()
            .await
            .expect_err("public clients must not choose their actor identity");
        assert!(
            matches!(actor_header, HttpError::BadRequest(message) if message.contains("actor headers"))
        );

        let engine = AuthzEngineBuilder::new()
            .add_role(Role::viewer())
            .assign_role("viewer-1", "viewer")
            .build();
        let proxy_header = ServerBuilder::new(test_commerce())
            .with_bearer_auth_for_actor("viewer-token", "viewer-1")
            .with_authz_engine(engine)
            .with_rate_limit(100, 100)
            .with_rate_limit_trusting_proxy_headers(true)
            .bind(addr)
            .serve()
            .await
            .expect_err("public clients must not choose their rate-limit bucket");
        assert!(
            matches!(proxy_header, HttpError::BadRequest(message) if message.contains("proxy headers"))
        );
    }

    #[tokio::test]
    async fn allow_unauthenticated_bypasses_non_loopback_refusal() {
        // 192.0.2.1 (TEST-NET-1) is not locally assigned, so binding fails —
        // reaching the bind step proves the fail-closed check was opted out of.
        let err = ServerBuilder::new(test_commerce())
            .without_auth()
            .allow_unauthenticated()
            .with_trusted_gateway_controls()
            .bind("192.0.2.1:0".parse().expect("socket addr"))
            .serve()
            .await
            .expect_err("bind to TEST-NET-1 must fail");
        match err {
            HttpError::InternalError(message) => {
                assert!(message.contains("Failed to bind"), "message: {message}");
            }
            other => panic!("expected bind failure, got: {other:?}"),
        }
    }

    #[tokio::test]
    async fn serve_allows_loopback_bind_without_auth() {
        let serve_future = ServerBuilder::new(test_commerce())
            .without_auth()
            .bind("127.0.0.1:0".parse().expect("socket addr"))
            .serve();
        // The server must start (and then block serving); a quick return would
        // be a startup refusal.
        let result =
            tokio::time::timeout(std::time::Duration::from_millis(500), serve_future).await;
        assert!(result.is_err(), "loopback bind without auth must start and keep serving");
    }

    #[test]
    fn builder_without_metrics_auth() {
        let builder = ServerBuilder::new(test_commerce()).without_metrics_auth();
        assert!(builder.bearer_auth_token().is_some());
        assert!(builder.metrics_bearer_auth_token().is_none());
    }

    #[test]
    fn builder_without_metrics_ip_allowlist() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_ip_allowlist(["127.0.0.1".parse().unwrap()])
            .without_metrics_ip_allowlist();
        assert!(builder.metrics_ip_allowlist().is_none());
    }

    #[test]
    fn builder_without_metrics_ip_cidr_allowlist() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_ip_cidr_allowlist(["10.0.0.0/8".parse().unwrap()])
            .without_metrics_ip_cidr_allowlist();
        assert!(builder.metrics_ip_cidr_allowlist().is_none());
    }

    #[test]
    fn builder_without_metrics_trusted_proxies() {
        let builder = ServerBuilder::new(test_commerce())
            .with_metrics_trusted_proxies(["10.0.0.0/8".parse().unwrap()])
            .without_metrics_trusted_proxies();
        assert!(builder.metrics_trusted_proxies().is_none());
    }

    #[test]
    fn builder_chaining() {
        let addr: SocketAddr = "0.0.0.0:9090".parse().unwrap();
        let builder = ServerBuilder::new(test_commerce())
            .bind(addr)
            .with_cors()
            .with_request_id()
            .with_bearer_auth("chain-token")
            .bind_auth_tenant("chain-tenant")
            .bind_auth_actor("chain-actor");
        assert_eq!(builder.addr, addr);
        assert!(builder.enable_cors);
        assert!(builder.enable_request_id);
        assert_eq!(builder.bearer_auth_token(), Some("chain-token"));
        assert_eq!(builder.bound_tenant_id.as_deref(), Some("chain-tenant"));
        assert_eq!(builder.bound_actor_id.as_deref(), Some("chain-actor"));
    }

    #[test]
    fn builder_with_max_tenant_dbs() {
        let tenant_dir =
            std::env::temp_dir().join(format!("stateset-http-builder-{}", Uuid::new_v4()));
        let builder = ServerBuilder::new(test_commerce())
            .with_tenant_db_dir(tenant_dir.clone())
            .with_max_tenant_dbs(1);

        let tenant_a = builder.state.commerce_for_tenant(Some("tenant-a")).unwrap();
        let second_while_in_use = builder.state.commerce_for_tenant(Some("tenant-b"));
        assert!(matches!(second_while_in_use, Err(HttpError::TooManyRequests(_))));

        drop(tenant_a);
        let second_after_release = builder.state.commerce_for_tenant(Some("tenant-b"));
        assert!(second_after_release.is_ok());

        let _ = std::fs::remove_dir_all(tenant_dir);
    }

    #[test]
    fn builder_builds_router() {
        let _router = ServerBuilder::new(test_commerce()).build();
    }

    #[tokio::test]
    async fn built_router_fails_closed_for_unbound_tenant_routing() {
        let tenant_dir =
            std::env::temp_dir().join(format!("stateset-http-misconfig-{}", Uuid::new_v4()));
        let builder = ServerBuilder::new(test_commerce()).with_tenant_db_dir(tenant_dir.clone());
        let token =
            builder.bearer_auth_token().expect("default auth token should be present").to_string();
        let router = builder.build();

        let resp = router
            .oneshot(
                Request::get("/api/v1/orders")
                    .header("authorization", format!("Bearer {token}"))
                    .header("x-tenant-id", "tenant-1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let _ = std::fs::remove_dir_all(tenant_dir);
    }

    #[tokio::test]
    async fn built_router_fails_closed_for_invalid_bound_actor() {
        let builder = ServerBuilder::new(test_commerce()).bind_auth_actor("invalid actor");
        let token =
            builder.bearer_auth_token().expect("default auth token should be present").to_string();
        let router = builder.build();

        let resp = router
            .oneshot(
                Request::get("/api/v1/orders")
                    .header("authorization", format!("Bearer {token}"))
                    .header("x-tenant-id", "tenant-1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn built_router_fails_closed_for_actor_binding_without_auth() {
        let router =
            ServerBuilder::new(test_commerce()).without_auth().bind_auth_actor("admin-1").build();

        let resp = router
            .oneshot(
                Request::get("/api/v1/orders")
                    .header("x-tenant-id", "tenant-1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn built_router_fails_closed_for_duplicate_api_tokens() {
        let builder = ServerBuilder::new(test_commerce())
            .with_bearer_auth("duplicate-token")
            .add_bearer_auth_for_actor("duplicate-token", "viewer-1");
        let router = builder.build();

        let resp = router
            .oneshot(
                Request::get("/api/v1/orders")
                    .header("authorization", "Bearer duplicate-token")
                    .header("x-tenant-id", "tenant-1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn built_router_fails_closed_for_authz_without_actor_bound_tokens_or_trusted_headers() {
        let engine = AuthzEngineBuilder::new()
            .add_role(Role::viewer())
            .assign_role("viewer-1", "viewer")
            .build();
        let builder = ServerBuilder::new(test_commerce()).with_authz_engine(engine);
        let token =
            builder.bearer_auth_token().expect("default auth token should be present").to_string();
        let router = builder.build();

        let resp = router
            .oneshot(
                Request::get("/api/v1/orders")
                    .header("authorization", format!("Bearer {token}"))
                    .header("x-tenant-id", "tenant-1")
                    .header("x-actor-id", "viewer-1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn built_router_fails_closed_for_tenant_routing_with_unbound_additional_token() {
        let tenant_dir =
            std::env::temp_dir().join(format!("stateset-http-extra-token-{}", Uuid::new_v4()));
        let builder = ServerBuilder::new(test_commerce())
            .with_bearer_auth_for_tenant("primary-token", "tenant-1")
            .add_bearer_auth_for_actor("viewer-token", "viewer-1")
            .with_tenant_db_dir(tenant_dir.clone());
        let router = builder.build();

        let resp = router
            .oneshot(
                Request::get("/api/v1/orders")
                    .header("authorization", "Bearer viewer-token")
                    .header("x-tenant-id", "tenant-1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);

        let _ = std::fs::remove_dir_all(tenant_dir);
    }

    #[tokio::test]
    async fn built_router_serves_health() {
        let router = ServerBuilder::new(test_commerce()).with_cors().with_request_id().build();

        let resp =
            router.oneshot(Request::get("/health").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn built_router_serves_api_orders() {
        let router = ServerBuilder::new(test_commerce()).without_auth().build();

        let resp = router
            .oneshot(Request::get("/api/v1/orders").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn built_router_serves_api_customers() {
        let router = ServerBuilder::new(test_commerce()).without_auth().build();

        let resp = router
            .oneshot(Request::get("/api/v1/customers").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn built_router_serves_api_products() {
        let router = ServerBuilder::new(test_commerce()).without_auth().build();

        let resp = router
            .oneshot(Request::get("/api/v1/products").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn built_router_404_for_unknown_path() {
        let router = ServerBuilder::new(test_commerce()).without_auth().build();

        let resp = router
            .oneshot(Request::get("/api/v1/nonexistent").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn builder_debug_impl() {
        let builder = ServerBuilder::new(test_commerce());
        let dbg = format!("{builder:?}");
        assert!(dbg.contains("ServerBuilder"));
        assert!(dbg.contains("<redacted>"));
    }

    #[tokio::test]
    async fn built_router_blocks_api_without_token_by_default() {
        let router = ServerBuilder::new(test_commerce()).build();

        let resp = router
            .oneshot(Request::get("/api/v1/orders").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn built_router_allows_api_with_token() {
        // Sends `x-tenant-id` without a tenant DB dir; opt into the explicit
        // escape hatch now that silent fallthrough is rejected.
        let builder = ServerBuilder::new(test_commerce()).with_ignore_tenant_header();
        let token =
            builder.bearer_auth_token().expect("default auth token should be present").to_string();
        let router = builder.build();

        let resp = router
            .oneshot(
                Request::get("/api/v1/orders")
                    .header("authorization", format!("Bearer {token}"))
                    .header("x-tenant-id", "tenant-1")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn built_router_blocks_metrics_without_token_by_default() {
        let router = ServerBuilder::new(test_commerce()).build();

        let resp =
            router.oneshot(Request::get("/metrics").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn built_router_allows_metrics_with_token() {
        let builder = ServerBuilder::new(test_commerce());
        let token = builder
            .metrics_bearer_auth_token()
            .expect("default metrics token should be present")
            .to_string();
        let router = builder.build();

        let resp = router
            .oneshot(
                Request::get("/metrics")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn built_router_allows_metrics_without_token_when_disabled() {
        let router = ServerBuilder::new(test_commerce()).without_metrics_auth().build();

        let resp =
            router.oneshot(Request::get("/metrics").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn built_router_keeps_metrics_protected_after_without_auth() {
        let router = ServerBuilder::new(test_commerce()).without_auth().build();

        let resp =
            router.oneshot(Request::get("/metrics").body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn built_router_rejects_mismatched_tenant_for_bound_token() {
        let router = ServerBuilder::new(test_commerce())
            .with_bearer_auth_for_tenant("bound-token", "tenant-1")
            .build();

        let resp = router
            .oneshot(
                Request::get("/api/v1/orders")
                    .header("authorization", "Bearer bound-token")
                    .header("x-tenant-id", "tenant-2")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn serve_refuses_public_bind_without_auth() {
        let addr: SocketAddr = "0.0.0.0:0".parse().unwrap();
        let err = ServerBuilder::new(test_commerce())
            .bind(addr)
            .without_auth()
            .serve()
            .await
            .expect_err("should reject public bind without auth");

        assert!(err.to_string().contains("Refusing to start without API auth"));
    }

    #[tokio::test]
    async fn serve_refuses_tenant_routing_without_tenant_binding() {
        let tenant_dir =
            std::env::temp_dir().join(format!("stateset-http-serve-misconfig-{}", Uuid::new_v4()));
        let err = ServerBuilder::new(test_commerce())
            .with_tenant_db_dir(tenant_dir.clone())
            .serve()
            .await
            .expect_err("should reject unbound tenant routing");

        assert!(err.to_string().contains("binding every API bearer token"));
        let _ = std::fs::remove_dir_all(tenant_dir);
    }

    #[tokio::test]
    async fn serve_refuses_tenant_routing_without_auth() {
        let tenant_dir =
            std::env::temp_dir().join(format!("stateset-http-serve-no-auth-{}", Uuid::new_v4()));
        let err = ServerBuilder::new(test_commerce())
            .with_tenant_db_dir(tenant_dir.clone())
            .without_auth()
            .serve()
            .await
            .expect_err("should reject tenant routing without auth");

        assert!(err.to_string().contains("requires API auth"));
        let _ = std::fs::remove_dir_all(tenant_dir);
    }

    #[tokio::test]
    async fn serve_refuses_authz_without_actor_bound_tokens_or_trusted_headers() {
        let engine = AuthzEngineBuilder::new()
            .add_role(Role::viewer())
            .assign_role("viewer-1", "viewer")
            .build();
        let err = ServerBuilder::new(test_commerce())
            .with_authz_engine(engine)
            .serve()
            .await
            .expect_err("should reject authz configuration without actor identity source");

        assert!(err.to_string().contains("binding every API bearer token"));
    }

    #[test]
    fn builder_request_timeout_and_env_parsing() {
        let builder = ServerBuilder::new(test_commerce());
        assert_eq!(builder.request_timeout(), DEFAULT_REQUEST_TIMEOUT);

        let custom =
            ServerBuilder::new(test_commerce()).with_request_timeout(Duration::from_secs(12));
        assert_eq!(custom.request_timeout(), Duration::from_secs(12));

        let clamped = ServerBuilder::new(test_commerce()).with_request_timeout(Duration::ZERO);
        assert_eq!(clamped.request_timeout(), Duration::from_millis(1));

        let from_env = ServerBuilder::new(test_commerce())
            .with_request_timeout_from_value(Some("45"))
            .expect("valid timeout secs");
        assert_eq!(from_env.request_timeout(), Duration::from_secs(45));

        assert!(
            ServerBuilder::new(test_commerce()).with_request_timeout_from_value(Some("0")).is_err()
        );
        assert!(
            ServerBuilder::new(test_commerce())
                .with_request_timeout_from_value(Some("not-a-number"))
                .is_err()
        );
    }

    #[tokio::test]
    async fn serve_with_shutdown_drains_cleanly_and_stops_background_sweeps() {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let addr: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let builder = ServerBuilder::new(test_commerce()).bind(addr);
        let handle = tokio::spawn(async move {
            builder
                .serve_with_shutdown(async move {
                    let _ = rx.await;
                })
                .await
        });

        tokio::time::sleep(Duration::from_millis(50)).await;
        let _ = tx.send(());

        let result = tokio::time::timeout(Duration::from_secs(5), handle)
            .await
            .expect("graceful shutdown must complete promptly")
            .expect("server task should not panic");
        assert!(result.is_ok(), "serve_with_shutdown returned error: {result:?}");
    }

    #[tokio::test]
    async fn built_router_single_tenant_bearer_auth_works_without_tenant_header() {
        let builder = ServerBuilder::new(test_commerce());
        let token =
            builder.bearer_auth_token().expect("default auth token should be present").to_string();
        let router = builder.build();

        let resp = router
            .oneshot(
                Request::get("/api/v1/orders")
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn built_router_idempotency_enforces_configured_max_body_bytes() {
        let router = ServerBuilder::new(test_commerce())
            .without_auth()
            .with_max_request_body_bytes(64)
            .build();
        let oversized = serde_json::json!({ "padding": "x".repeat(256) }).to_string();
        let resp = router
            .oneshot(
                Request::post("/api/v1/orders")
                    .header("content-type", "application/json")
                    .header("idempotency-key", "oversized-body-test")
                    .body(Body::from(oversized))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert!(
            matches!(resp.status(), StatusCode::BAD_REQUEST | StatusCode::PAYLOAD_TOO_LARGE),
            "expected 400 or 413 for body exceeding configured max_request_body_bytes, got {}",
            resp.status()
        );
    }

    #[test]
    fn startup_security_enforces_cnsa2_strict_metrics_and_cors_guards() {
        let golden_raw =
            include_str!("../../../bindings/test-vectors/pq-finality-dual-family-v1.json");
        let golden: serde_json::Value = serde_json::from_str(golden_raw).unwrap();
        let valid_pq_policy = golden["policy"].to_string();

        // Valid non-loopback CNSA 2.0 strict startup succeeds.
        assert!(
            validate_startup_security_from_values(
                false,
                true,
                false,
                true,
                true,
                false,
                true,
                Some(&valid_pq_policy),
                Some("https://admin.example.com"),
            )
            .is_ok()
        );

        // Missing PQ finality policy in non-loopback CNSA 2.0 strict mode fails closed.
        assert!(
            validate_startup_security_from_values(
                false, true, false, true, true, false, false, None, None,
            )
            .is_err()
        );

        // Malformed PQ finality policy fails closed even on loopback.
        assert!(
            validate_startup_security_from_values(
                true,
                false,
                false,
                true,
                true,
                false,
                false,
                Some("{bad"),
                None,
            )
            .is_err()
        );

        // Unauthenticated /metrics on non-loopback without gateway controls fails closed.
        assert!(
            validate_startup_security_from_values(
                false, false, false, true, false, false, false, None, None,
            )
            .is_err()
        );

        // Wildcard CORS origin on non-loopback fails closed.
        assert!(
            validate_startup_security_from_values(
                false,
                false,
                false,
                true,
                true,
                false,
                true,
                None,
                Some("https://app.example.com, *"),
            )
            .is_err()
        );
    }
}
