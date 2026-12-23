//! Python bindings for StateSet Embedded Commerce
//!
//! Provides a local-first commerce library with SQLite storage.
//!
//! ```python
//! from stateset_embedded import Commerce
//!
//! commerce = Commerce("./store.db")
//! customer = commerce.customers.create(
//!     email="alice@example.com",
//!     first_name="Alice",
//!     last_name="Smith"
//! )
//! ```
// PyO3 APIs intentionally expose rich keyword argument signatures to Python callers.
#![allow(clippy::too_many_arguments)]

use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::marker::Ungil;
use pyo3::prelude::*;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
// Use :: prefix to refer to the external crate, not the pymodule
use ::stateset_embedded::Commerce as RustCommerce;
use stateset_primitives::CurrencyCode;
use stateset_sdk::sync::SyncEvent as RustSyncEvent;
use stateset_sdk::{SyncRuntime as RustSyncRuntime, SyncRuntimeConfig as RustSyncRuntimeConfig};
use std::sync::{Arc, Mutex};

fn decimal_from_f64(value: f64, field: &str) -> PyResult<Decimal> {
    Decimal::from_f64(value).ok_or_else(|| {
        PyValueError::new_err(format!("Invalid {field}: expected a finite decimal value"))
    })
}

fn optional_decimal_from_f64(value: Option<f64>, field: &str) -> PyResult<Option<Decimal>> {
    value.map(|value| decimal_from_f64(value, field)).transpose()
}

/// Parse a Python `decimal.Decimal`, `str`, `int`, or finite `float` into an
/// exact `Decimal`. Refuses `bool`, `NaN`, `Infinity`, and malformed strings so
/// callers can pass lossless `Decimal("19.99")` or `"19.99"` without touching
/// binary floating point.
fn parse_decimal_any(ob: &Bound<'_, PyAny>, field: &str) -> PyResult<Decimal> {
    if ob.is_instance_of::<pyo3::types::PyBool>() {
        return Err(PyValueError::new_err(format!(
            "Invalid {field}: boolean is not a valid decimal"
        )));
    }
    if let Ok(text) = ob.extract::<String>() {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(PyValueError::new_err(format!("Invalid {field}: empty decimal string")));
        }
        return Decimal::from_str_exact(trimmed).or_else(|_| trimmed.parse::<Decimal>()).map_err(
            |err| PyValueError::new_err(format!("Invalid {field} decimal '{trimmed}': {err}")),
        );
    }
    if let Ok(int_val) = ob.extract::<i128>() {
        return Decimal::from_i128(int_val).ok_or_else(|| {
            PyValueError::new_err(format!("Invalid {field} integer '{int_val}': out of range"))
        });
    }
    if let Ok(float_val) = ob.extract::<f64>() {
        return decimal_from_f64(float_val, field);
    }
    let py_type = ob.get_type();
    let type_module: Option<String> =
        py_type.getattr("__module__").ok().and_then(|m| m.extract().ok());
    let type_name: Option<String> = py_type.name().ok().map(|n| n.to_string());
    if type_module.as_deref() == Some("decimal") && type_name.as_deref() == Some("Decimal") {
        let is_finite =
            ob.call_method0("is_finite").and_then(|v| v.extract::<bool>()).unwrap_or(false);
        if !is_finite {
            return Err(PyValueError::new_err(format!(
                "Invalid {field}: non-finite Decimal value"
            )));
        }
        let text = ob.str()?.to_str()?.to_owned();
        return Decimal::from_str_exact(&text).or_else(|_| text.parse::<Decimal>()).map_err(
            |err| PyValueError::new_err(format!("Invalid {field} Decimal '{text}': {err}")),
        );
    }
    Err(PyValueError::new_err(format!(
        "Invalid {field}: expected Decimal, str, int, or finite float"
    )))
}

fn parse_optional_decimal_any(
    ob: Option<&Bound<'_, PyAny>>,
    field: &str,
) -> PyResult<Option<Decimal>> {
    ob.map(|value| parse_decimal_any(value, field)).transpose()
}

fn to_f64_or_nan<T>(value: T) -> f64
where
    T: TryInto<f64>,
    <T as TryInto<f64>>::Error: std::fmt::Display,
{
    match value.try_into() {
        Ok(converted) => converted,
        Err(err) => {
            eprintln!("stateset-embedded: failed to convert to f64: {}", err);
            f64::NAN
        }
    }
}

fn to_f64_result<T>(value: T, field: &str) -> PyResult<f64>
where
    T: TryInto<f64>,
    <T as TryInto<f64>>::Error: std::fmt::Display,
{
    value.try_into().map_err(|err| {
        PyRuntimeError::new_err(format!("Failed to convert {field} to float: {err}"))
    })
}

fn optional_to_f64_result<T>(value: Option<T>, field: &str) -> PyResult<Option<f64>>
where
    T: TryInto<f64>,
    <T as TryInto<f64>>::Error: std::fmt::Display,
{
    value.map(|inner| to_f64_result(inner, field)).transpose()
}

fn convert_output<T, U>(value: T) -> PyResult<U>
where
    U: TryFrom<T, Error = PyErr>,
{
    U::try_from(value)
}

fn convert_optional_output<T, U>(value: Option<T>) -> PyResult<Option<U>>
where
    U: TryFrom<T, Error = PyErr>,
{
    value.map(convert_output).transpose()
}

fn convert_outputs<T, U>(values: Vec<T>) -> PyResult<Vec<U>>
where
    U: TryFrom<T, Error = PyErr>,
{
    values.into_iter().map(convert_output).collect()
}

fn sync_runtime_error<E>(context: &str, error: E) -> PyErr
where
    E: std::fmt::Display,
{
    PyRuntimeError::new_err(format!("{context}: {error}"))
}

fn serialize_json<T>(value: &T, label: &str) -> PyResult<String>
where
    T: serde::Serialize,
{
    serde_json::to_string(value)
        .map_err(|error| PyRuntimeError::new_err(format!("Failed to serialize {label}: {error}")))
}

fn serialize_json_pretty<T>(value: &T, label: &str) -> PyResult<String>
where
    T: serde::Serialize,
{
    serde_json::to_string_pretty(value)
        .map_err(|error| PyRuntimeError::new_err(format!("Failed to serialize {label}: {error}")))
}

fn parse_json_value(value: &str, field: &str) -> PyResult<serde_json::Value> {
    serde_json::from_str(value)
        .map_err(|error| PyValueError::new_err(format!("Invalid {field} JSON: {error}")))
}

fn parse_uuid_str(value: &str, field: &str) -> PyResult<uuid::Uuid> {
    value.parse().map_err(|error| PyValueError::new_err(format!("Invalid {field} UUID: {error}")))
}

fn parse_optional_uuid(value: Option<&str>, field: &str) -> PyResult<Option<uuid::Uuid>> {
    value.map(|value| parse_uuid_str(value, field)).transpose()
}

/// An optional list of ids, typed; one malformed entry refuses the whole list.
fn ids_of<T: From<uuid::Uuid>>(
    values: Option<Vec<String>>,
    field: &str,
) -> PyResult<Option<Vec<T>>> {
    values
        .map(|values| Ok(parse_id_list(&values, field)?.into_iter().map(T::from).collect()))
        .transpose()
}

/// Parse a list of ids, refusing the whole list when any single entry is malformed.
fn parse_id_list(values: &[String], field: &str) -> PyResult<Vec<uuid::Uuid>> {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| parse_uuid_str(value, &format!("{field}[{index}]")))
        .collect()
}

fn parse_currency_str(value: &str, field: &str) -> PyResult<CurrencyCode> {
    value.parse::<CurrencyCode>().map_err(|error| {
        PyValueError::new_err(format!("Invalid {field} currency code '{value}': {error}"))
    })
}

fn parse_optional_currency(value: Option<&str>, field: &str) -> PyResult<Option<CurrencyCode>> {
    value.map(|value| parse_currency_str(value, field)).transpose()
}

fn parse_datetime_str(value: &str, field: &str) -> PyResult<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|parsed| parsed.with_timezone(&chrono::Utc))
        .map_err(|error| {
            PyValueError::new_err(format!(
                "Invalid {field} timestamp '{value}': expected RFC 3339 ({error})"
            ))
        })
}

fn parse_optional_datetime(
    value: Option<&str>,
    field: &str,
) -> PyResult<Option<chrono::DateTime<chrono::Utc>>> {
    value.map(|value| parse_datetime_str(value, field)).transpose()
}

fn parse_date_str(value: &str, field: &str) -> PyResult<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|error| {
        PyValueError::new_err(format!(
            "Invalid {field} date '{value}': expected YYYY-MM-DD ({error})"
        ))
    })
}

fn parse_optional_date(value: Option<&str>, field: &str) -> PyResult<Option<chrono::NaiveDate>> {
    value.map(|value| parse_date_str(value, field)).transpose()
}

/// Spellings accepted by `stateset_core::PaymentMethodType`'s `FromStr`.
const PAYMENT_METHOD_TYPE_VALUES: &[&str] = &[
    "credit_card",
    "debit_card",
    "bank_transfer",
    "ach",
    "paypal",
    "apple_pay",
    "google_pay",
    "crypto",
    "cryptocurrency",
    "stablecoin",
    "usdc",
    "usdt",
    "ssusd",
    "store_credit",
    "gift_card",
    "cash_on_delivery",
    "cod",
    "invoice",
    "other",
];

/// Build the error raised when a caller supplies a value outside a closed enum.
fn unknown_variant(what: &str, value: &str, expected: &[&str]) -> PyErr {
    PyValueError::new_err(format!(
        "Invalid {what} '{value}': expected one of {}",
        expected.join(", ")
    ))
}

fn json_value_to_string(value: &serde_json::Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_string())
}

fn sync_sequence_authority_name(event: &RustSyncEvent) -> &'static str {
    if event.is_canonical_remote() { "canonical_remote" } else { "local_outbox" }
}

// ============================================================================
// Commerce
// ============================================================================

fn dec_to_f64(d: &Decimal) -> f64 {
    to_f64_or_nan(*d)
}

fn parse_uuid_arg(value: Option<&str>, field: &str) -> PyResult<Option<uuid::Uuid>> {
    value
        .map(|s| {
            uuid::Uuid::parse_str(s)
                .map_err(|_| PyValueError::new_err(format!("Invalid UUID for {field}")))
        })
        .transpose()
}

fn parse_rfc3339_arg(
    value: Option<&str>,
    field: &str,
) -> PyResult<Option<chrono::DateTime<chrono::Utc>>> {
    value
        .map(|s| {
            chrono::DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&chrono::Utc)).map_err(
                |_| PyValueError::new_err(format!("Invalid RFC 3339 timestamp for {field}")),
            )
        })
        .transpose()
}

fn parse_decimal_arg(value: Option<&str>, field: &str) -> PyResult<Option<rust_decimal::Decimal>> {
    value
        .map(|s| {
            s.parse::<rust_decimal::Decimal>()
                .map_err(|_| PyValueError::new_err(format!("Invalid decimal for {field}")))
        })
        .transpose()
}

// ============================================================================
// Finance helpers (exact decimal strings, ISO dates, snake_case enums)
// ============================================================================

fn parse_iso_date_py(s: &str, field: &str) -> PyResult<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map_err(|_| PyValueError::new_err(format!("Invalid {field} date (expected YYYY-MM-DD)")))
}

fn parse_decimal_py(s: &str, field: &str) -> PyResult<Decimal> {
    s.parse::<Decimal>().map_err(|_| PyValueError::new_err(format!("Invalid {field} decimal")))
}

fn parse_optional_uuid_py(s: Option<String>, field: &str) -> PyResult<Option<uuid::Uuid>> {
    s.map(|s| {
        s.parse::<uuid::Uuid>().map_err(|_| PyValueError::new_err(format!("Invalid {field} UUID")))
    })
    .transpose()
}

fn parse_depreciation_method_py(
    method: &str,
    rate: Option<&str>,
) -> PyResult<stateset_core::DepreciationMethod> {
    match method {
        "straight_line" => Ok(stateset_core::DepreciationMethod::StraightLine),
        "declining_balance" => {
            let rate = rate.ok_or_else(|| {
                PyValueError::new_err("declining_balance requires declining_balance_rate")
            })?;
            Ok(stateset_core::DepreciationMethod::DecliningBalance {
                rate: parse_decimal_py(rate, "declining_balance_rate")?,
            })
        }
        "units_of_production" => Ok(stateset_core::DepreciationMethod::UnitsOfProduction),
        _ => Err(PyValueError::new_err(
            "Invalid depreciation method (expected straight_line, declining_balance, or units_of_production)",
        )),
    }
}

fn depreciation_method_parts(
    method: stateset_core::DepreciationMethod,
) -> (String, Option<String>) {
    match method {
        stateset_core::DepreciationMethod::StraightLine => ("straight_line".to_string(), None),
        stateset_core::DepreciationMethod::DecliningBalance { rate } => {
            ("declining_balance".to_string(), Some(rate.to_string()))
        }
        stateset_core::DepreciationMethod::UnitsOfProduction => {
            ("units_of_production".to_string(), None)
        }
        _ => ("unknown".to_string(), None),
    }
}

fn parse_recognition_method_py(
    method: &str,
    start: Option<&str>,
    end: Option<&str>,
) -> PyResult<stateset_core::RecognitionMethod> {
    match method {
        "point_in_time" => Ok(stateset_core::RecognitionMethod::PointInTime),
        "ratable_over_time" => {
            let start = start.ok_or_else(|| {
                PyValueError::new_err("ratable_over_time requires recognition_start")
            })?;
            let end = end.ok_or_else(|| {
                PyValueError::new_err("ratable_over_time requires recognition_end")
            })?;
            Ok(stateset_core::RecognitionMethod::RatableOverTime {
                start: parse_iso_date_py(start, "recognition_start")?,
                end: parse_iso_date_py(end, "recognition_end")?,
            })
        }
        "milestone" => Ok(stateset_core::RecognitionMethod::Milestone),
        _ => Err(PyValueError::new_err(
            "Invalid recognition method (expected point_in_time, ratable_over_time, or milestone)",
        )),
    }
}

fn recognition_method_parts(
    method: stateset_core::RecognitionMethod,
) -> (String, Option<String>, Option<String>) {
    match method {
        stateset_core::RecognitionMethod::PointInTime => ("point_in_time".to_string(), None, None),
        stateset_core::RecognitionMethod::RatableOverTime { start, end } => {
            ("ratable_over_time".to_string(), Some(start.to_string()), Some(end.to_string()))
        }
        stateset_core::RecognitionMethod::Milestone => ("milestone".to_string(), None, None),
        _ => ("unknown".to_string(), None, None),
    }
}

// ============================================================================
// Shared helpers for the procurement / pricing / logistics domains below
// (money as exact decimal STRINGS, timestamps as RFC 3339 strings,
// enums as snake_case strings)
// ============================================================================

fn parse_rfc3339_opt_py(
    s: Option<String>,
    field: &str,
) -> PyResult<Option<chrono::DateTime<chrono::Utc>>> {
    s.as_deref()
        .map(|s| {
            chrono::DateTime::parse_from_rfc3339(s)
                .map(|d| d.with_timezone(&chrono::Utc))
                .map_err(|_| PyValueError::new_err(format!("Invalid {field} RFC 3339 timestamp")))
        })
        .transpose()
}

fn parse_currency_opt_py(s: Option<String>) -> PyResult<Option<CurrencyCode>> {
    s.map(|s| s.parse::<CurrencyCode>().map_err(|_| PyValueError::new_err("Invalid currency code")))
        .transpose()
}

fn parse_uuid_str_py(s: &str, field: &str) -> PyResult<uuid::Uuid> {
    s.parse::<uuid::Uuid>().map_err(|_| PyValueError::new_err(format!("Invalid {field} UUID")))
}

fn parse_optional_decimal_py(s: Option<String>, field: &str) -> PyResult<Option<Decimal>> {
    s.as_deref().map(|s| parse_decimal_py(s, field)).transpose()
}

/// Main Commerce instance for local commerce operations.
///
/// Example:
///     commerce = Commerce("./store.db")
///     commerce = Commerce(":memory:")  # In-memory database
#[pyclass]
pub struct Commerce {
    inner: Arc<Mutex<RustCommerce>>,
}

#[pymethods]
impl Commerce {
    /// Create a new Commerce instance with a database path.
    ///
    /// Args:
    ///     db_path: Path to SQLite database file, or ":memory:" for in-memory.
    #[new]
    fn new(db_path: String) -> PyResult<Self> {
        let commerce = RustCommerce::new(&db_path).map_err(|e| {
            PyRuntimeError::new_err(format!("Failed to initialize commerce: {}", e))
        })?;

        Ok(Self { inner: Arc::new(Mutex::new(commerce)) })
    }

    /// Execute a versioned commerce kernel command under host-supplied policy.
    ///
    /// Both arguments and the returned durable receipt use JSON so every
    /// decimal and contract field crosses the language boundary losslessly.
    fn execute_kernel_command(
        &self,
        command_json: String,
        policy_json: String,
    ) -> PyResult<String> {
        let command = parse_json_value(&command_json, "kernel command")?;
        let policy: stateset_core::KernelPolicy =
            serde_json::from_str(&policy_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid kernel policy JSON: {error}"))
            })?;
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let receipt = commerce.execute_kernel_command(command, policy).map_err(|error| {
            PyRuntimeError::new_err(format!("Kernel execution failed: {error}"))
        })?;
        serialize_json(&receipt, "kernel receipt")
    }

    /// Authorize and claim a typed external host effect under host-supplied policy.
    fn begin_kernel_host_effect(
        &self,
        command_json: String,
        policy_json: String,
    ) -> PyResult<String> {
        let command: stateset_core::CommandEnvelope<stateset_core::HostEffectIntent> =
            serde_json::from_str(&command_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid host-effect command JSON: {error}"))
            })?;
        let policy: stateset_core::KernelPolicy =
            serde_json::from_str(&policy_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid kernel policy JSON: {error}"))
            })?;
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let begun = commerce.begin_kernel_host_effect(&command, policy).map_err(|error| {
            PyRuntimeError::new_err(format!("Host-effect begin failed: {error}"))
        })?;
        serialize_json(&begun, "host-effect begin")
    }

    /// Seal verified evidence obtained by the holder of the original dispatch token.
    fn finish_kernel_host_effect(
        &self,
        command_json: String,
        policy_json: String,
        confirmation_json: String,
    ) -> PyResult<String> {
        let command: stateset_core::CommandEnvelope<stateset_core::HostEffectIntent> =
            serde_json::from_str(&command_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid host-effect command JSON: {error}"))
            })?;
        let policy: stateset_core::KernelPolicy =
            serde_json::from_str(&policy_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid kernel policy JSON: {error}"))
            })?;
        let confirmation: stateset_core::HostEffectFinish =
            serde_json::from_str(&confirmation_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid host-effect finish JSON: {error}"))
            })?;
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let receipt = commerce.finish_kernel_host_effect(&command, policy, &confirmation).map_err(
            |error| PyRuntimeError::new_err(format!("Host-effect finish failed: {error}")),
        )?;
        serialize_json(&receipt, "host-effect receipt")
    }

    /// Record independently verified operator evidence after an ambiguous host outcome.
    fn reconcile_kernel_host_effect(
        &self,
        command_json: String,
        policy_json: String,
    ) -> PyResult<String> {
        let command: stateset_core::CommandEnvelope<stateset_core::ReconcileHostEffect> =
            serde_json::from_str(&command_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid host-effect reconcile JSON: {error}"))
            })?;
        let policy: stateset_core::KernelPolicy =
            serde_json::from_str(&policy_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid kernel policy JSON: {error}"))
            })?;
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let receipt = commerce.reconcile_kernel_host_effect(&command, policy).map_err(|error| {
            PyRuntimeError::new_err(format!("Host-effect reconcile failed: {error}"))
        })?;
        serialize_json(&receipt, "host-effect reconcile receipt")
    }

    /// Provision immutable, durable monetary authority for governed commands.
    /// This is an operator API and must not be exposed as a model tool.
    fn provision_economic_budget(&self, budget_json: String) -> PyResult<String> {
        let budget: stateset_core::EconomicBudget =
            serde_json::from_str(&budget_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid economic budget JSON: {error}"))
            })?;
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let status = commerce.provision_economic_budget(&budget).map_err(|error| {
            PyRuntimeError::new_err(format!("Budget provisioning failed: {error}"))
        })?;
        serialize_json(&status, "economic budget status")
    }

    /// Read exact committed and available balances for a durable budget.
    fn economic_budget_status(&self, budget_id: String) -> PyResult<String> {
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let status = commerce
            .economic_budget_status(&budget_id)
            .map_err(|error| PyRuntimeError::new_err(format!("Budget lookup failed: {error}")))?;
        serialize_json(&status, "economic budget status")
    }

    /// List operator-provisioned durable economic budgets matching an optional JSON filter.
    #[pyo3(signature = (filter_json=None))]
    fn list_economic_budgets(&self, filter_json: Option<String>) -> PyResult<String> {
        let filter: stateset_core::EconomicBudgetFilter = match filter_json {
            Some(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw).map_err(|error| {
                PyValueError::new_err(format!("Invalid economic budget filter JSON: {error}"))
            })?,
            _ => stateset_core::EconomicBudgetFilter::default(),
        };
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let statuses = commerce
            .list_economic_budgets(&filter)
            .map_err(|error| PyRuntimeError::new_err(format!("Budget listing failed: {error}")))?;
        serialize_json(&statuses, "economic budget statuses")
    }

    /// List immutable debit commitments recorded against one economic budget.
    #[pyo3(signature = (budget_id, limit=None))]
    fn list_economic_budget_commitments(
        &self,
        budget_id: String,
        limit: Option<u32>,
    ) -> PyResult<String> {
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let commitments =
            commerce.list_economic_budget_commitments(&budget_id, limit).map_err(|error| {
                PyRuntimeError::new_err(format!("Budget commitment lookup failed: {error}"))
            })?;
        serialize_json(&commitments, "economic budget commitments")
    }

    /// Get the customers API.
    #[getter]
    fn customers(&self) -> Customers {
        Customers { commerce: self.inner.clone() }
    }

    /// Read-only receipt chain verification and portable audit export.
    #[getter]
    fn kernel_audit(&self) -> KernelAudit {
        KernelAudit { commerce: self.inner.clone() }
    }

    /// Operator API for the persistent multi-agent approval queue.
    #[getter]
    fn approvals(&self) -> Approvals {
        Approvals { commerce: self.inner.clone() }
    }

    /// Operator API for the durable transactional `kernel_outbox`.
    #[getter]
    fn outbox(&self) -> Outbox {
        Outbox { commerce: self.inner.clone() }
    }

    /// Get the orders API.
    #[getter]
    fn orders(&self) -> Orders {
        Orders { commerce: self.inner.clone() }
    }

    /// Get the products API.
    #[getter]
    fn products(&self) -> Products {
        Products { commerce: self.inner.clone() }
    }

    /// Get the custom objects API (custom states / metaobjects).
    #[getter]
    fn custom_objects(&self) -> CustomObjectsApi {
        CustomObjectsApi { commerce: self.inner.clone() }
    }

    /// Alias for `custom_objects` (for users who prefer the "custom states" name).
    #[getter]
    fn custom_states(&self) -> CustomObjectsApi {
        self.custom_objects()
    }

    /// Get the inventory API.
    #[getter]
    fn inventory(&self) -> Inventory {
        Inventory { commerce: self.inner.clone() }
    }

    /// Get the returns API.
    #[getter]
    fn returns(&self) -> Returns {
        Returns { commerce: self.inner.clone() }
    }

    /// Get the gift cards API.
    #[getter]
    fn gift_cards(&self) -> GiftCards {
        GiftCards { commerce: self.inner.clone() }
    }

    /// Get the loyalty API.
    #[getter]
    fn loyalty(&self) -> Loyalty {
        Loyalty { commerce: self.inner.clone() }
    }

    /// Get the store credits API.
    #[getter]
    fn store_credits(&self) -> StoreCredits {
        StoreCredits { commerce: self.inner.clone() }
    }

    /// Get the product reviews API.
    #[getter]
    fn reviews(&self) -> Reviews {
        Reviews { commerce: self.inner.clone() }
    }

    /// Get the wishlists API.
    #[getter]
    fn wishlists(&self) -> Wishlists {
        Wishlists { commerce: self.inner.clone() }
    }

    /// Get the customer segments API.
    #[getter]
    fn segments(&self) -> Segments {
        Segments { commerce: self.inner.clone() }
    }

    /// Get the payments API.
    #[getter]
    fn payments(&self) -> Payments {
        Payments { commerce: self.inner.clone() }
    }

    /// Get the shipments API.
    #[getter]
    fn shipments(&self) -> Shipments {
        Shipments { commerce: self.inner.clone() }
    }

    /// Get the warranties API.
    #[getter]
    fn warranties(&self) -> Warranties {
        Warranties { commerce: self.inner.clone() }
    }

    /// Get the purchase orders API.
    #[getter]
    fn purchase_orders(&self) -> PurchaseOrders {
        PurchaseOrders { commerce: self.inner.clone() }
    }

    /// Get the invoices API.
    #[getter]
    fn invoices(&self) -> Invoices {
        Invoices { commerce: self.inner.clone() }
    }

    /// Get the bill of materials API.
    #[getter]
    fn bom(&self) -> BomApi {
        BomApi { commerce: self.inner.clone() }
    }

    /// Get the work orders API.
    #[getter]
    fn work_orders(&self) -> WorkOrders {
        WorkOrders { commerce: self.inner.clone() }
    }

    /// Get the carts API.
    #[getter]
    fn carts(&self) -> Carts {
        Carts { commerce: self.inner.clone() }
    }

    /// Get the analytics API.
    #[getter]
    fn analytics(&self) -> Analytics {
        Analytics { commerce: self.inner.clone() }
    }

    /// Get the currency API.
    #[getter]
    fn currency(&self) -> CurrencyOperations {
        CurrencyOperations { commerce: self.inner.clone() }
    }

    /// Get the subscriptions API.
    #[getter]
    fn subscriptions(&self) -> Subscriptions {
        Subscriptions { commerce: self.inner.clone() }
    }

    /// Get the promotions API.
    #[getter]
    fn promotions(&self) -> PromotionsApi {
        PromotionsApi { commerce: self.inner.clone() }
    }

    /// Get the tax API.
    #[getter]
    fn tax(&self) -> TaxApi {
        TaxApi { commerce: self.inner.clone() }
    }

    /// Get the quality control API.
    #[getter]
    fn quality(&self) -> QualityApi {
        QualityApi { commerce: self.inner.clone() }
    }

    /// Get the lots/batch tracking API.
    #[getter]
    fn lots(&self) -> LotsApi {
        LotsApi { commerce: self.inner.clone() }
    }

    /// Get the serial numbers API.
    #[getter]
    fn serials(&self) -> SerialsApi {
        SerialsApi { commerce: self.inner.clone() }
    }

    /// Get the warehouse API.
    #[getter]
    fn warehouse(&self) -> WarehouseApi {
        WarehouseApi { commerce: self.inner.clone() }
    }

    /// Get the receiving API.
    #[getter]
    fn receiving(&self) -> ReceivingApi {
        ReceivingApi { commerce: self.inner.clone() }
    }

    /// Get the fulfillment API.
    #[getter]
    fn fulfillment(&self) -> FulfillmentApi {
        FulfillmentApi { commerce: self.inner.clone() }
    }

    /// Get the accounts payable API.
    #[getter]
    fn accounts_payable(&self) -> AccountsPayableApi {
        AccountsPayableApi { commerce: self.inner.clone() }
    }

    /// Get the accounts receivable API.
    #[getter]
    fn accounts_receivable(&self) -> AccountsReceivableApi {
        AccountsReceivableApi { commerce: self.inner.clone() }
    }

    /// Get the cost accounting API.
    #[getter]
    fn cost_accounting(&self) -> CostAccountingApi {
        CostAccountingApi { commerce: self.inner.clone() }
    }

    /// Get the credit management API.
    #[getter]
    fn credit(&self) -> CreditApi {
        CreditApi { commerce: self.inner.clone() }
    }

    /// Get the backorder management API.
    #[getter]
    fn backorder(&self) -> BackorderApi {
        BackorderApi { commerce: self.inner.clone() }
    }

    /// Get the general ledger API.
    #[getter]
    fn general_ledger(&self) -> GeneralLedgerApi {
        GeneralLedgerApi { commerce: self.inner.clone() }
    }

    /// Get the fixed assets API.
    #[getter]
    fn fixed_assets(&self) -> FixedAssets {
        FixedAssets { commerce: self.inner.clone() }
    }

    /// Get the activity logs API.
    #[getter]
    fn activity_logs(&self) -> ActivityLogs {
        ActivityLogs { commerce: self.inner.clone() }
    }

    /// Get the channels API.
    #[getter]
    fn channels(&self) -> Channels {
        Channels { commerce: self.inner.clone() }
    }

    /// Get the companies API.
    #[getter]
    fn companies(&self) -> Companies {
        Companies { commerce: self.inner.clone() }
    }

    /// Get the units of measure API.
    #[getter]
    fn units_of_measure(&self) -> UnitsOfMeasure {
        UnitsOfMeasure { commerce: self.inner.clone() }
    }

    /// Get the shipping zones API.
    #[getter]
    fn shipping_zones(&self) -> ShippingZones {
        ShippingZones { commerce: self.inner.clone() }
    }

    /// Get the stock snapshots API.
    #[getter]
    fn stock_snapshots(&self) -> StockSnapshots {
        StockSnapshots { commerce: self.inner.clone() }
    }

    /// Get the print stations API.
    #[getter]
    fn print_stations(&self) -> PrintStations {
        PrintStations { commerce: self.inner.clone() }
    }

    /// Get the integration mappings API.
    #[getter]
    fn integration_mappings(&self) -> IntegrationMappings {
        IntegrationMappings { commerce: self.inner.clone() }
    }

    /// Get the integration field mappings API.
    #[getter]
    fn integration_field_mappings(&self) -> IntegrationFieldMappings {
        IntegrationFieldMappings { commerce: self.inner.clone() }
    }

    /// Get the payment obligations API (amounts scheduled to suppliers).
    #[getter]
    fn payment_obligations(&self) -> PaymentObligations {
        PaymentObligations { commerce: self.inner.clone() }
    }

    /// Get the purgatory (order ingestion staging) API.
    #[getter]
    fn purgatory(&self) -> Purgatory {
        Purgatory { commerce: self.inner.clone() }
    }

    /// Get the topology snapshots API.
    #[getter]
    fn topology_snapshots(&self) -> TopologySnapshots {
        TopologySnapshots { commerce: self.inner.clone() }
    }

    /// Get the vendor returns (return-to-supplier) API.
    #[getter]
    fn vendor_returns(&self) -> VendorReturns {
        VendorReturns { commerce: self.inner.clone() }
    }

    /// Get the fraud API.
    #[getter]
    fn fraud(&self) -> Fraud {
        Fraud { commerce: self.inner.clone() }
    }

    /// Get the search configuration API.
    #[getter]
    fn search_config(&self) -> SearchConfigs {
        SearchConfigs { commerce: self.inner.clone() }
    }

    /// Get the ERC-8004 trustless agents API.
    #[getter]
    fn erc8004(&self) -> Erc8004 {
        Erc8004 { commerce: self.inner.clone() }
    }

    /// Get the database maintenance, backup, restore, export, and import API.
    #[getter]
    fn maintenance(&self) -> MaintenanceApi {
        MaintenanceApi { commerce: self.inner.clone() }
    }

    /// Get the EDI documents (trading-partner document tracking) API.
    #[getter]
    fn edi_documents(&self) -> EdiDocumentsApi {
        EdiDocumentsApi { commerce: self.inner.clone() }
    }

    /// Get the x402 payment protocol, agent cards, and credit ledger API.
    #[getter]
    fn x402(&self) -> X402Api {
        X402Api { commerce: self.inner.clone() }
    }

    /// Subscribe to in-process commerce events.
    fn subscribe_events(&self) -> PyResult<EventSubscription> {
        let commerce =
            self.inner.lock().map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(EventSubscription { inner: Mutex::new(commerce.subscribe_events()) })
    }

    /// Register a webhook endpoint for event delivery.
    #[pyo3(signature = (url, name=None, secret=None, event_types=None))]
    fn register_webhook(
        &self,
        url: String,
        name: Option<String>,
        secret: Option<String>,
        event_types: Option<Vec<String>>,
    ) -> PyResult<String> {
        let commerce =
            self.inner.lock().map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mut webhook =
            ::stateset_embedded::Webhook::new(name.unwrap_or_else(|| "Webhook".to_string()), url);
        if let Some(sec) = secret {
            webhook = webhook.with_secret(sec);
        }
        if let Some(events) = event_types {
            if !events.is_empty() {
                webhook = webhook.with_events(events);
            }
        }
        Ok(commerce.register_webhook(webhook).to_string())
    }

    /// Unregister a webhook endpoint by ID.
    fn unregister_webhook(&self, id: String) -> PyResult<bool> {
        let commerce =
            self.inner.lock().map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid: uuid::Uuid = id.parse().map_err(|_| PyValueError::new_err("Invalid UUID"))?;
        Ok(commerce.unregister_webhook(uuid))
    }

    /// List all registered webhook endpoints.
    fn list_webhooks(&self) -> PyResult<Vec<Webhook>> {
        let commerce =
            self.inner.lock().map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        Ok(commerce.list_webhooks().into_iter().map(Into::into).collect())
    }

    /// Strictly register a webhook endpoint, raising ValueError on unsafe URLs or RuntimeError on conflicts/disabled webhooks.
    #[pyo3(signature = (url, name=None, secret=None, event_types=None))]
    fn register_webhook_strict(
        &self,
        url: String,
        name: Option<String>,
        secret: Option<String>,
        event_types: Option<Vec<String>>,
    ) -> PyResult<String> {
        let commerce =
            self.inner.lock().map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mut webhook =
            ::stateset_embedded::Webhook::new(name.unwrap_or_else(|| "Webhook".to_string()), url);
        if let Some(sec) = secret {
            webhook = webhook.with_secret(sec);
        }
        if let Some(events) = event_types {
            if !events.is_empty() {
                webhook = webhook.with_events(events);
            }
        }
        let id = commerce.register_webhook_strict(webhook).map_err(|e| match e {
            ::stateset_embedded::WebhookRegistrationError::UnsafeUrl => {
                PyValueError::new_err(e.to_string())
            }
            ::stateset_embedded::WebhookRegistrationError::DuplicateId
            | ::stateset_embedded::WebhookRegistrationError::WebhooksDisabled => {
                PyRuntimeError::new_err(e.to_string())
            }
            _ => PyRuntimeError::new_err(e.to_string()),
        })?;
        Ok(id.to_string())
    }

    /// Attempt to register a webhook endpoint, returning None if rejected or disabled.
    #[pyo3(signature = (url, name=None, secret=None, event_types=None))]
    fn try_register_webhook(
        &self,
        url: String,
        name: Option<String>,
        secret: Option<String>,
        event_types: Option<Vec<String>>,
    ) -> PyResult<Option<String>> {
        let commerce =
            self.inner.lock().map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let mut webhook =
            ::stateset_embedded::Webhook::new(name.unwrap_or_else(|| "Webhook".to_string()), url);
        if let Some(sec) = secret {
            webhook = webhook.with_secret(sec);
        }
        if let Some(events) = event_types {
            if !events.is_empty() {
                webhook = webhook.with_events(events);
            }
        }
        Ok(commerce.try_register_webhook(webhook).map(|id| id.to_string()))
    }

    /// Get delivery history for a registered webhook.
    fn webhook_deliveries(&self, id: String) -> PyResult<Vec<WebhookDelivery>> {
        let commerce =
            self.inner.lock().map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let uuid = parse_uuid_str(&id, "webhook_id")?;
        Ok(commerce.webhook_deliveries(uuid).into_iter().map(Into::into).collect())
    }

    /// Emit a serialized `CommerceEvent` JSON payload into the local event bus.
    fn emit_event(&self, event_json: String) -> PyResult<()> {
        let commerce =
            self.inner.lock().map_err(|e| PyRuntimeError::new_err(format!("Lock error: {}", e)))?;
        let event: stateset_core::CommerceEvent = serde_json::from_str(&event_json)
            .map_err(|e| PyValueError::new_err(format!("Invalid CommerceEvent JSON: {e}")))?;
        commerce.emit_event(event);
        Ok(())
    }

    /// Get the revenue recognition (ASC 606) API.
    #[getter]
    fn revenue_recognition(&self) -> RevenueRecognition {
        RevenueRecognition { commerce: self.inner.clone() }
    }

    /// Get the cycle counts API.
    #[getter]
    fn cycle_counts(&self) -> CycleCounts {
        CycleCounts { commerce: self.inner.clone() }
    }

    /// Get the prepayments API (advance payments to suppliers).
    #[getter]
    fn prepayments(&self) -> Prepayments {
        Prepayments { commerce: self.inner.clone() }
    }

    /// Get the vendor credits API (supplier-owed credits).
    #[getter]
    fn vendor_credits(&self) -> VendorCredits {
        VendorCredits { commerce: self.inner.clone() }
    }

    /// Get the price schedules API (time-bounded pricing).
    #[getter]
    fn price_schedules(&self) -> PriceSchedules {
        PriceSchedules { commerce: self.inner.clone() }
    }

    /// Get the price levels API (B2B pricing tiers).
    #[getter]
    fn price_levels(&self) -> PriceLevels {
        PriceLevels { commerce: self.inner.clone() }
    }

    /// Get the transfer orders API (inter-warehouse stock movement).
    #[getter]
    fn transfer_orders(&self) -> TransferOrders {
        TransferOrders { commerce: self.inner.clone() }
    }

    /// Get the production batches API (grouping manufacturing work orders).
    #[getter]
    fn production_batches(&self) -> ProductionBatches {
        ProductionBatches { commerce: self.inner.clone() }
    }

    /// Get the supplier SKUs API (per-supplier SKU / unit-cost overrides).
    #[getter]
    fn supplier_skus(&self) -> SupplierSkus {
        SupplierSkus { commerce: self.inner.clone() }
    }

    /// Get the inbound shipments API (advance ship notices).
    #[getter]
    fn inbound_shipments(&self) -> InboundShipments {
        InboundShipments { commerce: self.inner.clone() }
    }

    /// Bind a trusted economic agent identity and operator-owned authority to a
    /// deny-by-default governed runtime (`EconomicAgentRuntime`).
    ///
    /// Both arguments are JSON strings mirroring `EconomicAgent` and
    /// `EconomicAuthority` and must come from trusted host configuration.
    fn agent(&self, agent_json: String, authority_json: String) -> PyResult<EconomicAgentRuntime> {
        let agent: stateset_core::EconomicAgent =
            serde_json::from_str(&agent_json).map_err(|error| {
                PyValueError::new_err(format!("Invalid economic agent JSON: {error}"))
            })?;
        let authority: stateset_core::EconomicAuthority = serde_json::from_str(&authority_json)
            .map_err(|error| {
                PyValueError::new_err(format!("Invalid economic authority JSON: {error}"))
            })?;
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let _ = commerce.agent(agent.clone(), &authority).map_err(|error| {
            PyValueError::new_err(format!("Invalid economic agent or authority: {error}"))
        })?;
        Ok(EconomicAgentRuntime { commerce: self.inner.clone(), agent, authority })
    }

    /// Return the active database backend name (`"sqlite"`, `"postgres"`, or `"external"`).
    fn backend(&self) -> PyResult<String> {
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        Ok(backend_name(commerce.backend()))
    }

    /// Run a lightweight, non-mutating engine health check.
    fn health_check(&self) -> PyResult<CommerceHealth> {
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        Ok(commerce.health_check().into())
    }

    /// Capture a point-in-time snapshot of engine counters and RED latency metrics.
    fn metrics_snapshot(&self) -> PyResult<MetricsSnapshot> {
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        Ok(commerce.metrics_snapshot().into())
    }

    /// Calculate tax for a cart using its items and shipping address, updating cart totals.
    fn calculate_cart_tax(&self, cart_id: String) -> PyResult<TaxCalculationResult> {
        let uuid: uuid::Uuid =
            cart_id.parse().map_err(|_| PyValueError::new_err("Invalid cart UUID"))?;
        let commerce = self
            .inner
            .lock()
            .map_err(|error| PyRuntimeError::new_err(format!("Lock error: {error}")))?;
        let result = commerce.calculate_cart_tax(uuid).map_err(|error| {
            PyRuntimeError::new_err(format!("Failed to calculate cart tax: {error}"))
        })?;
        result.try_into()
    }

    /// Get the vector search API for semantic search operations.
    ///
    /// Requires OPENAI_API_KEY environment variable to be set.
    ///
    /// Example:
    ///     vector = commerce.vector("sk-...")
    ///     results = vector.search_products("wireless bluetooth headphones", limit=10)
    fn vector(&self, openai_api_key: String) -> PyResult<VectorSearch> {
        Ok(VectorSearch { commerce: self.inner.clone(), api_key: openai_api_key })
    }
}

// ============================================================================
// Cross-binding crypto primitives
// ============================================================================
//
// Thin Python wrappers over the `stateset-crypto` Rust crate so the Python
// binding can verify the language-neutral test corpus at
// `bindings/test-vectors/v1.json`. Counterpart in Rust:
// `crates/stateset-crypto/tests/cross_binding_vectors.rs`. Counterpart in
// Node: `bindings/node/test/cross-binding-vectors.js`.

/// RFC 8785 JCS canonical-form bytes for a JSON string.
///
/// Returns the canonical UTF-8 byte sequence (callers SHA-256 it themselves
/// when comparing against ground truth).
#[pyfunction]
fn jcs_canonicalize(json_str: &str) -> PyResult<Vec<u8>> {
    let value: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|e| PyValueError::new_err(format!("invalid JSON: {e}")))?;
    ::stateset_crypto::canonicalize::canonicalize_json_bytes(&value)
        .map_err(|e| PyRuntimeError::new_err(format!("canonicalize: {e}")))
}

/// VES v1.0 payload-plain hash.
///
/// Equivalent to `sha256(domain.PAYLOAD_PLAIN || optional_salt || jcs(payload))`.
/// Salt, when provided, must be exactly 16 bytes.
#[pyfunction]
#[pyo3(signature = (json_str, salt=None))]
fn payload_plain_hash(json_str: &str, salt: Option<&[u8]>) -> PyResult<Vec<u8>> {
    let value: serde_json::Value = serde_json::from_str(json_str)
        .map_err(|e| PyValueError::new_err(format!("invalid JSON: {e}")))?;
    let salt_arr = match salt {
        None => None,
        Some(s) => {
            if s.len() != 16 {
                return Err(PyValueError::new_err(format!(
                    "salt must be exactly 16 bytes, got {}",
                    s.len()
                )));
            }
            let mut out = [0_u8; 16];
            out.copy_from_slice(s);
            Some(out)
        }
    };
    let digest = ::stateset_crypto::hash::compute_payload_plain_hash(&value, salt_arr.as_ref())
        .map_err(|e| PyRuntimeError::new_err(format!("payload_plain_hash: {e}")))?;
    Ok(digest.to_vec())
}

/// Merkle root for a list of 32-byte leaves.
///
/// Returns a 32-byte digest. Each leaf must be exactly 32 bytes. An empty
/// list yields the empty-tree sentinel from `stateset-crypto`.
#[pyfunction]
fn merkle_root(leaves: Vec<Vec<u8>>) -> PyResult<Vec<u8>> {
    let mut typed: Vec<[u8; 32]> = Vec::with_capacity(leaves.len());
    for (i, leaf) in leaves.iter().enumerate() {
        if leaf.len() != 32 {
            return Err(PyValueError::new_err(format!(
                "leaf {i} must be 32 bytes, got {}",
                leaf.len()
            )));
        }
        let mut buf = [0_u8; 32];
        buf.copy_from_slice(leaf);
        typed.push(buf);
    }
    Ok(::stateset_crypto::merkle::compute_merkle_root(&typed).to_vec())
}

// ============================================================================
// Module Definition
// ============================================================================

/// StateSet Embedded Commerce - Local-first commerce library
#[pymodule]
fn stateset_embedded(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // Cross-binding crypto primitives (verified by `test_cross_binding_vectors.py`).
    m.add_function(wrap_pyfunction!(jcs_canonicalize, m)?)?;
    m.add_function(wrap_pyfunction!(payload_plain_hash, m)?)?;
    m.add_function(wrap_pyfunction!(merkle_root, m)?)?;

    // Core
    m.add_class::<Commerce>()?;
    m.add_class::<KernelAudit>()?;
    m.add_class::<Approvals>()?;
    m.add_class::<ApprovalRequest>()?;
    m.add_class::<Outbox>()?;
    m.add_class::<KernelOutboxEvent>()?;
    m.add_class::<KernelOutboxHealth>()?;
    m.add_class::<EconomicAgentRuntime>()?;
    m.add_class::<RedSnapshot>()?;
    m.add_class::<MetricsSnapshot>()?;
    m.add_class::<CommerceHealth>()?;
    m.add_class::<SyncRuntime>()?;
    m.add_class::<SyncEvent>()?;
    m.add_class::<SyncStatus>()?;
    m.add_class::<SyncRemoteHead>()?;
    m.add_class::<SyncAcknowledgement>()?;
    m.add_class::<SyncRejection>()?;
    m.add_class::<SyncPushResult>()?;
    m.add_class::<SyncConfirmation>()?;
    m.add_class::<SyncDeadLetter>()?;
    m.add_class::<SyncPullResult>()?;
    m.add_class::<SyncSnapshot>()?;
    m.add_class::<SyncFullSyncResult>()?;

    // Customers
    m.add_class::<Customers>()?;
    m.add_class::<Customer>()?;
    m.add_class::<CustomerAddress>()?;
    m.add_class::<ShipmentItem>()?;
    m.add_class::<PurchaseOrderItem>()?;
    m.add_class::<ReceivePurchaseOrderItemInput>()?;
    m.add_class::<TaxLineItemInput>()?;
    m.add_class::<InspectionItem>()?;
    m.add_class::<BackupManifest>()?;
    m.add_class::<BackupReport>()?;
    m.add_class::<RestoreReport>()?;
    m.add_class::<ExportReport>()?;
    m.add_class::<ExportAllResult>()?;
    m.add_class::<ImportReport>()?;
    m.add_class::<MaintenanceApi>()?;
    m.add_class::<BillItem>()?;
    m.add_class::<PaymentAllocationInput>()?;
    m.add_class::<BillPayment>()?;
    m.add_class::<PaymentRun>()?;
    m.add_class::<WriteOff>()?;
    m.add_class::<PaymentApplicationLineInput>()?;
    m.add_class::<ArPaymentApplication>()?;
    m.add_class::<CreateJournalEntryLineInput>()?;
    m.add_class::<BalanceSheet>()?;
    m.add_class::<IncomeStatement>()?;
    m.add_class::<ReceiveItemLineInput>()?;
    m.add_class::<PutAway>()?;
    m.add_class::<BackorderFulfillment>()?;
    m.add_class::<BackorderAllocation>()?;
    m.add_class::<SkuBackorderSummary>()?;
    m.add_class::<OrderSearchResult>()?;
    m.add_class::<InventorySearchResult>()?;
    m.add_class::<Webhook>()?;
    m.add_class::<WebhookDelivery>()?;
    m.add_class::<EventSubscription>()?;
    m.add_class::<EdiDocument>()?;
    m.add_class::<EdiCount>()?;
    m.add_class::<EdiSummary>()?;
    m.add_class::<EdiDocumentsApi>()?;
    m.add_class::<X402Intent>()?;
    m.add_class::<X402AgentCard>()?;
    m.add_class::<X402CreditAccount>()?;
    m.add_class::<X402CreditTransaction>()?;
    m.add_class::<X402QuotedItemInput>()?;
    m.add_class::<X402QuotedItem>()?;
    m.add_class::<X402Quote>()?;
    m.add_class::<X402Purchase>()?;
    m.add_class::<X402CreditTerms>()?;
    m.add_class::<X402CreditEntry>()?;
    m.add_class::<X402CreditTermsMovement>()?;
    m.add_class::<X402AgentMessage>()?;
    m.add_class::<X402Api>()?;

    // Orders
    m.add_class::<Orders>()?;
    m.add_class::<Order>()?;
    m.add_class::<OrderItem>()?;
    m.add_class::<CreateOrderItemInput>()?;
    m.add_class::<ShipmentLineInput>()?;
    m.add_class::<CreateInvoiceItemInput>()?;
    m.add_class::<PromotionLineItemInput>()?;
    m.add_class::<CreatePurchaseOrderItemInput>()?;

    // Products
    m.add_class::<Products>()?;
    m.add_class::<Product>()?;
    m.add_class::<ProductVariant>()?;
    m.add_class::<CreateProductVariantInput>()?;

    // Custom Objects (custom states / metaobjects)
    m.add_class::<CustomObjectsApi>()?;
    m.add_class::<CustomObjectType>()?;
    m.add_class::<CustomFieldDefinition>()?;
    m.add_class::<CustomFieldDefinitionInput>()?;
    m.add_class::<CustomObject>()?;

    // Inventory
    m.add_class::<Inventory>()?;
    m.add_class::<InventoryItem>()?;
    m.add_class::<StockLevel>()?;
    m.add_class::<Reservation>()?;
    m.add_class::<InventoryTransaction>()?;

    // Returns
    m.add_class::<Returns>()?;
    m.add_class::<Return>()?;
    m.add_class::<ReturnItem>()?;
    m.add_class::<CreateReturnItemInput>()?;
    m.add_class::<GiftCards>()?;
    m.add_class::<GiftCard>()?;
    m.add_class::<GiftCardTransaction>()?;
    m.add_class::<StoreCredits>()?;
    m.add_class::<StoreCredit>()?;
    m.add_class::<StoreCreditTransaction>()?;
    m.add_class::<Reviews>()?;
    m.add_class::<Review>()?;
    m.add_class::<ReviewSummary>()?;
    m.add_class::<Wishlists>()?;
    m.add_class::<Wishlist>()?;
    m.add_class::<WishlistItem>()?;
    m.add_class::<Segments>()?;
    m.add_class::<Segment>()?;
    m.add_class::<SegmentRule>()?;
    m.add_class::<SegmentRuleInput>()?;
    m.add_class::<SegmentMembership>()?;
    m.add_class::<Loyalty>()?;
    m.add_class::<LoyaltyProgram>()?;
    m.add_class::<LoyaltyTier>()?;
    m.add_class::<LoyaltyTierInput>()?;
    m.add_class::<LoyaltyAccount>()?;
    m.add_class::<LoyaltyTransaction>()?;
    m.add_class::<Reward>()?;

    // Payments
    m.add_class::<Payments>()?;
    m.add_class::<Payment>()?;
    m.add_class::<PaymentMethod>()?;
    m.add_class::<Refund>()?;

    // Shipments
    m.add_class::<Shipments>()?;
    m.add_class::<Shipment>()?;
    m.add_class::<ShipmentEvent>()?;

    // Warranties
    m.add_class::<Warranties>()?;
    m.add_class::<Warranty>()?;
    m.add_class::<WarrantyClaim>()?;

    // Purchase Orders
    m.add_class::<PurchaseOrders>()?;
    m.add_class::<Supplier>()?;
    m.add_class::<PurchaseOrder>()?;

    // Invoices
    m.add_class::<Invoices>()?;
    m.add_class::<Invoice>()?;
    m.add_class::<InvoiceItem>()?;

    // Bill of Materials
    m.add_class::<BomApi>()?;
    m.add_class::<Bom>()?;
    m.add_class::<BomComponent>()?;

    // Work Orders
    m.add_class::<WorkOrders>()?;
    m.add_class::<WorkOrder>()?;
    m.add_class::<WorkOrderTask>()?;
    m.add_class::<WorkOrderMaterial>()?;

    // Carts
    m.add_class::<Carts>()?;
    m.add_class::<Cart>()?;
    m.add_class::<CartItem>()?;
    m.add_class::<CartAddress>()?;
    m.add_class::<AddCartItemInput>()?;
    m.add_class::<ShippingRate>()?;
    m.add_class::<CheckoutResult>()?;

    // Analytics
    m.add_class::<Analytics>()?;
    m.add_class::<SalesSummary>()?;
    m.add_class::<RevenueByPeriod>()?;
    m.add_class::<TopProduct>()?;
    m.add_class::<ProductPerformance>()?;
    m.add_class::<CustomerMetrics>()?;
    m.add_class::<TopCustomer>()?;
    m.add_class::<InventoryHealth>()?;
    m.add_class::<LowStockItem>()?;
    m.add_class::<InventoryMovement>()?;
    m.add_class::<OrderStatusBreakdown>()?;
    m.add_class::<FulfillmentMetrics>()?;
    m.add_class::<ReturnMetrics>()?;
    m.add_class::<DemandForecast>()?;
    m.add_class::<RevenueForecast>()?;

    // Currency
    m.add_class::<CurrencyOperations>()?;
    m.add_class::<ExchangeRate>()?;
    m.add_class::<ConversionResult>()?;
    m.add_class::<StoreCurrencySettings>()?;
    m.add_class::<SetExchangeRateInput>()?;

    // Subscriptions
    m.add_class::<Subscriptions>()?;
    m.add_class::<SubscriptionPlan>()?;
    m.add_class::<Subscription>()?;
    m.add_class::<BillingCycle>()?;
    m.add_class::<SubscriptionEvent>()?;

    // Promotions
    m.add_class::<PromotionsApi>()?;
    m.add_class::<Promotion>()?;
    m.add_class::<PromotionCondition>()?;
    m.add_class::<PromotionConditionInput>()?;
    m.add_class::<Coupon>()?;
    m.add_class::<ApplyPromotionsResult>()?;
    m.add_class::<RejectedPromotion>()?;
    m.add_class::<AppliedPromotion>()?;
    m.add_class::<PromotionUsage>()?;

    // Tax
    m.add_class::<TaxApi>()?;
    m.add_class::<TaxJurisdiction>()?;
    m.add_class::<TaxRate>()?;
    m.add_class::<TaxExemption>()?;
    m.add_class::<TaxSettings>()?;
    m.add_class::<TaxCalculationResult>()?;
    m.add_class::<UsStateTaxInfo>()?;
    m.add_class::<EuVatInfo>()?;
    m.add_class::<CanadianTaxInfo>()?;

    // Quality Control
    m.add_class::<QualityApi>()?;
    m.add_class::<Inspection>()?;
    m.add_class::<CreateInspectionItemInput>()?;
    m.add_class::<NonConformance>()?;
    m.add_class::<QualityHold>()?;
    m.add_class::<DefectCode>()?;

    // Lots/Batch Tracking
    m.add_class::<LotsApi>()?;
    m.add_class::<Lot>()?;
    m.add_class::<CreateLotInput>()?;
    m.add_class::<LotTransaction>()?;
    m.add_class::<LotCertificate>()?;
    m.add_class::<LotLocation>()?;
    m.add_class::<LotGenealogyLink>()?;
    m.add_class::<TraceNode>()?;
    m.add_class::<TraceabilityResult>()?;
    m.add_class::<LotBatchError>()?;
    m.add_class::<LotBatchResult>()?;

    // Serial Numbers
    m.add_class::<SerialsApi>()?;
    m.add_class::<SerialNumber>()?;
    m.add_class::<CreateSerialInput>()?;
    m.add_class::<SerialHistory>()?;
    m.add_class::<SerialReservation>()?;
    m.add_class::<WarrantyLookupStatus>()?;
    m.add_class::<SerialLookupResult>()?;
    m.add_class::<SerialValidation>()?;
    m.add_class::<SerialBatchError>()?;
    m.add_class::<SerialBatchResult>()?;

    // Warehouse
    m.add_class::<WarehouseApi>()?;
    m.add_class::<Warehouse>()?;
    m.add_class::<WarehouseLocation>()?;
    m.add_class::<WarehouseZone>()?;
    m.add_class::<CreateLocationInput>()?;
    m.add_class::<LocationBatchError>()?;
    m.add_class::<LocationBatchResult>()?;
    m.add_class::<LocationInventory>()?;
    m.add_class::<LocationMovement>()?;
    m.add_class::<WarehouseBin>()?;
    m.add_class::<BinLevel>()?;
    m.add_class::<BinMovement>()?;
    m.add_class::<BinReconciliation>()?;

    // Receiving
    m.add_class::<ReceivingApi>()?;
    m.add_class::<Receipt>()?;
    m.add_class::<ReceiptLine>()?;
    m.add_class::<CreateReceiptItemInput>()?;
    m.add_class::<CreateReceiptInput>()?;
    m.add_class::<ReceiptBatchError>()?;
    m.add_class::<ReceiptBatchResult>()?;

    // Fulfillment
    m.add_class::<FulfillmentApi>()?;
    m.add_class::<Wave>()?;
    m.add_class::<PickTask>()?;
    m.add_class::<PackTask>()?;
    m.add_class::<Carton>()?;
    m.add_class::<CartonItem>()?;
    m.add_class::<ShipTask>()?;
    m.add_class::<CreateWaveInput>()?;
    m.add_class::<WaveBatchError>()?;
    m.add_class::<WaveBatchResult>()?;

    // Accounts Payable
    m.add_class::<AccountsPayableApi>()?;
    m.add_class::<Bill>()?;
    m.add_class::<ApAgingSummary>()?;
    m.add_class::<CreateBillItemInput>()?;
    m.add_class::<CreateBillInput>()?;
    m.add_class::<PaymentAllocation>()?;
    m.add_class::<SupplierApSummary>()?;
    m.add_class::<BillBatchError>()?;
    m.add_class::<BillBatchResult>()?;

    // Accounts Receivable
    m.add_class::<AccountsReceivableApi>()?;
    m.add_class::<ArAgingSummary>()?;
    m.add_class::<CreditMemo>()?;
    m.add_class::<CustomerArAging>()?;
    m.add_class::<CollectionActivity>()?;
    m.add_class::<CustomerArSummary>()?;
    m.add_class::<StatementLineItem>()?;
    m.add_class::<CustomerStatement>()?;

    // Cost Accounting
    m.add_class::<CostAccountingApi>()?;
    m.add_class::<ItemCost>()?;
    m.add_class::<InventoryValuation>()?;
    m.add_class::<CostLayer>()?;
    m.add_class::<CostTransaction>()?;
    m.add_class::<CostVariance>()?;
    m.add_class::<CostAdjustment>()?;
    m.add_class::<CostRollup>()?;
    m.add_class::<SkuCostSummary>()?;
    m.add_class::<CogsRow>()?;
    m.add_class::<TransactionCogsReport>()?;
    m.add_class::<ZeroCostLine>()?;
    m.add_class::<ZeroValuationItem>()?;
    m.add_class::<CloseBooksReport>()?;

    // Credit Management
    m.add_class::<CreditApi>()?;
    m.add_class::<CreditAccount>()?;
    m.add_class::<CreditCheckResult>()?;
    m.add_class::<CreditHold>()?;
    m.add_class::<CreditApplication>()?;
    m.add_class::<CreditTransaction>()?;
    m.add_class::<CustomerCreditSummary>()?;
    m.add_class::<CreditAgingEntry>()?;

    // Backorder Management
    m.add_class::<BackorderApi>()?;
    m.add_class::<Backorder>()?;
    m.add_class::<BackorderSummary>()?;

    // General Ledger
    m.add_class::<GeneralLedgerApi>()?;
    m.add_class::<GlAccount>()?;
    m.add_class::<CreateGlAccountInput>()?;
    m.add_class::<GlAccountBatchError>()?;
    m.add_class::<GlAccountBatchResult>()?;
    m.add_class::<JournalEntry>()?;
    m.add_class::<JournalEntryLine>()?;
    m.add_class::<TrialBalance>()?;
    m.add_class::<GlPeriod>()?;
    m.add_class::<RevaluationLine>()?;
    m.add_class::<RevaluationResult>()?;
    m.add_class::<CloseMonthStep>()?;
    m.add_class::<CloseMonthReport>()?;

    // Three-Way Match (Accounts Payable)
    m.add_class::<ThreeWayMatchLine>()?;
    m.add_class::<ThreeWayMatchResult>()?;

    // Fixed Assets
    m.add_class::<FixedAssets>()?;
    m.add_class::<FixedAsset>()?;
    m.add_class::<AssetDisposal>()?;
    m.add_class::<DepreciationEntry>()?;
    m.add_class::<DepreciationSchedule>()?;

    // Revenue Recognition
    m.add_class::<RevenueRecognition>()?;
    m.add_class::<RevenueContract>()?;
    m.add_class::<PerformanceObligation>()?;
    m.add_class::<PerformanceObligationInput>()?;
    m.add_class::<RevenueScheduleEntry>()?;
    m.add_class::<RevenueSchedule>()?;

    // Cycle Counts
    m.add_class::<CycleCounts>()?;
    m.add_class::<CycleCount>()?;
    m.add_class::<CycleCountLine>()?;
    m.add_class::<CycleCountLineInput>()?;
    m.add_class::<RecordCycleCountLineInput>()?;

    // Prepayments
    m.add_class::<Prepayments>()?;
    m.add_class::<Prepayment>()?;
    m.add_class::<PrepaymentApplication>()?;

    // Vendor Credits
    m.add_class::<VendorCredits>()?;
    m.add_class::<VendorCredit>()?;
    m.add_class::<VendorCreditApplication>()?;

    // Price Schedules
    m.add_class::<PriceSchedules>()?;
    m.add_class::<PriceSchedule>()?;
    m.add_class::<PriceScheduleEntry>()?;

    // Price Levels
    m.add_class::<PriceLevels>()?;
    m.add_class::<PriceLevel>()?;
    m.add_class::<PriceLevelEntry>()?;

    // Transfer Orders
    m.add_class::<TransferOrders>()?;
    m.add_class::<TransferOrder>()?;
    m.add_class::<TransferOrderItem>()?;
    m.add_class::<TransferOrderItemInput>()?;

    // Production Batches
    m.add_class::<ProductionBatches>()?;
    m.add_class::<ProductionBatch>()?;

    // Supplier SKUs
    m.add_class::<SupplierSkus>()?;
    m.add_class::<SupplierSku>()?;
    m.add_class::<SupplierSkuBulkItemInput>()?;

    // Inbound Shipments
    m.add_class::<InboundShipments>()?;
    m.add_class::<InboundShipment>()?;
    m.add_class::<InboundShipmentItem>()?;
    m.add_class::<InboundShipmentItemInput>()?;

    // Vector Search
    m.add_class::<VectorSearch>()?;
    m.add_class::<ProductSearchResult>()?;
    m.add_class::<CustomerSearchResult>()?;
    m.add_class::<EmbeddingStats>()?;

    // Activity Logs
    m.add_class::<ActivityLogs>()?;
    m.add_class::<ActivityLogEntry>()?;

    // Channels
    m.add_class::<Channels>()?;
    m.add_class::<Channel>()?;
    m.add_class::<ChannelProductMapping>()?;
    m.add_class::<ChannelProductSyncItem>()?;

    // Companies
    m.add_class::<Companies>()?;
    m.add_class::<Company>()?;
    m.add_class::<CompanyShippingAddress>()?;
    m.add_class::<CompanyPriceOverride>()?;
    m.add_class::<Contact>()?;

    // Units of Measure
    m.add_class::<UnitClass>()?;
    m.add_class::<UnitOfMeasure>()?;
    m.add_class::<UnitConversionRule>()?;
    m.add_class::<UnitsOfMeasure>()?;

    // Shipping Zones
    m.add_class::<ShippingZones>()?;
    m.add_class::<ShippingZone>()?;
    m.add_class::<ShippingCondition>()?;
    m.add_class::<ZoneShippingMethod>()?;
    m.add_class::<ZoneShippingRate>()?;

    // Stock Snapshots
    m.add_class::<CaptureStockLineInput>()?;
    m.add_class::<StockSnapshotLine>()?;
    m.add_class::<StockSnapshot>()?;
    m.add_class::<InventoryAgingBucket>()?;
    m.add_class::<InventoryAgingReport>()?;
    m.add_class::<StockSnapshots>()?;

    // Print Stations
    m.add_class::<PrintStations>()?;
    m.add_class::<PrintStation>()?;
    m.add_class::<PairStationResult>()?;
    m.add_class::<PrintJob>()?;

    // Integration Mappings
    m.add_class::<IntegrationMappings>()?;
    m.add_class::<IntegrationMapping>()?;
    m.add_class::<CreateIntegrationMappingInput>()?;

    // Integration Field Mappings
    m.add_class::<IntegrationFieldMappings>()?;
    m.add_class::<IntegrationFieldMapping>()?;
    m.add_class::<NewIntegrationFieldMapping>()?;

    // Payment Obligations
    m.add_class::<PaymentObligation>()?;
    m.add_class::<PaymentObligationDashboard>()?;
    m.add_class::<PaymentObligations>()?;

    // Purgatory
    m.add_class::<Purgatory>()?;
    m.add_class::<PurgatoryOrder>()?;
    m.add_class::<PurgatoryLineItem>()?;
    m.add_class::<IngestLineItemInput>()?;

    // Topology Snapshots
    m.add_class::<TopologySnapshots>()?;
    m.add_class::<TopologySnapshot>()?;

    // Vendor Returns
    m.add_class::<VendorReturns>()?;
    m.add_class::<VendorReturn>()?;
    m.add_class::<VendorReturnItem>()?;
    m.add_class::<VendorReturnItemInput>()?;

    // Fraud
    m.add_class::<Fraud>()?;
    m.add_class::<FraudSignalInput>()?;
    m.add_class::<FraudSignal>()?;
    m.add_class::<FraudAssessment>()?;
    m.add_class::<FraudRule>()?;

    // Search configuration
    m.add_class::<SearchFieldInput>()?;
    m.add_class::<FacetConfigInput>()?;
    m.add_class::<SynonymGroupInput>()?;
    m.add_class::<BoostRuleInput>()?;
    m.add_class::<SearchField>()?;
    m.add_class::<FacetConfig>()?;
    m.add_class::<SynonymGroup>()?;
    m.add_class::<BoostRule>()?;
    m.add_class::<SearchConfig>()?;
    m.add_class::<SearchConfigs>()?;

    // ERC-8004 Trustless Agents
    m.add_class::<AgentIdentity>()?;
    m.add_class::<AgentFeedback>()?;
    m.add_class::<AgentFeedbackResponse>()?;
    m.add_class::<FeedbackSummary>()?;
    m.add_class::<AgentValidationRequest>()?;
    m.add_class::<AgentValidationResponse>()?;
    m.add_class::<AgentValidationStatus>()?;
    m.add_class::<ValidationSummary>()?;
    m.add_class::<Erc8004>()?;

    Ok(())
}

mod domains {
    use super::*;

    mod accounts_payable;
    mod accounts_receivable;
    mod activity_logs;
    mod agent;
    mod analytics;
    mod approvals;
    mod backorders;
    mod bom;
    mod carts;
    mod channels;
    mod companies;
    mod cost_accounting;
    mod credit;
    mod currency;
    mod custom_objects;
    mod customers;
    mod cycle_counts;
    mod edi_documents;
    mod erc8004;
    mod events;
    mod fixed_assets;
    mod fraud;
    mod fulfillment;
    mod general_ledger;
    mod gift_cards;
    mod inbound_shipments;
    mod integration_field_mappings;
    mod integration_mappings;
    mod inventory;
    mod invoices;
    mod kernel_audit;
    mod lots;
    mod loyalty;
    mod maintenance;
    mod orders;
    mod outbox;
    mod payment_obligations;
    mod payments;
    mod prepayments;
    mod price_levels;
    mod price_schedules;
    mod print_stations;
    mod production_batches;
    mod products;
    mod promotions;
    mod purchase_orders;
    mod purgatory;
    mod quality;
    mod receiving;
    mod returns;
    mod revenue_recognition;
    mod reviews;
    mod search_config;
    mod segments;
    mod serials;
    mod shipments;
    mod shipping_zones;
    mod stock_snapshots;
    mod store_credits;
    mod subscriptions;
    mod supplier_skus;
    mod sync;
    mod tax;
    mod topology_snapshots;
    mod transfer_orders;
    mod units_of_measure;
    mod vector_search;
    mod vendor_credits;
    mod vendor_returns;
    mod warehouse;
    mod warranties;
    mod wishlists;
    mod work_orders;
    mod x402;

    pub(crate) use accounts_payable::*;
    pub(crate) use accounts_receivable::*;
    pub(crate) use activity_logs::*;
    pub(crate) use agent::*;
    pub(crate) use analytics::*;
    pub(crate) use approvals::*;
    pub(crate) use backorders::*;
    pub(crate) use bom::*;
    pub(crate) use carts::*;
    pub(crate) use channels::*;
    pub(crate) use companies::*;
    pub(crate) use cost_accounting::*;
    pub(crate) use credit::*;
    pub(crate) use currency::*;
    pub(crate) use custom_objects::*;
    pub(crate) use customers::*;
    pub(crate) use cycle_counts::*;
    pub(crate) use edi_documents::*;
    pub(crate) use erc8004::*;
    pub(crate) use events::*;
    pub(crate) use fixed_assets::*;
    pub(crate) use fraud::*;
    pub(crate) use fulfillment::*;
    pub(crate) use general_ledger::*;
    pub(crate) use gift_cards::*;
    pub(crate) use inbound_shipments::*;
    pub(crate) use integration_field_mappings::*;
    pub(crate) use integration_mappings::*;
    pub(crate) use inventory::*;
    pub(crate) use invoices::*;
    pub(crate) use kernel_audit::*;
    pub(crate) use lots::*;
    pub(crate) use loyalty::*;
    pub(crate) use maintenance::*;
    pub(crate) use orders::*;
    pub(crate) use outbox::*;
    pub(crate) use payment_obligations::*;
    pub(crate) use payments::*;
    pub(crate) use prepayments::*;
    pub(crate) use price_levels::*;
    pub(crate) use price_schedules::*;
    pub(crate) use print_stations::*;
    pub(crate) use production_batches::*;
    pub(crate) use products::*;
    pub(crate) use promotions::*;
    pub(crate) use purchase_orders::*;
    pub(crate) use purgatory::*;
    pub(crate) use quality::*;
    pub(crate) use receiving::*;
    pub(crate) use returns::*;
    pub(crate) use revenue_recognition::*;
    pub(crate) use reviews::*;
    pub(crate) use search_config::*;
    pub(crate) use segments::*;
    pub(crate) use serials::*;
    pub(crate) use shipments::*;
    pub(crate) use shipping_zones::*;
    pub(crate) use stock_snapshots::*;
    pub(crate) use store_credits::*;
    pub(crate) use subscriptions::*;
    pub(crate) use supplier_skus::*;
    pub(crate) use sync::*;
    pub(crate) use tax::*;
    pub(crate) use topology_snapshots::*;
    pub(crate) use transfer_orders::*;
    pub(crate) use units_of_measure::*;
    pub(crate) use vector_search::*;
    pub(crate) use vendor_credits::*;
    pub(crate) use vendor_returns::*;
    pub(crate) use warehouse::*;
    pub(crate) use warranties::*;
    pub(crate) use wishlists::*;
    pub(crate) use work_orders::*;
    pub(crate) use x402::*;
}
use domains::*;
