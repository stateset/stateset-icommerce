//! Public C API surface.
//!
//! All exported functions are `extern "C"`, prefixed with `stateset_`, and
//! documented with safety requirements. Each function:
//!
//! 1. Clears the thread-local error via `clear_last_error`.
//! 2. Validates input pointers.
//! 3. Delegates to a safe Rust helper.
//! 4. On failure, stores the error message and returns an error code.
//!
//! # Naming Convention
//!
//! ```text
//! stateset_{domain}_{verb}
//! ```
//!
//! e.g. `stateset_order_create`, `stateset_customer_get`.

use std::collections::HashMap;
use std::os::raw::c_char;
use std::sync::{Condvar, Mutex, OnceLock};

use stateset_embedded::Commerce;

use crate::error::{
    FfiErrorCode, FfiResult, catch_ffi_result, catch_ffi_void, clear_last_error,
    set_commerce_error, set_last_error,
};
use crate::strings::{c_string_to_rust, rust_to_c_string};
use crate::types::{FfiCustomer, FfiInventoryLevel, FfiOrder, FfiProduct, FfiUuid};

// ---------------------------------------------------------------------------
// Opaque engine handle
// ---------------------------------------------------------------------------

/// Opaque handle to a Commerce engine instance.
///
/// Created by [`stateset_init`] and destroyed by [`stateset_destroy`].
/// All domain operations require a valid handle.
///
/// The handle is an opaque token represented as a pointer-shaped value for C
/// ABI compatibility. Callers must never dereference it.
pub type CommerceHandle = *mut Commerce;

#[derive(Debug, Clone, Copy)]
struct HandleState {
    engine_ptr: usize,
    in_flight: usize,
    destroying: bool,
}

#[derive(Debug)]
struct HandleRegistry {
    active: HashMap<usize, HandleState>,
    next_handle_id: usize,
}

impl Default for HandleRegistry {
    fn default() -> Self {
        Self { active: HashMap::new(), next_handle_id: 1 }
    }
}

static HANDLE_REGISTRY: OnceLock<(Mutex<HandleRegistry>, Condvar)> = OnceLock::new();

fn handle_registry() -> &'static (Mutex<HandleRegistry>, Condvar) {
    HANDLE_REGISTRY.get_or_init(|| (Mutex::new(HandleRegistry::default()), Condvar::new()))
}

fn with_handle_registry<T>(f: impl FnOnce(&mut HandleRegistry) -> T) -> T {
    let (mutex, _) = handle_registry();
    let mut handles = match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    f(&mut handles)
}

const fn handle_id_to_token(id: usize) -> CommerceHandle {
    id as CommerceHandle
}

struct EngineLease {
    handle_id: usize,
    engine_ptr: usize,
}

impl EngineLease {
    #[allow(clippy::missing_const_for_fn)]
    #[allow(unsafe_code)]
    fn engine(&self) -> &Commerce {
        // SAFETY: The handle is registered and held by this lease until drop.
        unsafe { &*(self.engine_ptr as *const Commerce) }
    }
}

impl Drop for EngineLease {
    fn drop(&mut self) {
        let key = self.handle_id;
        let (mutex, cvar) = handle_registry();
        let mut handles = match mutex.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(state) = handles.active.get_mut(&key) {
            if state.in_flight > 0 {
                state.in_flight -= 1;
            }
            if state.destroying && state.in_flight == 0 {
                cvar.notify_all();
            }
        }
    }
}

fn begin_engine_use(engine: CommerceHandle) -> Result<EngineLease, FfiErrorCode> {
    if engine.is_null() {
        set_last_error("null engine handle");
        return Err(FfiErrorCode::NullPointer);
    }

    let key = engine as usize;
    let lease_ptr = with_handle_registry(|handles| match handles.active.get_mut(&key) {
        Some(state) if !state.destroying => {
            state.in_flight += 1;
            Some(state.engine_ptr)
        }
        _ => None,
    });

    let Some(engine_ptr) = lease_ptr else {
        set_last_error("invalid or stale engine handle");
        return Err(FfiErrorCode::InvalidArgument);
    };

    Ok(EngineLease { handle_id: key, engine_ptr })
}

// ---------------------------------------------------------------------------
// Safe helpers (tested without unsafe)
// ---------------------------------------------------------------------------

/// Initialize a Commerce engine (safe implementation).
pub(crate) fn init_engine(db_path: &str) -> Result<Box<Commerce>, FfiErrorCode> {
    Commerce::new(db_path).map(Box::new).map_err(|e| set_commerce_error(&e))
}

/// Get an order by ID (safe implementation).
pub(crate) fn get_order_safe(engine: &Commerce, id: FfiUuid) -> Result<FfiOrder, FfiErrorCode> {
    use stateset_primitives::OrderId;

    let order_id: OrderId = id.into();
    match engine.orders().get(order_id) {
        Ok(Some(o)) => FfiOrder::try_from_order(&o),
        Ok(None) => {
            set_last_error("order not found");
            Err(FfiErrorCode::NotFound)
        }
        Err(e) => Err(set_commerce_error(&e)),
    }
}

/// Create a customer (safe implementation).
pub(crate) fn create_customer_safe(
    engine: &Commerce,
    email: &str,
    first_name: &str,
    last_name: &str,
) -> Result<FfiCustomer, FfiErrorCode> {
    use stateset_core::models::customer::CreateCustomer;

    let input = CreateCustomer {
        email: email.to_string(),
        first_name: first_name.to_string(),
        last_name: last_name.to_string(),
        ..Default::default()
    };

    engine
        .customers()
        .create(input)
        .map_err(|e| set_commerce_error(&e))
        .and_then(|c| FfiCustomer::try_from_domain(&c))
}

/// Get a customer by ID (safe implementation).
pub(crate) fn get_customer_safe(
    engine: &Commerce,
    id: FfiUuid,
) -> Result<FfiCustomer, FfiErrorCode> {
    use stateset_primitives::CustomerId;

    let customer_id: CustomerId = id.into();
    match engine.customers().get(customer_id) {
        Ok(Some(c)) => FfiCustomer::try_from_domain(&c),
        Ok(None) => {
            set_last_error("customer not found");
            Err(FfiErrorCode::NotFound)
        }
        Err(e) => Err(set_commerce_error(&e)),
    }
}

/// Create a product (safe implementation).
pub(crate) fn create_product_safe(
    engine: &Commerce,
    name: &str,
) -> Result<FfiProduct, FfiErrorCode> {
    use stateset_core::models::product::CreateProduct;

    let input = CreateProduct { name: name.to_string(), ..Default::default() };

    engine
        .products()
        .create(input)
        .map_err(|e| set_commerce_error(&e))
        .and_then(|p| product_summary(engine, &p))
}

/// Get a product by ID (safe implementation).
pub(crate) fn get_product_safe(engine: &Commerce, id: FfiUuid) -> Result<FfiProduct, FfiErrorCode> {
    use stateset_primitives::ProductId;

    let product_id: ProductId = id.into();
    match engine.products().get(product_id) {
        Ok(Some(p)) => product_summary(engine, &p),
        Ok(None) => {
            set_last_error("product not found");
            Err(FfiErrorCode::NotFound)
        }
        Err(e) => Err(set_commerce_error(&e)),
    }
}

fn product_summary(
    engine: &Commerce,
    product: &stateset_core::models::product::Product,
) -> Result<FfiProduct, FfiErrorCode> {
    let mut variants =
        engine.products().get_variants(product.id).map_err(|e| set_commerce_error(&e))?;
    variants.sort_by_key(|variant| (!variant.is_default, variant.created_at, variant.id));
    let Some(variant) = variants.first() else {
        return FfiProduct::try_from_domain(product);
    };
    let settings = engine.currency().get_settings().map_err(|e| set_commerce_error(&e))?;
    let currency = settings.base_currency.code().parse().map_err(|_| {
        set_last_error("store base currency cannot be represented by the product ABI");
        FfiErrorCode::InvalidArgument
    })?;
    FfiProduct::try_from_variant(product, variant, currency)
}

/// Get inventory for a SKU (safe implementation).
pub(crate) fn get_inventory_safe(
    engine: &Commerce,
    sku: &str,
) -> Result<FfiInventoryLevel, FfiErrorCode> {
    match engine.inventory().get_stock(sku) {
        Ok(Some(s)) => FfiInventoryLevel::try_from_stock_level(&s),
        Ok(None) => {
            set_last_error("inventory item not found");
            Err(FfiErrorCode::NotFound)
        }
        Err(e) => Err(set_commerce_error(&e)),
    }
}

/// Adjust inventory for a SKU (safe implementation).
pub(crate) fn adjust_inventory_safe(
    engine: &Commerce,
    sku: &str,
    delta: i64,
) -> Result<FfiInventoryLevel, FfiErrorCode> {
    use rust_decimal::Decimal;

    let qty = Decimal::from(delta);
    engine.inventory().adjust(sku, qty, "FFI adjustment").map_err(|e| set_commerce_error(&e))?;

    // Re-fetch stock level after adjustment.
    get_inventory_safe(engine, sku)
}

// ---------------------------------------------------------------------------
// Pointer validation helper
// ---------------------------------------------------------------------------

/// Validate and dereference an engine handle.
///
/// # Safety
///
/// `engine` must be a valid, non-null pointer to a `Commerce` instance
/// created by [`stateset_init`].
#[allow(unsafe_code)]
unsafe fn deref_engine(engine: CommerceHandle) -> Result<EngineLease, FfiErrorCode> {
    begin_engine_use(engine)
}

fn next_available_handle_id(handles: &mut HandleRegistry) -> Result<usize, FfiErrorCode> {
    let start = handles.next_handle_id;
    loop {
        let candidate = handles.next_handle_id;
        handles.next_handle_id = handles.next_handle_id.wrapping_add(1);
        if handles.next_handle_id == 0 {
            handles.next_handle_id = 1;
        }

        if candidate != 0 && !handles.active.contains_key(&candidate) {
            return Ok(candidate);
        }
        if handles.next_handle_id == start {
            set_last_error("failed to allocate engine handle id");
            return Err(FfiErrorCode::InternalError);
        }
    }
}

#[allow(unsafe_code)]
fn drop_engine_ptr(engine_ptr: usize) {
    // SAFETY: `engine_ptr` must have been allocated with `Box::into_raw`.
    unsafe { drop(Box::from_raw(engine_ptr as *mut Commerce)) };
}

fn register_new_engine_handle(boxed: Box<Commerce>) -> Result<CommerceHandle, FfiErrorCode> {
    let engine_ptr = Box::into_raw(boxed) as usize;
    let (mutex, _) = handle_registry();
    let mut handles = match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };

    let id = match next_available_handle_id(&mut handles) {
        Ok(id) => id,
        Err(code) => {
            drop_engine_ptr(engine_ptr);
            return Err(code);
        }
    };

    handles.active.insert(id, HandleState { engine_ptr, in_flight: 0, destroying: false });
    Ok(handle_id_to_token(id))
}

// ---------------------------------------------------------------------------
// Public C API — Lifecycle
// ---------------------------------------------------------------------------

/// Initialize a new Commerce engine backed by SQLite.
///
/// `db_path` is the path to the SQLite file (use `":memory:"` for in-memory).
///
/// On success, returns a non-null opaque handle. The caller **must** later
/// call [`stateset_destroy`] to release resources.
///
/// # Safety
///
/// `db_path` must be a valid, null-terminated C string.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn stateset_init(db_path: *const c_char) -> FfiResult<CommerceHandle> {
    catch_ffi_result(|| {
        clear_last_error();

        let path = match unsafe { c_string_to_rust(db_path) } {
            Ok(s) => s,
            Err(code) => return FfiResult { code, value: std::ptr::null_mut() },
        };

        match init_engine(path) {
            Ok(boxed) => match register_new_engine_handle(boxed) {
                Ok(handle) => FfiResult { code: FfiErrorCode::Ok, value: handle },
                Err(code) => FfiResult { code, value: std::ptr::null_mut() },
            },
            Err(code) => FfiResult { code, value: std::ptr::null_mut() },
        }
    })
}

/// Destroy a Commerce engine, releasing all resources.
///
/// Passing `NULL` is a safe no-op.
///
/// # Safety
///
/// `engine` must be either null or a pointer returned by [`stateset_init`].
/// After this call, the pointer is invalid and must not be used.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn stateset_destroy(engine: CommerceHandle) {
    catch_ffi_void(|| {
        clear_last_error();
        if !engine.is_null() {
            let key = engine as usize;
            let (mutex, cvar) = handle_registry();
            let mut handles = match mutex.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };

            let Some(state) = handles.active.get_mut(&key) else {
                set_last_error("invalid or stale engine handle");
                return;
            };
            state.destroying = true;

            loop {
                let Some(state) = handles.active.get(&key) else {
                    return;
                };
                if state.in_flight == 0 {
                    break;
                }
                handles = match cvar.wait(handles) {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
            }

            let Some(state) = handles.active.remove(&key) else {
                set_last_error("invalid or stale engine handle");
                return;
            };
            drop(handles);

            // SAFETY: handle is registered, no in-flight users remain, and the
            // pointer originated from Box::into_raw in stateset_init.
            drop_engine_ptr(state.engine_ptr);
        }
    });
}

// ---------------------------------------------------------------------------
// Public C API — Orders
// ---------------------------------------------------------------------------

/// Retrieve an order by its UUID.
///
/// # Safety
///
/// `engine` must be a valid handle from [`stateset_init`].
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn stateset_order_get(
    engine: CommerceHandle,
    id: FfiUuid,
) -> FfiResult<FfiOrder> {
    catch_ffi_result(|| {
        clear_last_error();

        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let eng = lease.engine();

        match get_order_safe(eng, id) {
            Ok(order) => FfiResult::ok(order),
            Err(code) => FfiResult::err(code),
        }
    })
}

// ---------------------------------------------------------------------------
// Public C API — Customers
// ---------------------------------------------------------------------------

/// Create a new customer.
///
/// # Safety
///
/// `engine` must be a valid handle. `email`, `first_name`, and `last_name`
/// must be valid, null-terminated C strings.
///
/// The returned [`FfiCustomer`] owns its string fields. Free it with
/// `stateset_customer_free`.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn stateset_customer_create(
    engine: CommerceHandle,
    email: *const c_char,
    first_name: *const c_char,
    last_name: *const c_char,
) -> FfiResult<FfiCustomer> {
    catch_ffi_result(|| {
        clear_last_error();

        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let eng = lease.engine();

        let email_str = match unsafe { c_string_to_rust(email) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        let first = match unsafe { c_string_to_rust(first_name) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        let last = match unsafe { c_string_to_rust(last_name) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };

        match create_customer_safe(eng, email_str, first, last) {
            Ok(customer) => FfiResult::ok(customer),
            Err(code) => FfiResult::err(code),
        }
    })
}

/// Retrieve a customer by UUID.
///
/// # Safety
///
/// `engine` must be a valid handle.
///
/// Free the returned [`FfiCustomer`] with `stateset_customer_free`.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn stateset_customer_get(
    engine: CommerceHandle,
    id: FfiUuid,
) -> FfiResult<FfiCustomer> {
    catch_ffi_result(|| {
        clear_last_error();

        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let eng = lease.engine();

        match get_customer_safe(eng, id) {
            Ok(customer) => FfiResult::ok(customer),
            Err(code) => FfiResult::err(code),
        }
    })
}

// ---------------------------------------------------------------------------
// Public C API — Products
// ---------------------------------------------------------------------------

/// Create a new product.
///
/// # Safety
///
/// `engine` must be a valid handle. `name` must be a valid C string.
///
/// Free the returned [`FfiProduct`] with `stateset_product_free`.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn stateset_product_create(
    engine: CommerceHandle,
    name: *const c_char,
) -> FfiResult<FfiProduct> {
    catch_ffi_result(|| {
        clear_last_error();

        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let eng = lease.engine();

        let name_str = match unsafe { c_string_to_rust(name) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };

        match create_product_safe(eng, name_str) {
            Ok(product) => FfiResult::ok(product),
            Err(code) => FfiResult::err(code),
        }
    })
}

/// Retrieve a product by UUID.
///
/// # Safety
///
/// `engine` must be a valid handle.
///
/// Free the returned [`FfiProduct`] with `stateset_product_free`.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn stateset_product_get(
    engine: CommerceHandle,
    id: FfiUuid,
) -> FfiResult<FfiProduct> {
    catch_ffi_result(|| {
        clear_last_error();

        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let eng = lease.engine();

        match get_product_safe(eng, id) {
            Ok(product) => FfiResult::ok(product),
            Err(code) => FfiResult::err(code),
        }
    })
}

// ---------------------------------------------------------------------------
// Public C API — Inventory
// ---------------------------------------------------------------------------

/// Get current inventory level for a SKU.
///
/// # Safety
///
/// `engine` must be a valid handle. `sku` must be a valid C string.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn stateset_inventory_get(
    engine: CommerceHandle,
    sku: *const c_char,
) -> FfiResult<FfiInventoryLevel> {
    catch_ffi_result(|| {
        clear_last_error();

        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let eng = lease.engine();

        let sku_str = match unsafe { c_string_to_rust(sku) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };

        match get_inventory_safe(eng, sku_str) {
            Ok(level) => FfiResult::ok(level),
            Err(code) => FfiResult::err(code),
        }
    })
}

/// Adjust inventory for a SKU by a signed delta.
///
/// Positive `delta` increases stock, negative decreases it.
///
/// # Safety
///
/// `engine` must be a valid handle. `sku` must be a valid C string.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
pub unsafe extern "C" fn stateset_inventory_adjust(
    engine: CommerceHandle,
    sku: *const c_char,
    delta: i64,
) -> FfiResult<FfiInventoryLevel> {
    catch_ffi_result(|| {
        clear_last_error();

        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let eng = lease.engine();

        let sku_str = match unsafe { c_string_to_rust(sku) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };

        match adjust_inventory_safe(eng, sku_str, delta) {
            Ok(level) => FfiResult::ok(level),
            Err(code) => FfiResult::err(code),
        }
    })
}

// ---------------------------------------------------------------------------
// Kernel execution & governed host-effect C API
// ---------------------------------------------------------------------------

fn serialize_ffi_json(
    serialized: Result<String, serde_json::Error>,
) -> Result<*mut c_char, FfiErrorCode> {
    let json = serialized.map_err(|e| {
        set_last_error(&format!("failed to serialize kernel response: {e}"));
        FfiErrorCode::InternalError
    })?;
    let ptr = rust_to_c_string(&json);
    if ptr.is_null() { Err(FfiErrorCode::InternalError) } else { Ok(ptr) }
}

/// Execute a governed kernel command (safe implementation).
pub(crate) fn execute_kernel_command_safe(
    engine: &Commerce,
    command_json: &str,
    policy_json: &str,
) -> Result<*mut c_char, FfiErrorCode> {
    let command: serde_json::Value = serde_json::from_str(command_json).map_err(|e| {
        set_last_error(&format!("invalid kernel command JSON: {e}"));
        FfiErrorCode::InvalidArgument
    })?;
    let policy: stateset_core::KernelPolicy = serde_json::from_str(policy_json).map_err(|e| {
        set_last_error(&format!("invalid kernel policy JSON: {e}"));
        FfiErrorCode::InvalidArgument
    })?;
    let receipt =
        engine.execute_kernel_command(command, policy).map_err(|e| set_commerce_error(&e))?;
    serialize_ffi_json(serde_json::to_string(&receipt))
}

/// Authorize and claim a typed external host effect (safe implementation).
pub(crate) fn begin_kernel_host_effect_safe(
    engine: &Commerce,
    command_json: &str,
    policy_json: &str,
) -> Result<*mut c_char, FfiErrorCode> {
    let command: stateset_core::CommandEnvelope<stateset_core::HostEffectIntent> =
        serde_json::from_str(command_json).map_err(|e| {
            set_last_error(&format!("invalid host-effect command JSON: {e}"));
            FfiErrorCode::InvalidArgument
        })?;
    let policy: stateset_core::KernelPolicy = serde_json::from_str(policy_json).map_err(|e| {
        set_last_error(&format!("invalid kernel policy JSON: {e}"));
        FfiErrorCode::InvalidArgument
    })?;
    let begun =
        engine.begin_kernel_host_effect(&command, policy).map_err(|e| set_commerce_error(&e))?;
    serialize_ffi_json(serde_json::to_string(&begun))
}

/// Seal verified evidence for a claimed host effect (safe implementation).
pub(crate) fn finish_kernel_host_effect_safe(
    engine: &Commerce,
    command_json: &str,
    policy_json: &str,
    confirmation_json: &str,
) -> Result<*mut c_char, FfiErrorCode> {
    let command: stateset_core::CommandEnvelope<stateset_core::HostEffectIntent> =
        serde_json::from_str(command_json).map_err(|e| {
            set_last_error(&format!("invalid host-effect command JSON: {e}"));
            FfiErrorCode::InvalidArgument
        })?;
    let policy: stateset_core::KernelPolicy = serde_json::from_str(policy_json).map_err(|e| {
        set_last_error(&format!("invalid kernel policy JSON: {e}"));
        FfiErrorCode::InvalidArgument
    })?;
    let confirmation: stateset_core::HostEffectFinish = serde_json::from_str(confirmation_json)
        .map_err(|e| {
            set_last_error(&format!("invalid host-effect finish JSON: {e}"));
            FfiErrorCode::InvalidArgument
        })?;
    let receipt = engine
        .finish_kernel_host_effect(&command, policy, &confirmation)
        .map_err(|e| set_commerce_error(&e))?;
    serialize_ffi_json(serde_json::to_string(&receipt))
}

/// Record independently verified operator evidence after an ambiguous host outcome (safe implementation).
pub(crate) fn reconcile_kernel_host_effect_safe(
    engine: &Commerce,
    command_json: &str,
    policy_json: &str,
) -> Result<*mut c_char, FfiErrorCode> {
    let command: stateset_core::CommandEnvelope<stateset_core::ReconcileHostEffect> =
        serde_json::from_str(command_json).map_err(|e| {
            set_last_error(&format!("invalid host-effect reconcile JSON: {e}"));
            FfiErrorCode::InvalidArgument
        })?;
    let policy: stateset_core::KernelPolicy = serde_json::from_str(policy_json).map_err(|e| {
        set_last_error(&format!("invalid kernel policy JSON: {e}"));
        FfiErrorCode::InvalidArgument
    })?;
    let receipt = engine
        .reconcile_kernel_host_effect(&command, policy)
        .map_err(|e| set_commerce_error(&e))?;
    serialize_ffi_json(serde_json::to_string(&receipt))
}

/// Execute a governed kernel command and return its durable receipt JSON.
///
/// The returned string must be freed with [`crate::strings::stateset_string_free`].
///
/// # Safety
///
/// `engine` must be a valid handle from [`stateset_init`]. `command_json` and
/// `policy_json` must be valid, null-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub unsafe extern "C" fn stateset_kernel_execute_command(
    engine: CommerceHandle,
    command_json: *const c_char,
    policy_json: *const c_char,
) -> FfiResult<*mut c_char> {
    clear_last_error();
    catch_ffi_result(|| {
        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let cmd = match unsafe { c_string_to_rust(command_json) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        let pol = match unsafe { c_string_to_rust(policy_json) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        match execute_kernel_command_safe(lease.engine(), cmd, pol) {
            Ok(ptr) => FfiResult::ok(ptr),
            Err(code) => FfiResult::err(code),
        }
    })
}

/// Authorize and claim a typed external host effect and return `HostEffectBegin` JSON.
///
/// The returned string must be freed with [`crate::strings::stateset_string_free`].
///
/// # Safety
///
/// `engine` must be a valid handle from [`stateset_init`]. `command_json` and
/// `policy_json` must be valid, null-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub unsafe extern "C" fn stateset_kernel_host_effect_begin(
    engine: CommerceHandle,
    command_json: *const c_char,
    policy_json: *const c_char,
) -> FfiResult<*mut c_char> {
    clear_last_error();
    catch_ffi_result(|| {
        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let cmd = match unsafe { c_string_to_rust(command_json) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        let pol = match unsafe { c_string_to_rust(policy_json) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        match begin_kernel_host_effect_safe(lease.engine(), cmd, pol) {
            Ok(ptr) => FfiResult::ok(ptr),
            Err(code) => FfiResult::err(code),
        }
    })
}

/// Seal verified evidence obtained by the worker holding the dispatch token.
///
/// The returned string must be freed with [`crate::strings::stateset_string_free`].
///
/// # Safety
///
/// `engine` must be a valid handle from [`stateset_init`]. All JSON arguments
/// must be valid, null-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub unsafe extern "C" fn stateset_kernel_host_effect_finish(
    engine: CommerceHandle,
    command_json: *const c_char,
    policy_json: *const c_char,
    confirmation_json: *const c_char,
) -> FfiResult<*mut c_char> {
    clear_last_error();
    catch_ffi_result(|| {
        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let cmd = match unsafe { c_string_to_rust(command_json) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        let pol = match unsafe { c_string_to_rust(policy_json) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        let conf = match unsafe { c_string_to_rust(confirmation_json) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        match finish_kernel_host_effect_safe(lease.engine(), cmd, pol, conf) {
            Ok(ptr) => FfiResult::ok(ptr),
            Err(code) => FfiResult::err(code),
        }
    })
}

/// Record independently verified operator evidence after an ambiguous host outcome.
///
/// The returned string must be freed with [`crate::strings::stateset_string_free`].
///
/// # Safety
///
/// `engine` must be a valid handle from [`stateset_init`]. `command_json` and
/// `policy_json` must be valid, null-terminated UTF-8 C strings.
#[unsafe(no_mangle)]
#[allow(unsafe_code)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub unsafe extern "C" fn stateset_kernel_host_effect_reconcile(
    engine: CommerceHandle,
    command_json: *const c_char,
    policy_json: *const c_char,
) -> FfiResult<*mut c_char> {
    clear_last_error();
    catch_ffi_result(|| {
        let lease = match unsafe { deref_engine(engine) } {
            Ok(lease) => lease,
            Err(code) => return FfiResult::err(code),
        };
        let cmd = match unsafe { c_string_to_rust(command_json) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        let pol = match unsafe { c_string_to_rust(policy_json) } {
            Ok(s) => s,
            Err(code) => return FfiResult::err(code),
        };
        match reconcile_kernel_host_effect_safe(lease.engine(), cmd, pol) {
            Ok(ptr) => FfiResult::ok(ptr),
            Err(code) => FfiResult::err(code),
        }
    })
}

// ---------------------------------------------------------------------------
// Tests — safe helpers only (no unsafe needed)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    // --- Engine lifecycle tests (use the actual FFI functions) ---

    #[test]
    fn init_and_destroy_in_memory() {
        let path = CString::new(":memory:").unwrap();
        let result = unsafe { stateset_init(path.as_ptr()) };
        assert_eq!(result.code, FfiErrorCode::Ok);
        assert!(!result.value.is_null());

        unsafe { stateset_destroy(result.value) };
    }

    #[test]
    fn init_null_path() {
        let result = unsafe { stateset_init(std::ptr::null()) };
        assert_eq!(result.code, FfiErrorCode::NullPointer);
        assert!(result.value.is_null());
    }

    #[test]
    fn destroy_null_is_noop() {
        unsafe { stateset_destroy(std::ptr::null_mut()) };
    }

    // --- Safe helper tests ---

    #[test]
    fn init_engine_in_memory() {
        let engine = init_engine(":memory:");
        assert!(engine.is_ok());
    }

    #[test]
    fn get_order_not_found() {
        let engine = init_engine(":memory:").unwrap();
        let result = get_order_safe(&engine, FfiUuid::from(uuid::Uuid::new_v4()));
        assert_eq!(result.unwrap_err(), FfiErrorCode::NotFound);
    }

    #[test]
    fn create_and_get_customer() {
        let engine = init_engine(":memory:").unwrap();

        let created = create_customer_safe(&engine, "test@test.com", "Test", "User");
        assert!(created.is_ok());

        let customer = created.unwrap();
        assert!(!customer.id.is_nil());

        // Get by ID.
        let fetched = get_customer_safe(&engine, customer.id);
        assert!(fetched.is_ok());
        let fetched = fetched.unwrap();
        assert_eq!(fetched.id, customer.id);

        // Free both.
        unsafe { crate::types::customer::stateset_customer_free(customer) };
        unsafe { crate::types::customer::stateset_customer_free(fetched) };
    }

    #[test]
    fn get_customer_not_found() {
        let engine = init_engine(":memory:").unwrap();
        let result = get_customer_safe(&engine, FfiUuid::from(uuid::Uuid::new_v4()));
        assert_eq!(result.unwrap_err(), FfiErrorCode::NotFound);
    }

    #[test]
    fn create_and_get_product() {
        let engine = init_engine(":memory:").unwrap();

        let created = create_product_safe(&engine, "Widget");
        assert!(created.is_ok());

        let product = created.unwrap();
        assert!(!product.id.is_nil());

        let fetched = get_product_safe(&engine, product.id);
        assert!(fetched.is_ok());
        let fetched = fetched.unwrap();
        assert_eq!(fetched.id, product.id);

        unsafe { crate::types::product::stateset_product_free(product) };
        unsafe { crate::types::product::stateset_product_free(fetched) };
    }

    #[test]
    fn get_product_not_found() {
        let engine = init_engine(":memory:").unwrap();
        let result = get_product_safe(&engine, FfiUuid::from(uuid::Uuid::new_v4()));
        assert_eq!(result.unwrap_err(), FfiErrorCode::NotFound);
    }

    #[test]
    fn product_summary_uses_default_variant_and_store_currency() {
        use rust_decimal_macros::dec;
        use stateset_core::{CreateProduct, CreateProductVariant, Currency};
        let engine = init_engine(":memory:").unwrap();
        engine.currency().set_base_currency(Currency::EUR).unwrap();
        let product = engine
            .products()
            .create(CreateProduct {
                name: "Priced widget".into(),
                variants: Some(vec![
                    CreateProductVariant {
                        sku: "OTHER-SKU".into(),
                        price: dec!(5),
                        is_default: Some(false),
                        ..Default::default()
                    },
                    CreateProductVariant {
                        sku: "REAL-SKU".into(),
                        price: dec!(19.99),
                        is_default: Some(true),
                        ..Default::default()
                    },
                ]),
                ..Default::default()
            })
            .unwrap();
        let summary = get_product_safe(&engine, product.id.into()).unwrap();
        assert_eq!(&summary.sku[..9], b"REAL-SKU\0");
        assert_eq!(summary.price.currency, *b"EUR");
        assert_eq!(summary.price.amount_cents, 1999);
        unsafe { crate::types::product::stateset_product_free(summary) };
    }

    #[test]
    fn product_summary_refuses_unrepresentable_money_and_skus() {
        use rust_decimal_macros::dec;
        use stateset_core::{CreateProduct, CreateProductVariant, Currency};
        let engine = init_engine(":memory:").unwrap();
        let product = engine
            .products()
            .create(CreateProduct {
                name: "Exact widget".into(),
                variants: Some(vec![CreateProductVariant {
                    sku: "EXACT-SKU".into(),
                    price: dec!(0.001),
                    ..Default::default()
                }]),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(
            get_product_safe(&engine, product.id.into()).unwrap_err(),
            FfiErrorCode::InvalidArgument
        );
        engine.currency().set_base_currency(Currency::BTC).unwrap();
        let summary = get_product_safe(&engine, product.id.into()).unwrap();
        assert_eq!(summary.price.currency, *b"BTC");
        assert_eq!(summary.price.amount_cents, 100_000);
        unsafe { crate::types::product::stateset_product_free(summary) };

        let mut variant = engine.products().get_variants(product.id).unwrap().remove(0);
        variant.sku = "X".repeat(64);
        assert_eq!(
            FfiProduct::try_from_variant(
                &product,
                &variant,
                stateset_primitives::CurrencyCode::USD
            )
            .unwrap_err(),
            FfiErrorCode::InvalidArgument
        );
        variant.sku = "BROKEN\0SKU".into();
        assert_eq!(
            FfiProduct::try_from_variant(
                &product,
                &variant,
                stateset_primitives::CurrencyCode::USD
            )
            .unwrap_err(),
            FfiErrorCode::InvalidArgument
        );
    }

    #[test]
    fn get_inventory_not_found() {
        let engine = init_engine(":memory:").unwrap();
        let result = get_inventory_safe(&engine, "NONEXISTENT-SKU");
        assert_eq!(result.unwrap_err(), FfiErrorCode::NotFound);
    }

    // --- C API pointer validation ---

    #[test]
    fn order_get_null_engine() {
        let result = unsafe { stateset_order_get(std::ptr::null_mut(), FfiUuid::NIL) };
        assert_eq!(result.code, FfiErrorCode::NullPointer);
    }

    #[test]
    fn customer_create_null_engine() {
        let email = CString::new("a@b.com").unwrap();
        let first = CString::new("A").unwrap();
        let last = CString::new("B").unwrap();
        let result = unsafe {
            stateset_customer_create(
                std::ptr::null_mut(),
                email.as_ptr(),
                first.as_ptr(),
                last.as_ptr(),
            )
        };
        assert_eq!(result.code, FfiErrorCode::NullPointer);
    }

    #[test]
    fn customer_create_null_email() {
        let path = CString::new(":memory:").unwrap();
        let init = unsafe { stateset_init(path.as_ptr()) };
        assert_eq!(init.code, FfiErrorCode::Ok);

        let first = CString::new("A").unwrap();
        let last = CString::new("B").unwrap();
        let result = unsafe {
            stateset_customer_create(init.value, std::ptr::null(), first.as_ptr(), last.as_ptr())
        };
        assert_eq!(result.code, FfiErrorCode::NullPointer);

        unsafe { stateset_destroy(init.value) };
    }

    #[test]
    fn customer_get_null_engine() {
        let result = unsafe { stateset_customer_get(std::ptr::null_mut(), FfiUuid::NIL) };
        assert_eq!(result.code, FfiErrorCode::NullPointer);
    }

    #[test]
    fn product_create_null_engine() {
        let name = CString::new("Widget").unwrap();
        let result = unsafe { stateset_product_create(std::ptr::null_mut(), name.as_ptr()) };
        assert_eq!(result.code, FfiErrorCode::NullPointer);
    }

    #[test]
    fn product_get_null_engine() {
        let result = unsafe { stateset_product_get(std::ptr::null_mut(), FfiUuid::NIL) };
        assert_eq!(result.code, FfiErrorCode::NullPointer);
    }

    #[test]
    fn inventory_get_null_engine() {
        let sku = CString::new("SKU").unwrap();
        let result = unsafe { stateset_inventory_get(std::ptr::null_mut(), sku.as_ptr()) };
        assert_eq!(result.code, FfiErrorCode::NullPointer);
    }

    #[test]
    fn inventory_get_null_sku() {
        let path = CString::new(":memory:").unwrap();
        let init = unsafe { stateset_init(path.as_ptr()) };
        assert_eq!(init.code, FfiErrorCode::Ok);

        let result = unsafe { stateset_inventory_get(init.value, std::ptr::null()) };
        assert_eq!(result.code, FfiErrorCode::NullPointer);

        unsafe { stateset_destroy(init.value) };
    }

    #[test]
    fn inventory_adjust_null_engine() {
        let sku = CString::new("SKU").unwrap();
        let result = unsafe { stateset_inventory_adjust(std::ptr::null_mut(), sku.as_ptr(), 10) };
        assert_eq!(result.code, FfiErrorCode::NullPointer);
    }

    // --- Full round-trip through C API ---

    #[test]
    fn full_customer_roundtrip_via_c_api() {
        let path = CString::new(":memory:").unwrap();
        let init = unsafe { stateset_init(path.as_ptr()) };
        assert_eq!(init.code, FfiErrorCode::Ok);

        let email = CString::new("jane@example.com").unwrap();
        let first = CString::new("Jane").unwrap();
        let last = CString::new("Doe").unwrap();

        let create_result = unsafe {
            stateset_customer_create(init.value, email.as_ptr(), first.as_ptr(), last.as_ptr())
        };
        assert_eq!(create_result.code, FfiErrorCode::Ok);
        assert!(!create_result.value.id.is_nil());

        let get_result = unsafe { stateset_customer_get(init.value, create_result.value.id) };
        assert_eq!(get_result.code, FfiErrorCode::Ok);
        assert_eq!(get_result.value.id, create_result.value.id);

        unsafe { crate::types::customer::stateset_customer_free(create_result.value) };
        unsafe { crate::types::customer::stateset_customer_free(get_result.value) };
        unsafe { stateset_destroy(init.value) };
    }

    #[test]
    fn full_product_roundtrip_via_c_api() {
        let path = CString::new(":memory:").unwrap();
        let init = unsafe { stateset_init(path.as_ptr()) };
        assert_eq!(init.code, FfiErrorCode::Ok);

        let name = CString::new("Super Widget").unwrap();
        let create_result = unsafe { stateset_product_create(init.value, name.as_ptr()) };
        assert_eq!(create_result.code, FfiErrorCode::Ok);
        assert!(!create_result.value.id.is_nil());

        let get_result = unsafe { stateset_product_get(init.value, create_result.value.id) };
        assert_eq!(get_result.code, FfiErrorCode::Ok);
        assert_eq!(get_result.value.id, create_result.value.id);

        unsafe { crate::types::product::stateset_product_free(create_result.value) };
        unsafe { crate::types::product::stateset_product_free(get_result.value) };
        unsafe { stateset_destroy(init.value) };
    }

    #[test]
    fn stale_handle_after_destroy_is_rejected() {
        let path = CString::new(":memory:").unwrap();
        let init = unsafe { stateset_init(path.as_ptr()) };
        assert_eq!(init.code, FfiErrorCode::Ok);
        let handle = init.value;

        unsafe { stateset_destroy(handle) };
        let result = unsafe { stateset_order_get(handle, FfiUuid::NIL) };
        assert_eq!(result.code, FfiErrorCode::InvalidArgument);
    }

    #[test]
    fn destroy_invalid_handle_sets_error() {
        crate::error::clear_last_error();
        let bogus = std::ptr::dangling_mut::<Commerce>();
        unsafe { stateset_destroy(bogus) };

        let err = crate::error::last_error_as_str();
        assert!(err.as_deref().is_some_and(|msg| msg.contains("invalid or stale engine handle")));
    }

    #[test]
    fn handles_do_not_alias_after_reinit() {
        let path = CString::new(":memory:").unwrap();
        let init_1 = unsafe { stateset_init(path.as_ptr()) };
        assert_eq!(init_1.code, FfiErrorCode::Ok);
        let stale = init_1.value;
        unsafe { stateset_destroy(stale) };

        let init_2 = unsafe { stateset_init(path.as_ptr()) };
        assert_eq!(init_2.code, FfiErrorCode::Ok);
        assert_ne!(stale as usize, init_2.value as usize);

        let stale_use = unsafe { stateset_order_get(stale, FfiUuid::NIL) };
        assert_eq!(stale_use.code, FfiErrorCode::InvalidArgument);

        unsafe { stateset_destroy(init_2.value) };
    }

    #[test]
    fn kernel_execute_and_host_effect_c_api_roundtrip() {
        use stateset_core::{
            CommandEnvelope, HostEffectEvidence, HostEffectIntent, HostEffectOutcome,
            KernelCommandPolicy, KernelPolicy, KernelPrincipal, PrincipalKind, ReconcileHostEffect,
        };

        let path = CString::new(":memory:").unwrap();
        let init = unsafe { stateset_init(path.as_ptr()) };
        assert_eq!(init.code, FfiErrorCode::Ok);
        let engine = init.value;

        // 1. Null / invalid JSON guards on all 4 entrypoints
        let bad = CString::new("{not-json").unwrap();
        let empty = CString::new("{}").unwrap();
        assert_eq!(
            unsafe {
                stateset_kernel_execute_command(
                    std::ptr::null_mut(),
                    empty.as_ptr(),
                    empty.as_ptr(),
                )
            }
            .code,
            FfiErrorCode::NullPointer
        );
        assert_eq!(
            unsafe { stateset_kernel_execute_command(engine, std::ptr::null(), empty.as_ptr()) }
                .code,
            FfiErrorCode::NullPointer
        );
        assert_eq!(
            unsafe { stateset_kernel_execute_command(engine, empty.as_ptr(), std::ptr::null()) }
                .code,
            FfiErrorCode::NullPointer
        );
        assert_eq!(
            unsafe { stateset_kernel_execute_command(engine, bad.as_ptr(), empty.as_ptr()) }.code,
            FfiErrorCode::InvalidArgument
        );
        assert_eq!(
            unsafe { stateset_kernel_execute_command(engine, empty.as_ptr(), bad.as_ptr()) }.code,
            FfiErrorCode::InvalidArgument
        );
        assert_eq!(
            unsafe {
                stateset_kernel_host_effect_begin(
                    std::ptr::null_mut(),
                    empty.as_ptr(),
                    empty.as_ptr(),
                )
            }
            .code,
            FfiErrorCode::NullPointer
        );
        assert_eq!(
            unsafe { stateset_kernel_host_effect_begin(engine, bad.as_ptr(), empty.as_ptr()) }.code,
            FfiErrorCode::InvalidArgument
        );
        assert_eq!(
            unsafe {
                stateset_kernel_host_effect_finish(
                    std::ptr::null_mut(),
                    empty.as_ptr(),
                    empty.as_ptr(),
                    empty.as_ptr(),
                )
            }
            .code,
            FfiErrorCode::NullPointer
        );
        assert_eq!(
            unsafe {
                stateset_kernel_host_effect_finish(
                    engine,
                    bad.as_ptr(),
                    empty.as_ptr(),
                    empty.as_ptr(),
                )
            }
            .code,
            FfiErrorCode::InvalidArgument
        );
        assert_eq!(
            unsafe {
                stateset_kernel_host_effect_reconcile(
                    std::ptr::null_mut(),
                    empty.as_ptr(),
                    empty.as_ptr(),
                )
            }
            .code,
            FfiErrorCode::NullPointer
        );
        assert_eq!(
            unsafe { stateset_kernel_host_effect_reconcile(engine, bad.as_ptr(), empty.as_ptr()) }
                .code,
            FfiErrorCode::InvalidArgument
        );

        // 2. Native governed command preview via stateset_kernel_execute_command
        let policy = KernelPolicy::new("ffi-policy-1")
            .allow("customers.create", KernelCommandPolicy::requiring(["customers.create"]))
            .allow("host.a2a_pay", KernelCommandPolicy::requiring(["host.a2a_pay"]))
            .allow(
                "kernel.host_effect.reconcile",
                KernelCommandPolicy::requiring(["kernel.host_effect.reconcile"]),
            );
        let policy_json = CString::new(serde_json::to_string(&policy).unwrap()).unwrap();
        let mut customer_cmd = CommandEnvelope::preview(
            "customers.create",
            "ffi-cust-1",
            KernelPrincipal {
                id: "agent:ffi".into(),
                kind: PrincipalKind::Agent,
                tenant_id: Some("tenant:ffi".into()),
                delegated_by: Some("user:op".into()),
                capabilities: vec!["customers.create".into()],
            },
            serde_json::json!({
                "email": "ffi@example.com",
                "first_name": "Ada",
                "last_name": "Lovelace"
            }),
        );
        customer_cmd.store_id = Some("store:ffi".into());
        customer_cmd.policy_version = Some("ffi-policy-1".into());
        let cmd_json = CString::new(serde_json::to_string(&customer_cmd).unwrap()).unwrap();
        let exec_res = unsafe {
            stateset_kernel_execute_command(engine, cmd_json.as_ptr(), policy_json.as_ptr())
        };
        assert_eq!(exec_res.code, FfiErrorCode::Ok);
        assert!(!exec_res.value.is_null());
        let receipt_str = unsafe { c_string_to_rust(exec_res.value) }.unwrap().to_string();
        unsafe { crate::strings::stateset_string_free(exec_res.value) };
        let receipt_val: serde_json::Value = serde_json::from_str(&receipt_str).unwrap();
        assert_eq!(receipt_val["status"], "previewed");

        // 3. Host-effect begin -> finish (ambiguous) -> reconcile roundtrip
        let mut host_cmd = CommandEnvelope::preview(
            "host.a2a_pay",
            "ffi-host-1",
            KernelPrincipal {
                id: "agent:ffi".into(),
                kind: PrincipalKind::Agent,
                tenant_id: Some("tenant:ffi".into()),
                delegated_by: Some("user:op".into()),
                capabilities: vec!["host.a2a_pay".into()],
            },
            HostEffectIntent {
                args_digest: "a".repeat(64),
                context_digest: "b".repeat(64),
                effect: serde_json::json!({"tool": "a2a_pay"}).as_object().unwrap().clone(),
            },
        )
        .into_apply();
        host_cmd.store_id = Some("store:ffi".into());
        host_cmd.policy_version = Some("ffi-policy-1".into());
        let host_cmd_json = CString::new(serde_json::to_string(&host_cmd).unwrap()).unwrap();

        let begin_res = unsafe {
            stateset_kernel_host_effect_begin(engine, host_cmd_json.as_ptr(), policy_json.as_ptr())
        };
        assert_eq!(begin_res.code, FfiErrorCode::Ok);
        let begin_str = unsafe { c_string_to_rust(begin_res.value) }.unwrap().to_string();
        unsafe { crate::strings::stateset_string_free(begin_res.value) };
        let begin_val: serde_json::Value = serde_json::from_str(&begin_str).unwrap();
        let claim_token = begin_val["claim_token"].as_str().unwrap().to_string();
        let receipt_id: uuid::Uuid =
            serde_json::from_value(begin_val["receipt"]["receipt_id"].clone()).unwrap();

        let finish_json = CString::new(
            serde_json::json!({
                "claim_token": claim_token,
                "evidence": {
                    "outcome": "unknown",
                    "result_digest": "c".repeat(64),
                    "summary": {"status": "timeout"}
                }
            })
            .to_string(),
        )
        .unwrap();
        let finish_res = unsafe {
            stateset_kernel_host_effect_finish(
                engine,
                host_cmd_json.as_ptr(),
                policy_json.as_ptr(),
                finish_json.as_ptr(),
            )
        };
        assert_eq!(finish_res.code, FfiErrorCode::Ok);
        let finish_str = unsafe { c_string_to_rust(finish_res.value) }.unwrap().to_string();
        unsafe { crate::strings::stateset_string_free(finish_res.value) };
        let finish_val: serde_json::Value = serde_json::from_str(&finish_str).unwrap();
        let finish_receipt_id: uuid::Uuid =
            serde_json::from_value(finish_val["receipt_id"].clone()).unwrap();

        let _ = receipt_id;
        let mut rec_cmd = CommandEnvelope::preview(
            "kernel.host_effect.reconcile",
            "ffi-host-rec-1",
            KernelPrincipal {
                id: "user:op".into(),
                kind: PrincipalKind::Human,
                tenant_id: Some("tenant:ffi".into()),
                delegated_by: None,
                capabilities: vec!["kernel.host_effect.reconcile".into()],
            },
            ReconcileHostEffect {
                original_idempotency_key: "ffi-host-1".into(),
                expected_receipt_id: finish_receipt_id,
                evidence: HostEffectEvidence {
                    outcome: HostEffectOutcome::Confirmed,
                    result_digest: "d".repeat(64),
                    summary: serde_json::json!({"reference": "tx-1"}).as_object().unwrap().clone(),
                },
            },
        )
        .into_apply();
        rec_cmd.store_id = Some("store:ffi".into());
        rec_cmd.policy_version = Some("ffi-policy-1".into());
        let rec_json = CString::new(serde_json::to_string(&rec_cmd).unwrap()).unwrap();
        let rec_res = unsafe {
            stateset_kernel_host_effect_reconcile(engine, rec_json.as_ptr(), policy_json.as_ptr())
        };
        assert_eq!(rec_res.code, FfiErrorCode::Ok);
        let rec_str = unsafe { c_string_to_rust(rec_res.value) }.unwrap().to_string();
        unsafe { crate::strings::stateset_string_free(rec_res.value) };
        let rec_val: serde_json::Value = serde_json::from_str(&rec_str).unwrap();
        assert_eq!(rec_val["status"], "succeeded");

        unsafe { stateset_destroy(engine) };
    }
}
