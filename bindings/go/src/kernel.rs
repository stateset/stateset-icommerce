//! Governed kernel commands, economic budgets, read-only audit verification,
//! autonomous economic agent runtime, and engine introspection FFI for Go.

use super::*;
use serde::Serialize;
use std::cell::RefCell;

thread_local! {
    static LAST_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(crate) fn clear_last_error() {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

pub(crate) fn set_last_error(message: impl Into<String>) {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = Some(message.into());
    });
}

pub(crate) fn json_result<T: Serialize>(result: Result<T, String>) -> *mut c_char {
    match result {
        Ok(value) => match serde_json::to_string(&value) {
            Ok(json) => {
                clear_last_error();
                string_to_cstr(json)
            }
            Err(error) => {
                set_last_error(format!("JSON serialization failed: {error}"));
                ptr::null_mut()
            }
        },
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

/// Return the most recent error recorded on the calling thread, or null if none.
/// Caller must free the returned string with `stateset_free_string`.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_last_error() -> *mut c_char {
    LAST_ERROR.with(|slot| match slot.borrow().as_deref() {
        Some(msg) => string_to_cstr(msg.to_owned()),
        None => ptr::null_mut(),
    })
}

#[derive(Serialize)]
struct RedSnapshotDto {
    requests: u64,
    errors: u64,
    duration_total_ms: f64,
    error_rate: f64,
    avg_duration_ms: f64,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
}

#[derive(Serialize)]
struct MetricsSnapshotDto {
    enabled: bool,
    orders_created: u64,
    customers_created: u64,
    products_created: u64,
    returns_requested: u64,
    carts_created: u64,
    cart_checkouts_completed: u64,
    shipments_created: u64,
    shipments_delivered: u64,
    subscriptions_created: u64,
    payments_completed: u64,
    inventory_adjustments: u64,
    a2a_quotes_created: u64,
    a2a_purchases_created: u64,
    x402_intents_created: u64,
    x402_intents_settled: u64,
    policy_evaluations: u64,
    policy_denials: u64,
    agent_registrations: u64,
    webhook_deliveries: u64,
    webhook_failures: u64,
    order_amount_total: f64,
    payment_amount_total: f64,
    inventory_delta_total: f64,
    red_global: RedSnapshotDto,
}

impl From<stateset_embedded::MetricsSnapshot> for MetricsSnapshotDto {
    fn from(m: stateset_embedded::MetricsSnapshot) -> Self {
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
            red_global: RedSnapshotDto {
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

#[derive(Serialize)]
struct CommerceHealthDto {
    healthy: bool,
    backend: String,
    database_reachable: bool,
    database_error: Option<String>,
    metrics: MetricsSnapshotDto,
    event_subscribers: usize,
    checked_at: String,
}

fn backend_name(backend: stateset_embedded::CommerceBackend) -> String {
    match backend {
        stateset_embedded::CommerceBackend::Sqlite => "sqlite".to_owned(),
        stateset_embedded::CommerceBackend::Postgres => "postgres".to_owned(),
        stateset_embedded::CommerceBackend::External => "external".to_owned(),
        other => format!("{other:?}").to_lowercase(),
    }
}

impl From<stateset_embedded::CommerceHealth> for CommerceHealthDto {
    fn from(h: stateset_embedded::CommerceHealth) -> Self {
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

// =============================================================================
// Governed Kernel Commands & Economic Budgets
// =============================================================================

/// Execute a versioned commerce kernel command under host-supplied policy.
/// Returns durable receipt JSON, or null on error (call `stateset_last_error`).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_execute_kernel_command(
    handle: *mut CommerceHandle,
    command_json: *const c_char,
    policy_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let cmd_str = cstr_to_string(command_json).ok_or("Missing kernel command JSON")?;
        let pol_str = cstr_to_string(policy_json).ok_or("Missing kernel policy JSON")?;
        let command: serde_json::Value = serde_json::from_str(&cmd_str)
            .map_err(|e| format!("Invalid kernel command JSON: {e}"))?;
        let policy: stateset_core::KernelPolicy = serde_json::from_str(&pol_str)
            .map_err(|e| format!("Invalid kernel policy JSON: {e}"))?;
        use_handle(handle, |commerce| {
            commerce
                .execute_kernel_command(command, policy)
                .map_err(|e| format!("Kernel execution failed: {e}"))
        })
    })();
    json_result(result)
}

/// Authorize and claim a typed external host effect under host-supplied policy.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_begin_kernel_host_effect(
    handle: *mut CommerceHandle,
    command_json: *const c_char,
    policy_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::HostEffectBegin, String> {
        let cmd_str = cstr_to_string(command_json).ok_or("Missing host-effect command JSON")?;
        let pol_str = cstr_to_string(policy_json).ok_or("Missing kernel policy JSON")?;
        let command: stateset_core::CommandEnvelope<stateset_core::HostEffectIntent> =
            serde_json::from_str(&cmd_str)
                .map_err(|e| format!("Invalid host-effect command JSON: {e}"))?;
        let policy: stateset_core::KernelPolicy = serde_json::from_str(&pol_str)
            .map_err(|e| format!("Invalid kernel policy JSON: {e}"))?;
        use_handle(handle, |commerce| {
            commerce
                .begin_kernel_host_effect(&command, policy)
                .map_err(|e| format!("Host-effect begin failed: {e}"))
        })
    })();
    json_result(result)
}

/// Seal verified evidence obtained by the holder of the original dispatch token.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_finish_kernel_host_effect(
    handle: *mut CommerceHandle,
    command_json: *const c_char,
    policy_json: *const c_char,
    confirmation_json: *const c_char,
) -> *mut c_char {
    let result =
        (|| -> Result<stateset_core::ExecutionReceipt<stateset_core::HostEffectRecord>, String> {
            let cmd_str = cstr_to_string(command_json).ok_or("Missing host-effect command JSON")?;
            let pol_str = cstr_to_string(policy_json).ok_or("Missing kernel policy JSON")?;
            let conf_str =
                cstr_to_string(confirmation_json).ok_or("Missing host-effect confirmation JSON")?;
            let command: stateset_core::CommandEnvelope<stateset_core::HostEffectIntent> =
                serde_json::from_str(&cmd_str)
                    .map_err(|e| format!("Invalid host-effect command JSON: {e}"))?;
            let policy: stateset_core::KernelPolicy = serde_json::from_str(&pol_str)
                .map_err(|e| format!("Invalid kernel policy JSON: {e}"))?;
            let confirmation: stateset_core::HostEffectFinish = serde_json::from_str(&conf_str)
                .map_err(|e| format!("Invalid host-effect finish JSON: {e}"))?;
            use_handle(handle, |commerce| {
                commerce
                    .finish_kernel_host_effect(&command, policy, &confirmation)
                    .map_err(|e| format!("Host-effect finish failed: {e}"))
            })
        })();
    json_result(result)
}

/// Record independently verified operator evidence after an ambiguous host outcome.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_reconcile_kernel_host_effect(
    handle: *mut CommerceHandle,
    command_json: *const c_char,
    policy_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::ExecutionReceipt<uuid::Uuid>, String> {
        let cmd_str = cstr_to_string(command_json).ok_or("Missing host-effect reconcile JSON")?;
        let pol_str = cstr_to_string(policy_json).ok_or("Missing kernel policy JSON")?;
        let command: stateset_core::CommandEnvelope<stateset_core::ReconcileHostEffect> =
            serde_json::from_str(&cmd_str)
                .map_err(|e| format!("Invalid host-effect reconcile JSON: {e}"))?;
        let policy: stateset_core::KernelPolicy = serde_json::from_str(&pol_str)
            .map_err(|e| format!("Invalid kernel policy JSON: {e}"))?;
        use_handle(handle, |commerce| {
            commerce
                .reconcile_kernel_host_effect(&command, policy)
                .map_err(|e| format!("Host-effect reconcile failed: {e}"))
        })
    })();
    json_result(result)
}

/// Provision an immutable, durable monetary authority budget for governed commands.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_provision_economic_budget(
    handle: *mut CommerceHandle,
    budget_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::EconomicBudgetStatus, String> {
        let raw = cstr_to_string(budget_json).ok_or("Missing economic budget JSON")?;
        let budget: stateset_core::EconomicBudget =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid economic budget JSON: {e}"))?;
        use_handle(handle, |commerce| {
            commerce
                .provision_economic_budget(&budget)
                .map_err(|e| format!("Budget provisioning failed: {e}"))
        })
    })();
    json_result(result)
}

/// Read exact committed and available balances for a durable budget.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_economic_budget_status(
    handle: *mut CommerceHandle,
    budget_id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Option<stateset_core::EconomicBudgetStatus>, String> {
        let id = cstr_to_opt_string(budget_id).ok_or("Missing budget_id")?;
        use_handle(handle, |commerce| {
            commerce.economic_budget_status(&id).map_err(|e| format!("Budget lookup failed: {e}"))
        })
    })();
    json_result(result)
}

/// List durable economic budgets matching an optional JSON filter (empty/null = all).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_list_economic_budgets(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Vec<stateset_core::EconomicBudgetStatus>, String> {
        let filter: stateset_core::EconomicBudgetFilter = match cstr_to_opt_string(filter_json) {
            Some(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw)
                .map_err(|e| format!("Invalid economic budget filter JSON: {e}"))?,
            _ => stateset_core::EconomicBudgetFilter::default(),
        };
        use_handle(handle, |commerce| {
            commerce
                .list_economic_budgets(&filter)
                .map_err(|e| format!("Budget listing failed: {e}"))
        })
    })();
    json_result(result)
}

/// List immutable debit commitments recorded against one economic budget.
/// Pass `limit <= 0` for the default limit.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_list_economic_budget_commitments(
    handle: *mut CommerceHandle,
    budget_id: *const c_char,
    limit: c_int,
) -> *mut c_char {
    let result = (|| -> Result<Vec<stateset_core::EconomicBudgetCommitment>, String> {
        let id = cstr_to_opt_string(budget_id).ok_or("Missing budget_id")?;
        let limit_opt = if limit > 0 { Some(limit as u32) } else { None };
        use_handle(handle, |commerce| {
            commerce
                .list_economic_budget_commitments(&id, limit_opt)
                .map_err(|e| format!("Budget commitment lookup failed: {e}"))
        })
    })();
    json_result(result)
}

// =============================================================================
// Engine Introspection & Cart Tax / Promotions
// =============================================================================

/// Return the active database backend name (`"sqlite"`, `"postgres"`, or `"external"`).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_backend(handle: *mut CommerceHandle) -> *mut c_char {
    match use_handle(handle, |commerce| Ok(backend_name(commerce.backend()))) {
        Ok(name) => {
            clear_last_error();
            string_to_cstr(name)
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

/// Run a lightweight, non-mutating engine health check and return JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_health_check(handle: *mut CommerceHandle) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| Ok(CommerceHealthDto::from(commerce.health_check())));
    json_result(result)
}

/// Capture a point-in-time snapshot of engine counters and RED latency metrics as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_metrics_snapshot(handle: *mut CommerceHandle) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| Ok(MetricsSnapshotDto::from(commerce.metrics_snapshot())));
    json_result(result)
}

/// Calculate tax for a cart using its items and shipping address, returning JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_calculate_cart_tax(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::TaxCalculationResult, String> {
        let raw_id = cstr_to_opt_string(cart_id).ok_or("Missing cart_id")?;
        let uuid: uuid::Uuid = raw_id.parse().map_err(|_| "Invalid cart UUID".to_owned())?;
        use_handle(handle, |commerce| {
            commerce
                .calculate_cart_tax(uuid)
                .map_err(|e| format!("Failed to calculate cart tax: {e}"))
        })
    })();
    json_result(result)
}

/// Evaluate and apply active promotions/coupons to a cart, returning JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_apply_cart_promotions(
    handle: *mut CommerceHandle,
    cart_id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::ApplyPromotionsResult, String> {
        let raw_id = cstr_to_opt_string(cart_id).ok_or("Missing cart_id")?;
        let uuid: uuid::Uuid = raw_id.parse().map_err(|_| "Invalid cart UUID".to_owned())?;
        use_handle(handle, |commerce| {
            commerce
                .apply_cart_promotions(uuid)
                .map_err(|e| format!("Failed to apply cart promotions: {e}"))
        })
    })();
    json_result(result)
}

// =============================================================================
// Read-Only Kernel Audit Verification & Portable Bundle Export
// =============================================================================

/// Verify the live receipt hash chain and return verification JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_chain(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        let audit = commerce.kernel_audit().map_err(|e| e.to_string())?;
        audit.verify_chain().map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Export a chain checkpoint as JSON for independent retention.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_checkpoint(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        let audit = commerce.kernel_audit().map_err(|e| e.to_string())?;
        audit.checkpoint().map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Export an Ed25519-signed chain checkpoint as JSON for independent verification.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_signed_checkpoint(
    handle: *mut CommerceHandle,
    signer_id: *const c_char,
    key_id: *const c_char,
    private_key: *const u8,
    private_key_len: usize,
) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let signer = cstr_to_string(signer_id).ok_or("Missing signer_id")?;
        let key_label = cstr_to_string(key_id).ok_or("Missing key_id")?;
        if private_key.is_null() || private_key_len != 32 {
            return Err(format!(
                "private_key must be exactly 32 raw Ed25519 seed bytes (got {private_key_len})"
            ));
        }
        // SAFETY: Caller passes a valid pointer to at least `private_key_len` (32) bytes.
        let key_slice = unsafe { std::slice::from_raw_parts(private_key, private_key_len) };
        let mut key = [0u8; 32];
        key.copy_from_slice(key_slice);
        use_handle(handle, |commerce| {
            let audit = commerce.kernel_audit().map_err(|e| e.to_string())?;
            audit.signed_checkpoint(signer, key_label, &key).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Compare a retained checkpoint JSON against the live chain.
/// Returns 1 when valid, 0 when mismatch, -1 on error (call `stateset_last_error`).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_checkpoint(
    handle: *mut CommerceHandle,
    checkpoint_json: *const c_char,
) -> c_int {
    let result = (|| -> Result<bool, String> {
        let raw = cstr_to_string(checkpoint_json).ok_or("Missing audit checkpoint JSON")?;
        let checkpoint = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid audit checkpoint JSON: {e}"))?;
        use_handle(handle, |commerce| {
            let audit = commerce.kernel_audit().map_err(|e| e.to_string())?;
            audit.verify_checkpoint(&checkpoint).map_err(|e| e.to_string())
        })
    })();
    match result {
        Ok(true) => {
            clear_last_error();
            1
        }
        Ok(false) => {
            clear_last_error();
            0
        }
        Err(error) => {
            set_last_error(error);
            -1
        }
    }
}

/// Export the verified chain and checkpoint as a portable JSON bundle.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_export_bundle(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        let audit = commerce.kernel_audit().map_err(|e| e.to_string())?;
        audit.export_bundle().map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Verify an exported audit bundle JSON offline (no Commerce handle required).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_bundle(bundle_json: *const c_char) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let raw = cstr_to_string(bundle_json).ok_or("Missing audit bundle JSON")?;
        let bundle =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid audit bundle JSON: {e}"))?;
        stateset_embedded::KernelAudit::verify_bundle(&bundle).map_err(|e| e.to_string())
    })();
    json_result(result)
}

/// Export an offline-verifiable CNSA 2.0 (SHA-384) store state proof as JSON.
/// Pass a null or empty `store_id` for the default store identifier.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_export_state_proof(
    handle: *mut CommerceHandle,
    store_id: *const c_char,
) -> *mut c_char {
    let store = cstr_to_opt_string(store_id).filter(|s| !s.trim().is_empty());
    let result = use_handle(handle, |commerce| {
        commerce.export_verifiable_state_proof(store.as_deref()).map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Export an Ed25519-signed state proof envelope (`{ public_key_hex, signed_state_proof }`) as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_export_signed_state_proof(
    handle: *mut CommerceHandle,
    signer_id: *const c_char,
    signing_key_seed_hex: *const c_char,
    store_id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let signer = cstr_to_string(signer_id).ok_or("Missing signer_id")?;
        let seed_hex =
            cstr_to_string(signing_key_seed_hex).ok_or("Missing signing_key_seed_hex")?;
        let store = cstr_to_opt_string(store_id).filter(|s| !s.trim().is_empty());
        use_handle(handle, |commerce| {
            let (public_key_hex, signed_state_proof) = commerce
                .export_signed_state_proof_ed25519_hex(store.as_deref(), signer, &seed_hex)
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_state_proof": signed_state_proof,
            }))
        })
    })();
    json_result(result)
}

/// Export a CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof envelope as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_export_signed_state_proof_mldsa87(
    handle: *mut CommerceHandle,
    signer_id: *const c_char,
    mldsa87_seed_hex: *const c_char,
    store_id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let signer = cstr_to_string(signer_id).ok_or("Missing signer_id")?;
        let seed_hex = cstr_to_string(mldsa87_seed_hex).ok_or("Missing mldsa87_seed_hex")?;
        let store = cstr_to_opt_string(store_id).filter(|s| !s.trim().is_empty());
        use_handle(handle, |commerce| {
            let (public_key_hex, signed_state_proof) = commerce
                .export_signed_state_proof_mldsa87_hex(store.as_deref(), signer, &seed_hex)
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_state_proof": signed_state_proof,
            }))
        })
    })();
    json_result(result)
}

/// Verify a CNSA 2.0 (SHA-384) store state proof completely offline (no Commerce handle required).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_state_proof(
    proof_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let raw = cstr_to_string(proof_json).ok_or("Missing state proof JSON")?;
        let proof =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid state proof JSON: {e}"))?;
        Ok(stateset_embedded::KernelAudit::verify_state_proof(&proof))
    })();
    json_result(result)
}

/// Verify an Ed25519-signed store state proof completely offline using a 64-char hex public key.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_signed_state_proof(
    signed_json: *const c_char,
    public_key_hex: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let raw = cstr_to_string(signed_json).ok_or("Missing signed state proof JSON")?;
        let pk_hex = cstr_to_string(public_key_hex).ok_or("Missing public_key_hex")?;
        let signed = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid signed state proof JSON: {e}"))?;
        stateset_embedded::KernelAudit::verify_signed_state_proof_hex(&signed, &pk_hex)
            .map_err(|e| e.to_string())
    })();
    json_result(result)
}

/// Verify a pure CNSA 2.0 Level 5 FIPS 204 ML-DSA-87 signed state proof completely offline.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_signed_state_proof_mldsa87(
    signed_json: *const c_char,
    mldsa87_public_key_hex: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let raw = cstr_to_string(signed_json).ok_or("Missing signed state proof JSON")?;
        let pk_hex =
            cstr_to_string(mldsa87_public_key_hex).ok_or("Missing mldsa87_public_key_hex")?;
        let signed = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid signed state proof JSON: {e}"))?;
        stateset_embedded::KernelAudit::verify_signed_state_proof_mldsa87_hex(&signed, &pk_hex)
            .map_err(|e| e.to_string())
    })();
    json_result(result)
}

/// Verify an M-of-N Ed25519 quorum state proof completely offline.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_quorum_state_proof(
    quorum_json: *const c_char,
    trusted_keys_json: *const c_char,
    required_threshold: usize,
) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let raw = cstr_to_string(quorum_json).ok_or("Missing quorum state proof JSON")?;
        let keys_raw = cstr_to_string(trusted_keys_json).ok_or("Missing trusted keys JSON")?;
        let quorum = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid quorum state proof JSON: {e}"))?;
        let trusted_keys: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&keys_raw)
                .map_err(|e| format!("Invalid trusted keys JSON: {e}"))?;
        stateset_embedded::KernelAudit::verify_quorum_state_proof_hex(
            &quorum,
            &trusted_keys,
            required_threshold,
        )
        .map_err(|e| e.to_string())
    })();
    json_result(result)
}

/// Export a pure CNSA 2.0 Level 5 `mldsa87-sha384` signed state proof envelope as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_export_signed_state_proof_mldsa87_sha384(
    handle: *mut CommerceHandle,
    signer_id: *const c_char,
    mldsa87_seed_hex: *const c_char,
    store_id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let signer = cstr_to_string(signer_id).ok_or("Missing signer_id")?;
        let seed_hex = cstr_to_string(mldsa87_seed_hex).ok_or("Missing mldsa87_seed_hex")?;
        let store = cstr_to_opt_string(store_id).filter(|s| !s.trim().is_empty());
        use_handle(handle, |commerce| {
            let (public_key_hex, signed_state_proof) = commerce
                .export_signed_state_proof_mldsa87_sha384_hex(store.as_deref(), signer, &seed_hex)
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_state_proof": signed_state_proof,
            }))
        })
    })();
    json_result(result)
}

/// Export a hybrid CNSA 2.0 Level 5 `ed25519+mldsa87-sha384` signed state proof envelope as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_export_signed_state_proof_hybrid_sha384(
    handle: *mut CommerceHandle,
    signer_id: *const c_char,
    ed25519_seed_hex: *const c_char,
    mldsa87_seed_hex: *const c_char,
    store_id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let signer = cstr_to_string(signer_id).ok_or("Missing signer_id")?;
        let ed_hex = cstr_to_string(ed25519_seed_hex).ok_or("Missing ed25519_seed_hex")?;
        let pq_hex = cstr_to_string(mldsa87_seed_hex).ok_or("Missing mldsa87_seed_hex")?;
        let store = cstr_to_opt_string(store_id).filter(|s| !s.trim().is_empty());
        use_handle(handle, |commerce| {
            let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof) = commerce
                .export_signed_state_proof_hybrid_sha384_hex(
                    store.as_deref(),
                    signer,
                    &ed_hex,
                    &pq_hex,
                )
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "ed25519_public_key_hex": ed25519_public_key_hex,
                "mldsa87_public_key_hex": mldsa87_public_key_hex,
                "signed_state_proof": signed_state_proof,
            }))
        })
    })();
    json_result(result)
}

/// Verify a pure `ML-DSA-87` signed state proof offline under an explicit security policy.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_signed_state_proof_mldsa87_with_policy(
    signed_json: *const c_char,
    mldsa87_public_key_hex: *const c_char,
    policy: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let raw = cstr_to_string(signed_json).ok_or("Missing signed state proof JSON")?;
        let pk_hex =
            cstr_to_string(mldsa87_public_key_hex).ok_or("Missing mldsa87_public_key_hex")?;
        let pol_raw = cstr_to_string(policy).ok_or("Missing security policy")?;
        let signed = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid signed state proof JSON: {e}"))?;
        let parsed_policy: stateset_embedded::StateProofSecurityPolicy =
            pol_raw.parse().map_err(|e| format!("Invalid security policy: {e}"))?;
        stateset_embedded::KernelAudit::verify_signed_state_proof_mldsa87_hex_with_policy(
            &signed,
            &pk_hex,
            parsed_policy,
        )
        .map_err(|e| e.to_string())
    })();
    json_result(result)
}

/// Verify a hybrid `ed25519+mldsa87(-sha384)` signed state proof offline under an explicit policy.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_signed_state_proof_hybrid_with_policy(
    signed_json: *const c_char,
    ed25519_public_key_hex: *const c_char,
    mldsa87_public_key_hex: *const c_char,
    policy: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let raw = cstr_to_string(signed_json).ok_or("Missing signed state proof JSON")?;
        let ed_hex =
            cstr_to_string(ed25519_public_key_hex).ok_or("Missing ed25519_public_key_hex")?;
        let pq_hex =
            cstr_to_string(mldsa87_public_key_hex).ok_or("Missing mldsa87_public_key_hex")?;
        let pol_raw = cstr_to_string(policy).ok_or("Missing security policy")?;
        let signed = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid signed state proof JSON: {e}"))?;
        let parsed_policy: stateset_embedded::StateProofSecurityPolicy =
            pol_raw.parse().map_err(|e| format!("Invalid security policy: {e}"))?;
        stateset_embedded::KernelAudit::verify_signed_state_proof_hybrid_hex_with_policy(
            &signed,
            &ed_hex,
            &pq_hex,
            parsed_policy,
        )
        .map_err(|e| e.to_string())
    })();
    json_result(result)
}

/// Verify an algorithm-agile `M-of-N` quorum state proof (`Ed25519`, `ML-DSA-87`, or hybrid)
/// offline under an explicit security policy.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_quorum_state_proof_with_policy(
    quorum_json: *const c_char,
    trusted_pqc_keys_json: *const c_char,
    required_threshold: usize,
    policy: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let raw = cstr_to_string(quorum_json).ok_or("Missing quorum state proof JSON")?;
        let keys_raw =
            cstr_to_string(trusted_pqc_keys_json).ok_or("Missing trusted_pqc_keys JSON")?;
        let pol_raw = cstr_to_string(policy).ok_or("Missing security policy")?;
        let quorum = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid quorum state proof JSON: {e}"))?;
        let trusted_keys: std::collections::BTreeMap<String, stateset_embedded::QuorumTrustedKey> =
            serde_json::from_str(&keys_raw)
                .map_err(|e| format!("Invalid trusted_pqc_keys JSON: {e}"))?;
        let parsed_policy: stateset_embedded::StateProofSecurityPolicy =
            pol_raw.parse().map_err(|e| format!("Invalid security policy: {e}"))?;
        stateset_embedded::KernelAudit::verify_quorum_state_proof_with_policy(
            &quorum,
            &trusted_keys,
            required_threshold,
            parsed_policy,
        )
        .map_err(|e| e.to_string())
    })();
    json_result(result)
}

/// Mint a kernel audit checkpoint signed with an Ed25519 64-char hex seed.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_signed_checkpoint_ed25519_hex(
    handle: *mut CommerceHandle,
    signer_id: *const c_char,
    key_id: *const c_char,
    ed25519_seed_hex: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let signer = cstr_to_string(signer_id).ok_or("Missing signer_id")?;
        let kid = cstr_to_string(key_id).ok_or("Missing key_id")?;
        let seed_hex = cstr_to_string(ed25519_seed_hex).ok_or("Missing ed25519_seed_hex")?;
        use_handle(handle, |commerce| {
            let (public_key_hex, signed_checkpoint) = commerce
                .kernel_audit()
                .map_err(|e| e.to_string())?
                .signed_checkpoint_ed25519_hex(signer, kid, &seed_hex)
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_checkpoint": signed_checkpoint,
            }))
        })
    })();
    json_result(result)
}

/// Mint a kernel audit checkpoint signed with pure CNSA 2.0 Level 5 `mldsa87-sha384`.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_signed_checkpoint_mldsa87_sha384(
    handle: *mut CommerceHandle,
    signer_id: *const c_char,
    key_id: *const c_char,
    mldsa87_seed_hex: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let signer = cstr_to_string(signer_id).ok_or("Missing signer_id")?;
        let kid = cstr_to_string(key_id).ok_or("Missing key_id")?;
        let seed_hex = cstr_to_string(mldsa87_seed_hex).ok_or("Missing mldsa87_seed_hex")?;
        use_handle(handle, |commerce| {
            let (public_key_hex, signed_checkpoint) = commerce
                .kernel_audit()
                .map_err(|e| e.to_string())?
                .signed_checkpoint_mldsa87_sha384_hex(signer, kid, &seed_hex)
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "public_key_hex": public_key_hex,
                "signed_checkpoint": signed_checkpoint,
            }))
        })
    })();
    json_result(result)
}

/// Mint a kernel audit checkpoint signed with hybrid `ed25519+mldsa87-sha384`.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_signed_checkpoint_hybrid_sha384(
    handle: *mut CommerceHandle,
    signer_id: *const c_char,
    key_id: *const c_char,
    ed25519_seed_hex: *const c_char,
    mldsa87_seed_hex: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let signer = cstr_to_string(signer_id).ok_or("Missing signer_id")?;
        let kid = cstr_to_string(key_id).ok_or("Missing key_id")?;
        let ed_hex = cstr_to_string(ed25519_seed_hex).ok_or("Missing ed25519_seed_hex")?;
        let pq_hex = cstr_to_string(mldsa87_seed_hex).ok_or("Missing mldsa87_seed_hex")?;
        use_handle(handle, |commerce| {
            let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_checkpoint) = commerce
                .kernel_audit()
                .map_err(|e| e.to_string())?
                .signed_checkpoint_hybrid_sha384_hex(signer, kid, &ed_hex, &pq_hex)
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "ed25519_public_key_hex": ed25519_public_key_hex,
                "mldsa87_public_key_hex": mldsa87_public_key_hex,
                "signed_checkpoint": signed_checkpoint,
            }))
        })
    })();
    json_result(result)
}

/// Verify a signed checkpoint JSON against a `PqcCheckpointKeyRegistry` JSON under an explicit policy.
/// Returns `1` if valid, `0` if invalid, `-1` on parse/validation error (inspect `stateset_last_error`).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_signed_checkpoint_pqc(
    signed_checkpoint_json: *const c_char,
    registry_json: *const c_char,
    required_signer: *const c_char,
    policy: *const c_char,
    verify_at: *const c_char,
) -> i32 {
    let result = (|| -> Result<bool, String> {
        let signed =
            cstr_to_string(signed_checkpoint_json).ok_or("Missing signed_checkpoint_json")?;
        let registry = cstr_to_string(registry_json).ok_or("Missing registry_json")?;
        let signer = cstr_to_string(required_signer).ok_or("Missing required_signer")?;
        let pol_raw = cstr_to_string(policy).ok_or("Missing security policy")?;
        let parsed_policy: stateset_embedded::StateProofSecurityPolicy =
            pol_raw.parse().map_err(|e| format!("Invalid security policy: {e}"))?;
        let at = cstr_to_opt_string(verify_at)
            .filter(|s| !s.trim().is_empty())
            .map(|raw| {
                chrono::DateTime::parse_from_rfc3339(&raw)
                    .map(|dt| dt.with_timezone(&chrono::Utc))
                    .map_err(|e| format!("Invalid verify_at RFC 3339 timestamp: {e}"))
            })
            .transpose()?;
        stateset_embedded::KernelAudit::verify_signed_checkpoint_pqc_json(
            &signed,
            &registry,
            &signer,
            parsed_policy,
            at,
        )
        .map_err(|e| e.to_string())
    })();
    match result {
        Ok(true) => {
            clear_last_error();
            1
        }
        Ok(false) => {
            clear_last_error();
            0
        }
        Err(error) => {
            set_last_error(error);
            -1
        }
    }
}

/// Verify a dual-family PQ hard-finality checkpoint (`VES_PQ_FINALITY_SHA384_V1`)
/// JSON against a `PqFinalityPolicy` JSON completely offline.
/// Returns a newly allocated JSON verdict string (free with `stateset_free_string`), or null on error.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_verify_pq_finality_checkpoint(
    checkpoint_json: *const c_char,
    policy_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<String, String> {
        let cp = cstr_to_string(checkpoint_json).ok_or("Missing checkpoint_json")?;
        let pol = cstr_to_string(policy_json).ok_or("Missing policy_json")?;
        let report = stateset_embedded::KernelAudit::verify_pq_finality_checkpoint_json(&cp, &pol)
            .map_err(|e| e.to_string())?;
        serde_json::to_string(&report)
            .map_err(|e| format!("Failed to serialize PQ finality verdict: {e}"))
    })();
    match result {
        Ok(json) => {
            clear_last_error();
            string_to_cstr(json)
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

/// Verify and durably anchor a dual-family PQ hard-finality checkpoint into the store DB.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_anchor_pq_finality_checkpoint(
    handle: *mut CommerceHandle,
    checkpoint_json: *const c_char,
    policy_json: *const c_char,
    expected_checkpoint_sha384: *const c_char,
    strict_cnsa2: c_int,
) -> *mut c_char {
    let result = (|| -> Result<String, String> {
        let cp = cstr_to_string(checkpoint_json).ok_or("Missing checkpoint_json")?;
        let pol = cstr_to_string(policy_json).ok_or("Missing policy_json")?;
        let expected = cstr_to_string(expected_checkpoint_sha384);
        use_handle(handle, |commerce| {
            let audit = commerce.kernel_audit().map_err(|e| e.to_string())?;
            let out = audit
                .anchor_pq_finality_checkpoint_json(
                    &cp,
                    &pol,
                    expected.as_deref(),
                    strict_cnsa2 != 0,
                )
                .map_err(|e| e.to_string())?;
            serde_json::to_string(&out).map_err(|e| e.to_string())
        })
    })();
    match result {
        Ok(json) => {
            clear_last_error();
            string_to_cstr(json)
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

/// List durably anchored dual-family PQ hard-finality checkpoints ordered by ascending epoch.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_list_pq_finality_checkpoints(
    handle: *mut CommerceHandle,
    limit: c_int,
) -> *mut c_char {
    let opt_limit = if limit > 0 { u32::try_from(limit).ok() } else { None };
    let result = use_handle(handle, |commerce| {
        let audit = commerce.kernel_audit().map_err(|e| e.to_string())?;
        let list = audit.list_pq_finality_checkpoints_json(opt_limit).map_err(|e| e.to_string())?;
        serde_json::to_string(&list).map_err(|e| e.to_string())
    });
    match result {
        Ok(json) => {
            clear_last_error();
            string_to_cstr(json)
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

/// Generate a CNSA 2.0 Level 5 FIPS 203 `ML-KEM-1024` recipient keypair as JSON.
/// Returns a newly allocated JSON string (free with `stateset_free_string`), or null on error.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_generate_mlkem1024_keypair(kid: u32) -> *mut c_char {
    let result = stateset_embedded::KernelAudit::generate_mlkem1024_keypair_json(kid)
        .map_err(|e| e.to_string())
        .and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string()));
    match result {
        Ok(json) => {
            clear_last_error();
            string_to_cstr(json)
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

/// Encrypt a JSON payload using CNSA 2.0 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM`.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_encrypt_payload_cnsa2(
    payload_json: *const c_char,
    aad_params_json: *const c_char,
    recipients_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<String, String> {
        let payload = cstr_to_string(payload_json).ok_or("Missing payload_json")?;
        let aad = cstr_to_string(aad_params_json).ok_or("Missing aad_params_json")?;
        let recipients = cstr_to_string(recipients_json).ok_or("Missing recipients_json")?;
        let enc =
            stateset_embedded::KernelAudit::encrypt_payload_cnsa2_json(&payload, &aad, &recipients)
                .map_err(|e| e.to_string())?;
        serde_json::to_string(&enc).map_err(|e| e.to_string())
    })();
    match result {
        Ok(json) => {
            clear_last_error();
            string_to_cstr(json)
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

/// Decrypt a CNSA 2.0 `ML-KEM-1024 + HKDF-SHA384 + AES-256-GCM` encrypted payload JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_kernel_audit_decrypt_payload_cnsa2(
    payload_encrypted_json: *const c_char,
    aad_hex: *const c_char,
    recipient_kid: u32,
    pq_seed_hex: *const c_char,
    expected_plain_hash_hex: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<String, String> {
        let enc = cstr_to_string(payload_encrypted_json).ok_or("Missing payload_encrypted_json")?;
        let aad = cstr_to_string(aad_hex).ok_or("Missing aad_hex")?;
        let seed = cstr_to_string(pq_seed_hex).ok_or("Missing pq_seed_hex")?;
        let plain_hash =
            cstr_to_string(expected_plain_hash_hex).ok_or("Missing expected_plain_hash_hex")?;
        let plain = stateset_embedded::KernelAudit::decrypt_payload_cnsa2_json(
            &enc,
            &aad,
            recipient_kid,
            &seed,
            &plain_hash,
        )
        .map_err(|e| e.to_string())?;
        serde_json::to_string(&plain).map_err(|e| e.to_string())
    })();
    match result {
        Ok(json) => {
            clear_last_error();
            string_to_cstr(json)
        }
        Err(error) => {
            set_last_error(error);
            ptr::null_mut()
        }
    }
}

// =============================================================================
// Autonomous Economic Agent Runtime
// =============================================================================

fn parse_agent_and_authority(
    agent_json: *const c_char,
    authority_json: *const c_char,
) -> Result<(stateset_core::EconomicAgent, stateset_core::EconomicAuthority), String> {
    let agent_raw = cstr_to_string(agent_json).ok_or("Missing economic agent JSON")?;
    let auth_raw = cstr_to_string(authority_json).ok_or("Missing economic authority JSON")?;
    let agent: stateset_core::EconomicAgent = serde_json::from_str(&agent_raw)
        .map_err(|e| format!("Invalid economic agent JSON: {e}"))?;
    let authority: stateset_core::EconomicAuthority = serde_json::from_str(&auth_raw)
        .map_err(|e| format!("Invalid economic authority JSON: {e}"))?;
    Ok((agent, authority))
}

/// Validate an economic agent identity and operator-owned authority against the
/// commerce engine. Returns 0 on success, -1 on error (call `stateset_last_error`).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_agent_validate(
    handle: *mut CommerceHandle,
    agent_json: *const c_char,
    authority_json: *const c_char,
) -> c_int {
    let result = (|| -> Result<(), String> {
        let (agent, authority) = parse_agent_and_authority(agent_json, authority_json)?;
        use_handle(handle, |commerce| {
            let _runtime = commerce
                .agent(agent, &authority)
                .map_err(|e| format!("Invalid economic agent or authority: {e}"))?;
            Ok(())
        })
    })();
    match result {
        Ok(()) => {
            clear_last_error();
            0
        }
        Err(error) => {
            set_last_error(error);
            -1
        }
    }
}

/// Return the validated canonical identity JSON for a bound economic agent runtime.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_agent_identity(
    handle: *mut CommerceHandle,
    agent_json: *const c_char,
    authority_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::EconomicAgent, String> {
        let (agent, authority) = parse_agent_and_authority(agent_json, authority_json)?;
        use_handle(handle, |commerce| {
            let runtime = commerce
                .agent(agent, &authority)
                .map_err(|e| format!("Failed to initialize agent runtime: {e}"))?;
            Ok(runtime.identity().clone())
        })
    })();
    json_result(result)
}

/// Preview one canonical economic intent through the governed kernel without mutating state.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_agent_preview_intent(
    handle: *mut CommerceHandle,
    agent_json: *const c_char,
    authority_json: *const c_char,
    intent_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let (agent, authority) = parse_agent_and_authority(agent_json, authority_json)?;
        let intent_raw = cstr_to_string(intent_json).ok_or("Missing economic intent JSON")?;
        let intent: stateset_core::EconomicIntent = serde_json::from_str(&intent_raw)
            .map_err(|e| format!("Invalid economic intent JSON: {e}"))?;
        use_handle(handle, |commerce| {
            let runtime = commerce
                .agent(agent, &authority)
                .map_err(|e| format!("Failed to initialize agent runtime: {e}"))?;
            runtime
                .preview_intent(&intent)
                .map_err(|e| format!("Economic intent preview failed: {e}"))
        })
    })();
    json_result(result)
}

/// Apply one canonical economic intent through the governed kernel, returning durable receipt JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_agent_apply_intent(
    handle: *mut CommerceHandle,
    agent_json: *const c_char,
    authority_json: *const c_char,
    intent_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<serde_json::Value, String> {
        let (agent, authority) = parse_agent_and_authority(agent_json, authority_json)?;
        let intent_raw = cstr_to_string(intent_json).ok_or("Missing economic intent JSON")?;
        let intent: stateset_core::EconomicIntent = serde_json::from_str(&intent_raw)
            .map_err(|e| format!("Invalid economic intent JSON: {e}"))?;
        use_handle(handle, |commerce| {
            let runtime = commerce
                .agent(agent, &authority)
                .map_err(|e| format!("Failed to initialize agent runtime: {e}"))?;
            runtime.apply_intent(&intent).map_err(|e| format!("Economic intent apply failed: {e}"))
        })
    })();
    json_result(result)
}

// =============================================================================
// Kernel Approvals & Durable Transactional Outbox Operator APIs
// =============================================================================

/// Create a pending approval request from `CreateApprovalRequest` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_approvals_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::ApprovalRequest, String> {
        let raw = cstr_to_string(input_json).ok_or("Missing approval request JSON")?;
        let input: stateset_core::CreateApprovalRequest = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid CreateApprovalRequest JSON: {e}"))?;
        use_handle(handle, |commerce| {
            commerce.approvals().create(&input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Fetch one approval request by UUID (returns JSON `null` when absent).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_approvals_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Option<stateset_core::ApprovalRequest>, String> {
        let id_str = cstr_to_string(id).ok_or("Missing approval id")?;
        let uuid: uuid::Uuid = id_str.parse().map_err(|_| "Invalid approval UUID".to_string())?;
        use_handle(handle, |commerce| commerce.approvals().get(uuid).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

/// Fetch one approval request by command idempotency key (returns JSON `null` when absent).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_approvals_get_by_idempotency_key(
    handle: *mut CommerceHandle,
    idempotency_key: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Option<stateset_core::ApprovalRequest>, String> {
        let key = cstr_to_string(idempotency_key).ok_or("Missing idempotency key")?;
        use_handle(handle, |commerce| {
            commerce.approvals().get_by_idempotency_key(&key).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// List approval requests matching optional `ApprovalFilter` JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_approvals_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Vec<stateset_core::ApprovalRequest>, String> {
        let filter: stateset_core::ApprovalFilter = match cstr_to_string(filter_json) {
            Some(raw) if !raw.trim().is_empty() => serde_json::from_str(&raw)
                .map_err(|e| format!("Invalid ApprovalFilter JSON: {e}"))?,
            _ => stateset_core::ApprovalFilter::default(),
        };
        use_handle(handle, |commerce| commerce.approvals().list(&filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

/// Approve a pending, unexpired request (rejects self-approval fail-closed).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_approvals_approve(
    handle: *mut CommerceHandle,
    id: *const c_char,
    decision_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::ApprovalRequest, String> {
        let id_str = cstr_to_string(id).ok_or("Missing approval id")?;
        let uuid: uuid::Uuid = id_str.parse().map_err(|_| "Invalid approval UUID".to_string())?;
        let raw = cstr_to_string(decision_json).ok_or("Missing decision JSON")?;
        let decision: stateset_core::ApprovalDecisionInput = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid ApprovalDecisionInput JSON: {e}"))?;
        use_handle(handle, |commerce| {
            commerce.approvals().approve(uuid, &decision).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Deny a pending, unexpired request (rejects self-denial fail-closed).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_approvals_deny(
    handle: *mut CommerceHandle,
    id: *const c_char,
    decision_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::ApprovalRequest, String> {
        let id_str = cstr_to_string(id).ok_or("Missing approval id")?;
        let uuid: uuid::Uuid = id_str.parse().map_err(|_| "Invalid approval UUID".to_string())?;
        let raw = cstr_to_string(decision_json).ok_or("Missing decision JSON")?;
        let decision: stateset_core::ApprovalDecisionInput = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid ApprovalDecisionInput JSON: {e}"))?;
        use_handle(handle, |commerce| {
            commerce.approvals().deny(uuid, &decision).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Expire pending approval requests whose `expires_at <= now` (RFC 3339 or empty for UTC now).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_approvals_expire_stale(
    handle: *mut CommerceHandle,
    now_rfc3339: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<u64, String> {
        let now = match cstr_to_string(now_rfc3339) {
            Some(raw) if !raw.trim().is_empty() => chrono::DateTime::parse_from_rfc3339(&raw)
                .map(|dt| dt.with_timezone(&chrono::Utc))
                .map_err(|e| format!("Invalid RFC3339 timestamp: {e}"))?,
            _ => chrono::Utc::now(),
        };
        use_handle(handle, |commerce| {
            commerce.approvals().expire_stale(now).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Mint `ApprovalEvidence` JSON for an approved, unexpired request.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_approvals_evidence_for(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<stateset_core::ApprovalEvidence, String> {
        let id_str = cstr_to_string(id).ok_or("Missing approval id")?;
        let uuid: uuid::Uuid = id_str.parse().map_err(|_| "Invalid approval UUID".to_string())?;
        use_handle(handle, |commerce| {
            commerce.approvals().evidence_for(uuid).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Return unpublished, deliverable outbox events as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_outbox_pending(handle: *mut CommerceHandle, limit: u32) -> *mut c_char {
    let effective_limit = if limit == 0 { 50 } else { limit };
    let result = use_handle(handle, |commerce| {
        commerce.outbox().pending(effective_limit).map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Atomically claim deliverable outbox events with a lease owned by an opaque token.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_outbox_claim_pending(
    handle: *mut CommerceHandle,
    worker_id: *const c_char,
    limit: u32,
    lease_seconds: u32,
) -> *mut c_char {
    let result = (|| -> Result<_, String> {
        let worker = cstr_to_string(worker_id).ok_or("Missing worker_id")?;
        let effective_limit = if limit == 0 { 50 } else { limit };
        let effective_lease = if lease_seconds == 0 { 60 } else { lease_seconds };
        use_handle(handle, |commerce| {
            commerce
                .outbox()
                .claim_pending(&worker, effective_limit, effective_lease)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Acknowledge a leased outbox event using its opaque `lease_owner` token.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_outbox_mark_published_by(
    handle: *mut CommerceHandle,
    id: *const c_char,
    lease_token: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<bool, String> {
        let id_str = cstr_to_string(id).ok_or("Missing outbox event id")?;
        let uuid: uuid::Uuid =
            id_str.parse().map_err(|_| "Invalid outbox event UUID".to_string())?;
        let token = cstr_to_string(lease_token).ok_or("Missing lease_token")?;
        use_handle(handle, |commerce| {
            commerce.outbox().mark_published_by(uuid, &token).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Release a failed lease, schedule a retry, or dead-letter after `max_attempts`.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_outbox_record_failure_by(
    handle: *mut CommerceHandle,
    id: *const c_char,
    lease_token: *const c_char,
    error_message: *const c_char,
    retry_after_seconds: u32,
    max_attempts: u32,
) -> *mut c_char {
    let result = (|| -> Result<bool, String> {
        let id_str = cstr_to_string(id).ok_or("Missing outbox event id")?;
        let uuid: uuid::Uuid =
            id_str.parse().map_err(|_| "Invalid outbox event UUID".to_string())?;
        let token = cstr_to_string(lease_token).ok_or("Missing lease_token")?;
        let err_msg = cstr_to_string(error_message).unwrap_or_default();
        use_handle(handle, |commerce| {
            commerce
                .outbox()
                .record_failure_by(uuid, &token, &err_msg, retry_after_seconds, max_attempts)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Inspect dead-lettered outbox events as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_outbox_dead_letters(
    handle: *mut CommerceHandle,
    limit: u32,
) -> *mut c_char {
    let effective_limit = if limit == 0 { 50 } else { limit };
    let result = use_handle(handle, |commerce| {
        commerce.outbox().dead_letters(effective_limit).map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Return a dead-lettered outbox event to the ready queue.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_outbox_redrive_dead_letter(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reset_attempts: c_int,
) -> *mut c_char {
    let result = (|| -> Result<bool, String> {
        let id_str = cstr_to_string(id).ok_or("Missing outbox event id")?;
        let uuid: uuid::Uuid =
            id_str.parse().map_err(|_| "Invalid outbox event UUID".to_string())?;
        use_handle(handle, |commerce| {
            commerce
                .outbox()
                .redrive_dead_letter(uuid, reset_attempts != 0)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

/// Return live delivery health counts (`ready`, `leased`, `delayed`, `dead_lettered`, `published`).
#[unsafe(no_mangle)]
pub extern "C" fn stateset_outbox_delivery_health(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.outbox().delivery_health().map_err(|e| e.to_string())
    });
    json_result(result)
}

/// Acknowledge an unleased, never-scheduled outbox event. Returns 0 on success, -1 on error.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_outbox_mark_published(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| -> Result<(), String> {
        let id_str = cstr_to_string(id).ok_or("Missing outbox event id")?;
        let uuid: uuid::Uuid =
            id_str.parse().map_err(|_| "Invalid outbox event UUID".to_string())?;
        use_handle(handle, |commerce| {
            commerce.outbox().mark_published(uuid).map_err(|e| e.to_string())
        })
    })();
    match result {
        Ok(()) => {
            clear_last_error();
            0
        }
        Err(error) => {
            set_last_error(error);
            -1
        }
    }
}

/// Record a failure on an unleased, never-scheduled outbox event. Returns 0 on success, -1 on error.
#[unsafe(no_mangle)]
pub extern "C" fn stateset_outbox_record_failure(
    handle: *mut CommerceHandle,
    id: *const c_char,
    error_message: *const c_char,
) -> c_int {
    let result = (|| -> Result<(), String> {
        let id_str = cstr_to_string(id).ok_or("Missing outbox event id")?;
        let uuid: uuid::Uuid =
            id_str.parse().map_err(|_| "Invalid outbox event UUID".to_string())?;
        let err_msg = cstr_to_string(error_message).unwrap_or_default();
        use_handle(handle, |commerce| {
            commerce.outbox().record_failure(uuid, &err_msg).map_err(|e| e.to_string())
        })
    })();
    match result {
        Ok(()) => {
            clear_last_error();
            0
        }
        Err(error) => {
            set_last_error(error);
            -1
        }
    }
}

#[cfg(test)]
mod cnsa2_ffi_tests {
    use super::*;
    use std::ffi::{CStr, CString};

    fn take_json(ptr: *mut c_char) -> serde_json::Value {
        assert!(!ptr.is_null(), "expected non-null FFI JSON pointer");
        let s = unsafe { CStr::from_ptr(ptr) }.to_str().expect("utf8").to_owned();
        crate::stateset_free_string(ptr);
        serde_json::from_str(&s).expect("valid JSON")
    }

    #[test]
    fn go_ffi_verifies_golden_pq_quorum_and_full_sha384_proofs_and_checkpoints() {
        let raw = include_str!("../../test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json");
        let vec: serde_json::Value = serde_json::from_str(raw).expect("parse golden pq quorum");
        let q = CString::new(vec["quorum_state_proof"].to_string()).unwrap();
        let k = CString::new(vec["trusted_pqc_keys"].to_string()).unwrap();
        let pol = CString::new("cnsa2_strict").unwrap();

        let ok = take_json(stateset_kernel_audit_verify_quorum_state_proof_with_policy(
            q.as_ptr(),
            k.as_ptr(),
            2,
            pol.as_ptr(),
        ));
        assert_eq!(ok["valid"], true, "golden pq quorum failed: {ok}");

        let short = take_json(stateset_kernel_audit_verify_quorum_state_proof_with_policy(
            q.as_ptr(),
            k.as_ptr(),
            3,
            pol.as_ptr(),
        ));
        assert_eq!(short["valid"], false);

        // Live SQLite export of full 48-byte SHA-384 ML-DSA-87 + Hybrid state proofs & checkpoints
        let db = CString::new(":memory:").unwrap();
        let handle = crate::stateset_new(db.as_ptr());
        assert!(!handle.is_null());
        let signer = CString::new("go:cnsa2-node").unwrap();
        let pq_seed = CString::new("55".repeat(32)).unwrap();
        let ed_seed = CString::new("77".repeat(32)).unwrap();
        let store = CString::new("store:go-cnsa2").unwrap();

        let pq_env = take_json(stateset_kernel_audit_export_signed_state_proof_mldsa87_sha384(
            handle,
            signer.as_ptr(),
            pq_seed.as_ptr(),
            store.as_ptr(),
        ));
        assert_eq!(pq_env["signed_state_proof"]["signature_algorithm"], "mldsa87-sha384");
        let pq_signed = CString::new(pq_env["signed_state_proof"].to_string()).unwrap();
        let pq_pk = CString::new(pq_env["public_key_hex"].as_str().unwrap()).unwrap();
        let pq_ok = take_json(stateset_kernel_audit_verify_signed_state_proof_mldsa87_with_policy(
            pq_signed.as_ptr(),
            pq_pk.as_ptr(),
            pol.as_ptr(),
        ));
        assert_eq!(pq_ok["valid"], true);

        let hyb_env = take_json(stateset_kernel_audit_export_signed_state_proof_hybrid_sha384(
            handle,
            signer.as_ptr(),
            ed_seed.as_ptr(),
            pq_seed.as_ptr(),
            store.as_ptr(),
        ));
        assert_eq!(hyb_env["signed_state_proof"]["signature_algorithm"], "ed25519+mldsa87-sha384");
        let hyb_signed = CString::new(hyb_env["signed_state_proof"].to_string()).unwrap();
        let ed_pk = CString::new(hyb_env["ed25519_public_key_hex"].as_str().unwrap()).unwrap();
        let hyb_pq_pk = CString::new(hyb_env["mldsa87_public_key_hex"].as_str().unwrap()).unwrap();
        let hyb_ok = take_json(stateset_kernel_audit_verify_signed_state_proof_hybrid_with_policy(
            hyb_signed.as_ptr(),
            ed_pk.as_ptr(),
            hyb_pq_pk.as_ptr(),
            pol.as_ptr(),
        ));
        assert_eq!(hyb_ok["valid"], true);

        let kid = CString::new("go-pq-k1").unwrap();
        let cp_env = take_json(stateset_kernel_audit_signed_checkpoint_mldsa87_sha384(
            handle,
            signer.as_ptr(),
            kid.as_ptr(),
            pq_seed.as_ptr(),
        ));
        assert_eq!(cp_env["signed_checkpoint"]["algorithm"], "mldsa87-sha384");
        let now = chrono::Utc::now();
        let reg = CString::new(
            serde_json::json!({
                "version": "2.0",
                "keys": {
                    "go-pq-k1": {
                        "signer_id": "go:cnsa2-node",
                        "algorithm": "mldsa87",
                        "mldsa87_public_key_hex": cp_env["public_key_hex"],
                        "valid_from": (now - chrono::Duration::hours(1)).to_rfc3339(),
                        "valid_until": (now + chrono::Duration::hours(1)).to_rfc3339(),
                        "revoked": false
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        let cp_json = CString::new(cp_env["signed_checkpoint"].to_string()).unwrap();
        assert_eq!(
            stateset_kernel_audit_verify_signed_checkpoint_pqc(
                cp_json.as_ptr(),
                reg.as_ptr(),
                signer.as_ptr(),
                pol.as_ptr(),
                std::ptr::null(),
            ),
            1
        );

        let pq_vec: serde_json::Value = serde_json::from_str(include_str!(
            "../../test-vectors/pq-finality-dual-family-v1.json"
        ))
        .unwrap();
        let fin_cp = CString::new(pq_vec["checkpoint"].to_string()).unwrap();
        let fin_pol = CString::new(pq_vec["policy"].to_string()).unwrap();
        let fin_res = take_json(stateset_kernel_audit_verify_pq_finality_checkpoint(
            fin_cp.as_ptr(),
            fin_pol.as_ptr(),
        ));
        assert_eq!(fin_res["finalized"], true);
        assert_eq!(fin_res["checkpoint_sha384"], pq_vec["expected_checkpoint_sha384"]);
        assert_eq!(
            fin_res["verified_families"],
            serde_json::json!(["hash-based", "module-lattice"])
        );

        let fin_exp = CString::new(pq_vec["expected_checkpoint_sha384"].as_str().unwrap()).unwrap();
        let anchored = take_json(stateset_kernel_audit_anchor_pq_finality_checkpoint(
            handle,
            fin_cp.as_ptr(),
            fin_pol.as_ptr(),
            fin_exp.as_ptr(),
            1,
        ));
        assert_eq!(anchored["anchored"], true);
        assert_eq!(anchored["idempotent_replay"], false);
        let listed = take_json(stateset_kernel_audit_list_pq_finality_checkpoints(handle, 10));
        assert_eq!(listed["finalized_epoch"], 1);
        assert_eq!(listed["finalized_sequence"], 100);

        let kem_vec: serde_json::Value = serde_json::from_str(include_str!(
            "../../test-vectors/cnsa2-mlkem1024-payload-v1.json"
        ))
        .unwrap();
        let kem_enc_c = CString::new(kem_vec["payload_encrypted"].to_string()).unwrap();
        let kem_aad_c =
            CString::new(kem_vec["expected_payload_aad_hex"].as_str().unwrap()).unwrap();
        let kem_seed_c =
            CString::new(kem_vec["recipient"]["pq_seed_hex"].as_str().unwrap()).unwrap();
        let kem_ph_c =
            CString::new(kem_vec["expected_payload_plain_hash_hex"].as_str().unwrap()).unwrap();
        let kem_dec = take_json(stateset_kernel_audit_decrypt_payload_cnsa2(
            kem_enc_c.as_ptr(),
            kem_aad_c.as_ptr(),
            u32::try_from(kem_vec["recipient"]["kid"].as_u64().unwrap()).unwrap(),
            kem_seed_c.as_ptr(),
            kem_ph_c.as_ptr(),
        ));
        assert_eq!(kem_dec, kem_vec["plaintext_payload"]);

        let fresh_kp = take_json(stateset_kernel_audit_generate_mlkem1024_keypair(23));
        assert_eq!(fresh_kp["algorithm"], "mlkem1024");
        let fresh_payload_c = CString::new(
            serde_json::json!({"order_id": "ORD-GO-1024", "total": "88.00"}).to_string(),
        )
        .unwrap();
        let fresh_aad_c = CString::new(kem_vec["aad_params"].to_string()).unwrap();
        let fresh_rec_c = CString::new(
            serde_json::json!([{
                "kid": 23,
                "algorithm": "mlkem1024",
                "pq_public_key_hex": fresh_kp["pq_public_key_hex"],
            }])
            .to_string(),
        )
        .unwrap();
        let fresh_enc = take_json(stateset_kernel_audit_encrypt_payload_cnsa2(
            fresh_payload_c.as_ptr(),
            fresh_aad_c.as_ptr(),
            fresh_rec_c.as_ptr(),
        ));
        assert_eq!(fresh_enc["profile"], "cnsa-2.0");
        let rt_enc_c = CString::new(fresh_enc["payload_encrypted"].to_string()).unwrap();
        let rt_aad_c = CString::new(fresh_enc["payload_aad_hex"].as_str().unwrap()).unwrap();
        let rt_seed_c = CString::new(fresh_kp["pq_seed_hex"].as_str().unwrap()).unwrap();
        let rt_ph_c = CString::new(fresh_enc["payload_plain_hash_hex"].as_str().unwrap()).unwrap();
        let rt_dec = take_json(stateset_kernel_audit_decrypt_payload_cnsa2(
            rt_enc_c.as_ptr(),
            rt_aad_c.as_ptr(),
            23,
            rt_seed_c.as_ptr(),
            rt_ph_c.as_ptr(),
        ));
        assert_eq!(rt_dec["order_id"], "ORD-GO-1024");

        crate::stateset_free(handle);
    }
}
