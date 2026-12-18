//! JNI bindings for StateSet Embedded Commerce (Kotlin)
//!
//! This crate provides Kotlin JNI bindings for the StateSet commerce engine.

use jni::JNIEnv;
use jni::objects::{JClass, JObject, JString};
use jni::sys::{jdouble, jint, jlong};
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use stateset_core::{
    AccountType, BackorderPriority, InspectionType, LocationType, OrderStatus, ProductId,
    ReturnReason, ShippingCarrier, WarehouseType,
};
use stateset_embedded::{
    AddCartItem,
    AnalyticsQuery,
    Commerce as RustCommerce,
    CreateBackorder,
    CreateBill,
    CreateBillItem,
    CreateCart,
    CreateCreditAccount,
    CreateCustomer,
    CreateGlAccount,
    // New modules
    CreateInspection,
    CreateInventoryItem,
    CreateLocation,
    CreateLot,
    CreateOrder,
    CreatePayment,
    CreateProduct,
    CreateProductVariant,
    CreateReturn,
    CreateReturnItem,
    CreateSerialNumber,
    CreateShipment,
    CreateWarehouse,
    CustomerFilter,
    CustomerStatus,
    OrderFilter,
    PaymentFilter,
    PaymentMethodType,
    ProductFilter,
    SetItemCost,
    TimePeriod,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

// =============================================================================
// Handle Management
// =============================================================================

type SharedCommerce = Arc<Mutex<RustCommerce>>;

static HANDLE_REGISTRY: OnceLock<Mutex<HashMap<usize, SharedCommerce>>> = OnceLock::new();
static NEXT_HANDLE_ID: AtomicUsize = AtomicUsize::new(1);

fn handle_registry() -> &'static Mutex<HashMap<usize, SharedCommerce>> {
    HANDLE_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn with_handle_registry<T>(f: impl FnOnce(&mut HashMap<usize, SharedCommerce>) -> T) -> T {
    let mut handles = match handle_registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    f(&mut handles)
}

fn next_handle_id() -> usize {
    loop {
        let id = NEXT_HANDLE_ID.fetch_add(1, Ordering::Relaxed);
        if id != 0 {
            return id;
        }
    }
}

fn decimal_from_f64(value: f64, field: &str) -> Result<Decimal, String> {
    Decimal::from_f64(value).ok_or_else(|| format!("Invalid numeric value for {field}: {value}"))
}

fn create_handle(commerce: RustCommerce) -> jlong {
    let shared = Arc::new(Mutex::new(commerce));
    let id = with_handle_registry(|handles| {
        let mut candidate = next_handle_id();
        while handles.contains_key(&candidate) {
            candidate = next_handle_id();
        }
        handles.insert(candidate, Arc::clone(&shared));
        candidate
    });
    id as jlong
}

fn get_handle(ptr: jlong) -> Option<SharedCommerce> {
    if ptr == 0 {
        return None;
    }
    with_handle_registry(|handles| handles.get(&(ptr as usize)).cloned())
}

fn destroy_handle(ptr: jlong) {
    if ptr == 0 {
        return;
    }
    let _ = with_handle_registry(|handles| handles.remove(&(ptr as usize)));
}

fn use_handle<F, R>(ptr: jlong, f: F) -> Result<R, String>
where
    F: FnOnce(&RustCommerce) -> Result<R, String>,
{
    let handle = get_handle(ptr).ok_or_else(|| "Null handle".to_string())?;
    let guard = handle.lock().map_err(|e| format!("Lock failed: {}", e))?;
    f(&guard)
}

// =============================================================================
// Helper Functions
// =============================================================================

fn get_string(env: &mut JNIEnv<'_>, s: &JString<'_>) -> String {
    env.get_string(s).map(|s| s.into()).unwrap_or_default()
}

fn throw_exception(env: &mut JNIEnv<'_>, msg: &str) {
    let _ = env.throw_new("com/stateset/embedded/StateSetException", msg);
}

fn to_f64_result<T>(value: T, field: &str) -> Result<f64, String>
where
    T: TryInto<f64>,
    <T as TryInto<f64>>::Error: std::fmt::Display,
{
    match value.try_into() {
        Ok(converted) => Ok(converted),
        Err(err) => Err(format!("Failed to convert {field} to f64: {err}")),
    }
}

fn to_json_string<'a>(env: &JNIEnv<'a>, value: &impl serde::Serialize) -> JObject<'a> {
    match serde_json::to_string(value) {
        Ok(json) => env.new_string(&json).map(|s| s.into()).unwrap_or(JObject::null()),
        Err(_) => JObject::null(),
    }
}

fn parse_order_items(items_json: &str) -> Result<Vec<stateset_embedded::CreateOrderItem>, String> {
    if items_json.trim().is_empty() {
        return Ok(vec![]);
    }

    let value: serde_json::Value =
        serde_json::from_str(items_json).map_err(|e| format!("Invalid order items JSON: {}", e))?;
    let items = value.as_array().ok_or_else(|| "Order items JSON must be an array".to_string())?;

    items
        .iter()
        .map(|item| {
            let sku =
                item.get("sku").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();
            let name =
                item.get("name").and_then(serde_json::Value::as_str).unwrap_or(&sku).to_string();
            let quantity =
                item.get("quantity").and_then(serde_json::Value::as_i64).unwrap_or(1) as i32;
            let unit_price = item
                .get("unit_price")
                .and_then(serde_json::Value::as_f64)
                .and_then(|value| Decimal::try_from(value).ok())
                .unwrap_or_default();
            let product_id = item
                .get("product_id")
                .and_then(serde_json::Value::as_str)
                .and_then(|id| uuid::Uuid::parse_str(id).ok())
                .map(ProductId::from_uuid)
                .unwrap_or_else(ProductId::new);

            Ok(stateset_embedded::CreateOrderItem {
                product_id,
                sku,
                name,
                quantity,
                unit_price,
                ..Default::default()
            })
        })
        .collect()
}

// =============================================================================
// Commerce Class
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    db_path: JString<'local>,
) -> jlong {
    let path = get_string(&mut env, &db_path);

    match RustCommerce::new(&path) {
        Ok(commerce) => create_handle(commerce),
        Err(e) => {
            throw_exception(&mut env, &format!("Failed to create commerce: {}", e));
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeDestroy<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) {
    destroy_handle(ptr);
}

// =============================================================================
// Customers API - Returns JSON for Kotlin data class parsing
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCustomerCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    email: JString<'local>,
    first_name: JString<'local>,
    last_name: JString<'local>,
    phone: JString<'local>,
) -> JObject<'local> {
    let email_str = get_string(&mut env, &email);
    let first_name_str = get_string(&mut env, &first_name);
    let last_name_str = get_string(&mut env, &last_name);
    let phone_str = get_string(&mut env, &phone);
    let phone_opt = if phone_str.is_empty() { None } else { Some(phone_str) };

    let result = use_handle(ptr, |commerce| {
        commerce
            .customers()
            .create(CreateCustomer {
                email: email_str,
                first_name: first_name_str,
                last_name: last_name_str,
                phone: phone_opt,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(customer) => to_json_string(&env, &customer),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCustomerGet<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.customers().get(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(Some(customer)) if customer.status != CustomerStatus::Deleted => {
            to_json_string(&env, &customer)
        }
        Ok(Some(_)) | Ok(None) => JObject::null(),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCustomerList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.customers().list(CustomerFilter::default()).map_err(|e| e.to_string())
    });

    match result {
        Ok(customers) => to_json_string(&env, &customers),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCustomerDelete<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> jint {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid UUID");
            return 0;
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.customers().delete(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(_) => 1,
        Err(e) => {
            throw_exception(&mut env, &e);
            0
        }
    }
}

// =============================================================================
// Products API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeProductCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    name: JString<'local>,
    sku: JString<'local>,
    price: jdouble,
    description: JString<'local>,
) -> JObject<'local> {
    let name_str = get_string(&mut env, &name);
    let sku_str = get_string(&mut env, &sku);
    let desc_str = get_string(&mut env, &description);
    let price_decimal = Decimal::try_from(price).unwrap_or_default();

    let result = use_handle(ptr, |commerce| {
        commerce
            .products()
            .create(CreateProduct {
                name: name_str,
                description: if desc_str.is_empty() { None } else { Some(desc_str) },
                variants: Some(vec![CreateProductVariant {
                    sku: sku_str,
                    price: price_decimal,
                    is_default: Some(true),
                    ..Default::default()
                }]),
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(product) => to_json_string(&env, &product),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeProductGet<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid UUID");
            return JObject::null();
        }
    };

    let result =
        use_handle(ptr, |commerce| commerce.products().get(uuid.into()).map_err(|e| e.to_string()));

    match result {
        Ok(Some(product)) => to_json_string(&env, &product),
        Ok(None) => JObject::null(),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeProductList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.products().list(ProductFilter::default()).map_err(|e| e.to_string())
    });

    match result {
        Ok(products) => to_json_string(&env, &products),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Orders API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeOrderCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    customer_id: JString<'local>,
    items_json: JString<'local>,
    currency: JString<'local>,
) -> JObject<'local> {
    let customer_id_str = get_string(&mut env, &customer_id);
    let items_str = get_string(&mut env, &items_json);
    let currency_str = get_string(&mut env, &currency);

    let customer_uuid = match uuid::Uuid::parse_str(&customer_id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid customer UUID");
            return JObject::null();
        }
    };

    let items = match parse_order_items(&items_str) {
        Ok(i) => i,
        Err(e) => {
            throw_exception(&mut env, &e);
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce
            .orders()
            .create(CreateOrder {
                customer_id: customer_uuid.into(),
                items,
                currency: Some(currency_str.parse().unwrap_or_default()),
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(order) => to_json_string(&env, &order),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeOrderShip<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.orders().ship(uuid.into(), None).map_err(|e| e.to_string())
    });

    match result {
        Ok(order) => to_json_string(&env, &order),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeOrderCancel<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.orders().cancel(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(order) => to_json_string(&env, &order),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeOrderGet<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid UUID");
            return JObject::null();
        }
    };

    let result =
        use_handle(ptr, |commerce| commerce.orders().get(uuid.into()).map_err(|e| e.to_string()));

    match result {
        Ok(Some(order)) => to_json_string(&env, &order),
        Ok(None) => JObject::null(),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeOrderList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.orders().list(OrderFilter::default()).map_err(|e| e.to_string())
    });

    match result {
        Ok(orders) => to_json_string(&env, &orders),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeOrderUpdateStatus<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
    status: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let status_str = get_string(&mut env, &status);

    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid UUID");
            return JObject::null();
        }
    };

    let order_status = match status_str.to_lowercase().as_str() {
        "pending" => OrderStatus::Pending,
        "confirmed" => OrderStatus::Confirmed,
        "processing" => OrderStatus::Processing,
        "shipped" => OrderStatus::Shipped,
        "delivered" => OrderStatus::Delivered,
        "cancelled" => OrderStatus::Cancelled,
        "refunded" => OrderStatus::Refunded,
        _ => {
            throw_exception(&mut env, "Invalid order status");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.orders().update_status(uuid.into(), order_status).map_err(|e| e.to_string())
    });

    match result {
        Ok(order) => to_json_string(&env, &order),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Inventory API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeInventoryCreateItem<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    sku: JString<'local>,
    name: JString<'local>,
    initial_quantity: jdouble,
) -> JObject<'local> {
    let sku_str = get_string(&mut env, &sku);
    let name_str = get_string(&mut env, &name);
    let qty = Decimal::try_from(initial_quantity).ok();

    let result = use_handle(ptr, |commerce| {
        commerce
            .inventory()
            .create_item(CreateInventoryItem {
                sku: sku_str,
                name: name_str,
                initial_quantity: qty,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(item) => {
            let payload = serde_json::json!({
                "id": item.id.to_string(),
                "sku": item.sku,
                "name": item.name,
                "description": item.description,
                "unit_of_measure": item.unit_of_measure,
                "created_at": item.created_at,
                "updated_at": item.updated_at,
            });
            to_json_string(&env, &payload)
        }
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeInventoryAdjust<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    sku: JString<'local>,
    quantity_delta: jdouble,
    reason: JString<'local>,
) -> jint {
    let sku_str = get_string(&mut env, &sku);
    let reason_str = get_string(&mut env, &reason);
    let delta = Decimal::try_from(quantity_delta).unwrap_or_default();

    let result = use_handle(ptr, |commerce| {
        commerce.inventory().adjust(&sku_str, delta, &reason_str).map_err(|e| e.to_string())
    });

    match result {
        Ok(_) => 1,
        Err(e) => {
            throw_exception(&mut env, &e);
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeInventoryGetLevel<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    sku: JString<'local>,
) -> JObject<'local> {
    let sku_str = get_string(&mut env, &sku);

    let result = use_handle(ptr, |commerce| {
        commerce.inventory().get_stock(&sku_str).map_err(|e| e.to_string())
    });

    match result {
        Ok(Some(level)) => {
            let location_id =
                level.locations.first().map(|location| location.location_id.to_string());
            let sku = level.sku.clone();
            let payload = serde_json::json!({
                "id": sku,
                "inventory_item_id": level.sku,
                "location_id": location_id,
                "available": level.total_available,
                "reserved": level.total_allocated,
                "incoming": null,
            });
            to_json_string(&env, &payload)
        }
        Ok(None) => JObject::null(),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Carts API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCartCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    customer_id: JString<'local>,
    currency: JString<'local>,
) -> JObject<'local> {
    let customer_id_str = get_string(&mut env, &customer_id);
    let currency_str = get_string(&mut env, &currency);

    let customer_uuid = if customer_id_str.is_empty() {
        None
    } else {
        match uuid::Uuid::parse_str(&customer_id_str) {
            Ok(u) => Some(u),
            Err(_) => {
                throw_exception(&mut env, "Invalid customer UUID");
                return JObject::null();
            }
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce
            .carts()
            .create(CreateCart {
                customer_id: customer_uuid.map(Into::into),
                currency: if currency_str.is_empty() { None } else { currency_str.parse().ok() },
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(cart) => to_json_string(&env, &cart),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCartAddItem<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    cart_id: JString<'local>,
    variant_id: JString<'local>,
    quantity: jint,
) -> JObject<'local> {
    let cart_id_str = get_string(&mut env, &cart_id);
    let variant_id_str = get_string(&mut env, &variant_id);

    let cart_uuid = match uuid::Uuid::parse_str(&cart_id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid cart UUID");
            return JObject::null();
        }
    };

    let variant_uuid = match uuid::Uuid::parse_str(&variant_id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid variant UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce
            .carts()
            .add_item(
                cart_uuid.into(),
                AddCartItem { variant_id: Some(variant_uuid), quantity, ..Default::default() },
            )
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(cart) => to_json_string(&env, &cart),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCartGet<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    cart_id: JString<'local>,
) -> JObject<'local> {
    let cart_id_str = get_string(&mut env, &cart_id);

    let cart_uuid = match uuid::Uuid::parse_str(&cart_id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid cart UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.carts().get(cart_uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(Some(cart)) => to_json_string(&env, &cart),
        Ok(None) => JObject::null(),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Returns API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeReturnCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    order_id: JString<'local>,
    reason: JString<'local>,
    notes: JString<'local>,
) -> JObject<'local> {
    let order_id_str = get_string(&mut env, &order_id);
    let reason_str = get_string(&mut env, &reason);
    let notes_str = get_string(&mut env, &notes);

    let order_uuid = match uuid::Uuid::parse_str(&order_id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid order UUID");
            return JObject::null();
        }
    };

    let return_reason = match reason_str.to_lowercase().as_str() {
        "defective" => ReturnReason::Defective,
        "wrong_item" | "wrongitem" => ReturnReason::WrongItem,
        "not_as_described" | "notasdescribed" => ReturnReason::NotAsDescribed,
        "changed_mind" | "changedmind" => ReturnReason::ChangedMind,
        "arrived_late" | "arrivedlate" | "damaged" => ReturnReason::Damaged,
        _ => ReturnReason::Other,
    };

    let notes = if notes_str.is_empty() { None } else { Some(notes_str) };

    let result = use_handle(ptr, |commerce| {
        let order = commerce.orders().get(order_uuid.into()).map_err(|e| e.to_string())?;
        let order = order.ok_or_else(|| format!("Order not found: {}", order_uuid))?;
        let items: Vec<CreateReturnItem> = order
            .items
            .iter()
            .map(|item| CreateReturnItem {
                order_item_id: item.id,
                quantity: item.quantity,
                condition: None,
            })
            .collect();
        if items.is_empty() {
            return Err("Return must have at least one item".to_string());
        }
        commerce
            .returns()
            .create(CreateReturn {
                order_id: order_uuid.into(),
                reason: return_reason,
                notes,
                items,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(ret) => to_json_string(&env, &ret),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeReturnList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.returns().list(Default::default()).map_err(|e| e.to_string())
    });

    match result {
        Ok(returns) => to_json_string(&env, &returns),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeReturnGet<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid return UUID");
            return JObject::null();
        }
    };

    let result =
        use_handle(ptr, |commerce| commerce.returns().get(uuid.into()).map_err(|e| e.to_string()));

    match result {
        Ok(Some(ret)) => to_json_string(&env, &ret),
        Ok(None) => JObject::null(),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeReturnApprove<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid return UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.returns().approve(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(ret) => to_json_string(&env, &ret),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeReturnReject<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
    reason: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let reason_str = get_string(&mut env, &reason);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid return UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.returns().reject(uuid.into(), &reason_str).map_err(|e| e.to_string())
    });

    match result {
        Ok(ret) => to_json_string(&env, &ret),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeReturnComplete<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid return UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.returns().complete(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(ret) => to_json_string(&env, &ret),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Payments API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativePaymentCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    order_id: JString<'local>,
    amount: jdouble,
    currency: JString<'local>,
    method: JString<'local>,
) -> JObject<'local> {
    let order_id_str = get_string(&mut env, &order_id);
    let currency_str = get_string(&mut env, &currency);
    let method_str = get_string(&mut env, &method);
    let amount_decimal = Decimal::try_from(amount).unwrap_or_default();

    let order_uuid = match uuid::Uuid::parse_str(&order_id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid order UUID");
            return JObject::null();
        }
    };

    let payment_method = match method_str.to_lowercase().as_str() {
        "credit_card" | "creditcard" => PaymentMethodType::CreditCard,
        "debit_card" | "debitcard" => PaymentMethodType::DebitCard,
        "bank_transfer" | "banktransfer" => PaymentMethodType::BankTransfer,
        "paypal" => PaymentMethodType::PayPal,
        "apple_pay" | "applepay" => PaymentMethodType::ApplePay,
        "google_pay" | "googlepay" => PaymentMethodType::GooglePay,
        "crypto" => PaymentMethodType::Crypto,
        _ => PaymentMethodType::Other,
    };

    let result = use_handle(ptr, |commerce| {
        commerce
            .payments()
            .create(CreatePayment {
                order_id: Some(order_uuid.into()),
                amount: amount_decimal,
                currency: Some(currency_str.parse().unwrap_or_default()),
                payment_method,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(payment) => to_json_string(&env, &payment),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativePaymentGet<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid payment UUID");
            return JObject::null();
        }
    };

    let result =
        use_handle(ptr, |commerce| commerce.payments().get(uuid.into()).map_err(|e| e.to_string()));

    match result {
        Ok(Some(payment)) => to_json_string(&env, &payment),
        Ok(None) => JObject::null(),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativePaymentList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.payments().list(PaymentFilter::default()).map_err(|e| e.to_string())
    });

    match result {
        Ok(payments) => to_json_string(&env, &payments),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Analytics API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeAnalyticsSalesSummary<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    period: JString<'local>,
) -> JObject<'local> {
    let period_str = get_string(&mut env, &period);

    let time_period = match period_str.to_lowercase().as_str() {
        "today" => TimePeriod::Today,
        "week" | "last_7_days" => TimePeriod::Last7Days,
        "month" | "this_month" => TimePeriod::ThisMonth,
        "quarter" | "this_quarter" => TimePeriod::ThisQuarter,
        "year" | "this_year" => TimePeriod::ThisYear,
        "all" | "all_time" => TimePeriod::AllTime,
        _ => TimePeriod::ThisMonth,
    };

    let result = use_handle(ptr, |commerce| {
        commerce
            .analytics()
            .sales_summary(AnalyticsQuery { period: Some(time_period), ..Default::default() })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(summary) => to_json_string(&env, &summary),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeAnalyticsTopProducts<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    limit: jint,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce
            .analytics()
            .top_products(AnalyticsQuery { limit: Some(limit as u32), ..Default::default() })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(products) => to_json_string(&env, &products),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeAnalyticsTopCustomers<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    limit: jint,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce
            .analytics()
            .top_customers(AnalyticsQuery { limit: Some(limit as u32), ..Default::default() })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(customers) => to_json_string(&env, &customers),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Shipments API
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeShipmentCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    order_id: JString<'local>,
    recipient_name: JString<'local>,
    shipping_address: JString<'local>,
    carrier: JString<'local>,
) -> JObject<'local> {
    let order_id_str = get_string(&mut env, &order_id);
    let recipient_name_str = get_string(&mut env, &recipient_name);
    let shipping_address_str = get_string(&mut env, &shipping_address);
    let carrier_str = get_string(&mut env, &carrier);

    let order_uuid = match uuid::Uuid::parse_str(&order_id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid order UUID");
            return JObject::null();
        }
    };

    let carrier_opt = if carrier_str.is_empty() {
        None
    } else {
        Some(match carrier_str.to_lowercase().as_str() {
            "ups" => ShippingCarrier::Ups,
            "fedex" => ShippingCarrier::FedEx,
            "usps" => ShippingCarrier::Usps,
            "dhl" => ShippingCarrier::Dhl,
            _ => ShippingCarrier::Other,
        })
    };

    let result = use_handle(ptr, |commerce| {
        commerce
            .shipments()
            .create(CreateShipment {
                order_id: order_uuid.into(),
                recipient_name: recipient_name_str,
                shipping_address: shipping_address_str,
                carrier: carrier_opt,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(shipment) => to_json_string(&env, &shipment),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeShipmentGet<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);

    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid shipment UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.shipments().get(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(Some(shipment)) => to_json_string(&env, &shipment),
        Ok(None) => JObject::null(),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeShipmentList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.shipments().list(Default::default()).map_err(|e| e.to_string())
    });

    match result {
        Ok(shipments) => to_json_string(&env, &shipments),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeShipmentShip<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
    tracking_number: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);
    let tracking_str = get_string(&mut env, &tracking_number);

    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid shipment UUID");
            return JObject::null();
        }
    };

    let tracking = if tracking_str.is_empty() { None } else { Some(tracking_str) };

    let result = use_handle(ptr, |commerce| {
        commerce.shipments().ship(uuid.into(), tracking).map_err(|e| e.to_string())
    });

    match result {
        Ok(shipment) => to_json_string(&env, &shipment),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeShipmentInTransit<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);

    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid shipment UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.shipments().mark_in_transit(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(shipment) => to_json_string(&env, &shipment),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeShipmentOutForDelivery<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);

    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid shipment UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.shipments().mark_out_for_delivery(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(shipment) => to_json_string(&env, &shipment),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeShipmentDeliver<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);

    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid shipment UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.shipments().mark_delivered(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(shipment) => to_json_string(&env, &shipment),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeShipmentCancel<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    id: JString<'local>,
) -> JObject<'local> {
    let id_str = get_string(&mut env, &id);

    let uuid = match uuid::Uuid::parse_str(&id_str) {
        Ok(u) => u,
        Err(_) => {
            throw_exception(&mut env, "Invalid shipment UUID");
            return JObject::null();
        }
    };

    let result = use_handle(ptr, |commerce| {
        commerce.shipments().cancel(uuid.into()).map_err(|e| e.to_string())
    });

    match result {
        Ok(shipment) => to_json_string(&env, &shipment),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Quality Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeQualityCreateInspection<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    reference_type: JString<'local>,
    reference_id: JString<'local>,
    inspection_type: JString<'local>,
) -> JObject<'local> {
    let ref_type = get_string(&mut env, &reference_type);
    let ref_id = get_string(&mut env, &reference_id);
    let insp_type_str = get_string(&mut env, &inspection_type);

    let result = use_handle(ptr, |commerce| {
        let itype = match insp_type_str.to_lowercase().as_str() {
            "incoming" => InspectionType::Incoming,
            "receiving" => InspectionType::Receiving,
            "in_process" => InspectionType::InProcess,
            "final" => InspectionType::Final,
            _ => InspectionType::Incoming,
        };
        let uuid = ref_id.parse().map_err(|_| "Invalid UUID".to_string())?;
        commerce
            .quality()
            .create_inspection(CreateInspection {
                reference_type: ref_type,
                reference_id: uuid,
                inspection_type: itype,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(insp) => to_json_string(&env, &insp),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeQualityListInspections<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.quality().list_inspections(Default::default()).map_err(|e| e.to_string())
    });
    match result {
        Ok(list) => to_json_string(&env, &list),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Warehouse Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeWarehouseCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    code: JString<'local>,
    name: JString<'local>,
) -> JObject<'local> {
    let code_str = get_string(&mut env, &code);
    let name_str = get_string(&mut env, &name);

    let result = use_handle(ptr, |commerce| {
        commerce
            .warehouse()
            .create_warehouse(CreateWarehouse {
                code: code_str,
                name: name_str,
                warehouse_type: WarehouseType::Distribution,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(wh) => to_json_string(&env, &wh),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeWarehouseList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.warehouse().list_warehouses(Default::default()).map_err(|e| e.to_string())
    });
    match result {
        Ok(list) => to_json_string(&env, &list),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeWarehouseCreateLocation<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    warehouse_id: jint,
    code: JString<'local>,
) -> JObject<'local> {
    let code_str = get_string(&mut env, &code);

    let result = use_handle(ptr, |commerce| {
        commerce
            .warehouse()
            .create_location(CreateLocation {
                warehouse_id,
                code: Some(code_str),
                location_type: LocationType::Bulk,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(loc) => to_json_string(&env, &loc),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Lots Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeLotsCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    sku: JString<'local>,
    lot_number: JString<'local>,
    quantity: jdouble,
) -> JObject<'local> {
    let sku_str = get_string(&mut env, &sku);
    let lot_str = get_string(&mut env, &lot_number);

    let result = use_handle(ptr, |commerce| {
        commerce
            .lots()
            .create(CreateLot {
                sku: sku_str,
                lot_number: Some(lot_str),
                quantity: decimal_from_f64(quantity, "quantity")?,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(lot) => to_json_string(&env, &lot),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeLotsList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.lots().list(Default::default()).map_err(|e| e.to_string())
    });
    match result {
        Ok(list) => to_json_string(&env, &list),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Serial Numbers Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeSerialsCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    sku: JString<'local>,
    serial: JString<'local>,
) -> JObject<'local> {
    let sku_str = get_string(&mut env, &sku);
    let serial_str = get_string(&mut env, &serial);

    let result = use_handle(ptr, |commerce| {
        commerce
            .serials()
            .create(CreateSerialNumber {
                sku: sku_str,
                serial: Some(serial_str),
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(sn) => to_json_string(&env, &sn),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeSerialsList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.serials().list(Default::default()).map_err(|e| e.to_string())
    });
    match result {
        Ok(list) => to_json_string(&env, &list),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Accounts Payable Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeApCreateBill<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    supplier_id: JString<'local>,
    amount: jdouble,
) -> JObject<'local> {
    let supplier = get_string(&mut env, &supplier_id);

    let result = use_handle(ptr, |commerce| {
        let sup_uuid = supplier.parse().map_err(|_| "Invalid UUID".to_string())?;
        commerce
            .accounts_payable()
            .create_bill(CreateBill {
                supplier_id: sup_uuid,
                due_date: chrono::Utc::now() + chrono::Duration::days(30),
                items: vec![CreateBillItem {
                    description: "Items".into(),
                    quantity: Decimal::ONE,
                    unit_price: decimal_from_f64(amount, "amount")?,
                    ..Default::default()
                }],
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(bill) => to_json_string(&env, &bill),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeApListBills<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.accounts_payable().list_bills(Default::default()).map_err(|e| e.to_string())
    });
    match result {
        Ok(list) => to_json_string(&env, &list),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeApAgingSummary<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.accounts_payable().get_aging_summary().map_err(|e| e.to_string())
    });
    match result {
        Ok(summary) => to_json_string(&env, &summary),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Accounts Receivable Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeArAgingSummary<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.accounts_receivable().get_aging_summary().map_err(|e| e.to_string())
    });
    match result {
        Ok(summary) => to_json_string(&env, &summary),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeArGetDso<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    days: jint,
) -> jdouble {
    let result = use_handle(ptr, |commerce| {
        commerce.accounts_receivable().get_dso(days).map_err(|e| e.to_string())
    });
    match result {
        Ok(dso) => match to_f64_result(dso, "dso") {
            Ok(value) => value,
            Err(e) => {
                throw_exception(&mut env, &e);
                0.0
            }
        },
        Err(_) => 0.0,
    }
}

// =============================================================================
// Cost Accounting Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCostSetItemCost<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    sku: JString<'local>,
    standard_cost: jdouble,
) -> JObject<'local> {
    let sku_str = get_string(&mut env, &sku);

    let result = use_handle(ptr, |commerce| {
        commerce
            .cost_accounting()
            .set_item_cost(SetItemCost {
                sku: sku_str,
                standard_cost: Some(decimal_from_f64(standard_cost, "standard_cost")?),
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(cost) => to_json_string(&env, &cost),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCostGetItemCost<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    sku: JString<'local>,
) -> JObject<'local> {
    let sku_str = get_string(&mut env, &sku);

    let result = use_handle(ptr, |commerce| {
        commerce.cost_accounting().get_item_cost(&sku_str).map_err(|e| e.to_string())
    });

    match result {
        Ok(Some(cost)) => to_json_string(&env, &cost),
        _ => JObject::null(),
    }
}

// =============================================================================
// Credit Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCreditCreateAccount<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    customer_id: JString<'local>,
    credit_limit: jdouble,
) -> JObject<'local> {
    let cust = get_string(&mut env, &customer_id);

    let result = use_handle(ptr, |commerce| {
        let cust_uuid = cust.parse().map_err(|_| "Invalid UUID".to_string())?;
        commerce
            .credit()
            .create_credit_account(CreateCreditAccount {
                customer_id: cust_uuid,
                credit_limit: decimal_from_f64(credit_limit, "credit_limit")?,
                ..Default::default()
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(acct) => to_json_string(&env, &acct),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeCreditCheck<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    customer_id: JString<'local>,
    amount: jdouble,
) -> jint {
    let cust = get_string(&mut env, &customer_id);

    let result = use_handle(ptr, |commerce| {
        let cust_uuid = cust.parse().map_err(|_| "Invalid UUID".to_string())?;
        commerce
            .credit()
            .check_credit(cust_uuid, decimal_from_f64(amount, "amount")?)
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(check) => {
            if check.approved {
                1
            } else {
                0
            }
        }
        Err(_) => 0,
    }
}

// =============================================================================
// Backorder Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeBackorderCreate<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    order_id: JString<'local>,
    customer_id: JString<'local>,
    sku: JString<'local>,
    quantity: jdouble,
) -> JObject<'local> {
    let ord = get_string(&mut env, &order_id);
    let cust = get_string(&mut env, &customer_id);
    let sku_str = get_string(&mut env, &sku);

    let result = use_handle(ptr, |commerce| {
        let ord_uuid = ord.parse().map_err(|_| "Invalid order UUID".to_string())?;
        let cust_uuid = cust.parse().map_err(|_| "Invalid customer UUID".to_string())?;
        commerce
            .backorder()
            .create_backorder(CreateBackorder {
                order_id: ord_uuid,
                customer_id: cust_uuid,
                sku: sku_str,
                quantity: decimal_from_f64(quantity, "quantity")?,
                priority: Some(BackorderPriority::Normal),
                order_line_id: None,
                expected_date: None,
                promised_date: None,
                source_location_id: None,
                notes: None,
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(bo) => to_json_string(&env, &bo),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeBackorderList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce.backorder().list_backorders(Default::default()).map_err(|e| e.to_string())
    });
    match result {
        Ok(list) => to_json_string(&env, &list),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// General Ledger Module
// =============================================================================

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeGlCreateAccount<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    account_number: JString<'local>,
    name: JString<'local>,
    account_type: JString<'local>,
) -> JObject<'local> {
    let num = get_string(&mut env, &account_number);
    let name_str = get_string(&mut env, &name);
    let type_str = get_string(&mut env, &account_type);

    let result = use_handle(ptr, |commerce| {
        let acct_type = match type_str.to_lowercase().as_str() {
            "asset" => AccountType::Asset,
            "liability" => AccountType::Liability,
            "equity" => AccountType::Equity,
            "revenue" => AccountType::Revenue,
            _ => AccountType::Expense,
        };
        commerce
            .general_ledger()
            .create_account(CreateGlAccount {
                account_number: num,
                name: name_str,
                account_type: acct_type,
                description: None,
                account_sub_type: None,
                parent_account_id: None,
                is_header: None,
                is_posting: Some(true),
                currency: None,
            })
            .map_err(|e| e.to_string())
    });

    match result {
        Ok(acct) => to_json_string(&env, &acct),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeGlTrialBalance<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
) -> JObject<'local> {
    let result = use_handle(ptr, |commerce| {
        commerce
            .general_ledger()
            .get_trial_balance(chrono::Utc::now().date_naive())
            .map_err(|e| e.to_string())
    });
    match result {
        Ok(tb) => to_json_string(&env, &tb),
        Err(e) => {
            throw_exception(&mut env, &e);
            JObject::null()
        }
    }
}

// =============================================================================
// Cross-binding crypto primitives
// =============================================================================
//
// Thin JNI wrappers over the `stateset-crypto` Rust crate so the Kotlin
// binding can verify the language-neutral test corpus at
// `bindings/test-vectors/v1.json`. Counterparts:
//   - Rust:   crates/stateset-crypto/tests/cross_binding_vectors.rs
//   - Node:   bindings/node/test/cross-binding-vectors.js
//   - Python: bindings/python/tests/test_cross_binding_vectors.py
//   - Go:     bindings/go/stateset/crypto_test.go
//   - WASM:   bindings/wasm/test/cross-binding-vectors.js
//   - Java:   bindings/java/java/src/test/java/com/stateset/embedded/CryptoVectorTests.java
//
// Errors throw `com/stateset/embedded/StateSetException` (the exception
// class declared in `bindings/kotlin/kotlin/src/main/kotlin/com/stateset/embedded/StateSetCommerce.kt`).

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_Crypto_nativeJcsCanonicalize<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    json: JString<'local>,
) -> jni::objects::JByteArray<'local> {
    let s = get_string(&mut env, &json);
    let value: serde_json::Value = match serde_json::from_str(&s) {
        Ok(v) => v,
        Err(e) => {
            throw_exception(&mut env, &format!("invalid JSON: {e}"));
            return jni::objects::JByteArray::default();
        }
    };
    let canonical = match ::stateset_crypto::canonicalize::canonicalize_json_bytes(&value) {
        Ok(b) => b,
        Err(e) => {
            throw_exception(&mut env, &format!("canonicalize: {e}"));
            return jni::objects::JByteArray::default();
        }
    };
    match env.byte_array_from_slice(&canonical) {
        Ok(arr) => arr,
        Err(e) => {
            throw_exception(&mut env, &format!("byte_array_from_slice: {e}"));
            jni::objects::JByteArray::default()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_Crypto_nativePayloadPlainHash<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    json: JString<'local>,
    salt: jni::objects::JByteArray<'local>,
) -> jni::objects::JByteArray<'local> {
    let s = get_string(&mut env, &json);
    let value: serde_json::Value = match serde_json::from_str(&s) {
        Ok(v) => v,
        Err(e) => {
            throw_exception(&mut env, &format!("invalid JSON: {e}"));
            return jni::objects::JByteArray::default();
        }
    };
    let salt_arr = if salt.is_null() {
        None
    } else {
        let bytes_i8 = match env.convert_byte_array(&salt) {
            Ok(b) => b,
            Err(e) => {
                throw_exception(&mut env, &format!("convert_byte_array: {e}"));
                return jni::objects::JByteArray::default();
            }
        };
        if bytes_i8.len() != 16 {
            throw_exception(
                &mut env,
                &format!("salt must be exactly 16 bytes, got {}", bytes_i8.len()),
            );
            return jni::objects::JByteArray::default();
        }
        let mut buf = [0_u8; 16];
        for (i, b) in bytes_i8.iter().enumerate() {
            buf[i] = *b;
        }
        Some(buf)
    };
    let digest =
        match ::stateset_crypto::hash::compute_payload_plain_hash(&value, salt_arr.as_ref()) {
            Ok(d) => d,
            Err(e) => {
                throw_exception(&mut env, &format!("payload_plain_hash: {e}"));
                return jni::objects::JByteArray::default();
            }
        };
    match env.byte_array_from_slice(&digest) {
        Ok(arr) => arr,
        Err(e) => {
            throw_exception(&mut env, &format!("byte_array_from_slice: {e}"));
            jni::objects::JByteArray::default()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_Crypto_nativeMerkleRoot<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    leaves: jni::objects::JObjectArray<'local>,
) -> jni::objects::JByteArray<'local> {
    let len = match env.get_array_length(&leaves) {
        Ok(n) => n,
        Err(e) => {
            throw_exception(&mut env, &format!("get_array_length: {e}"));
            return jni::objects::JByteArray::default();
        }
    };
    let mut typed: Vec<[u8; 32]> = Vec::with_capacity(len as usize);
    for i in 0..len {
        let leaf_obj = match env.get_object_array_element(&leaves, i) {
            Ok(o) => o,
            Err(e) => {
                throw_exception(&mut env, &format!("get leaf {i}: {e}"));
                return jni::objects::JByteArray::default();
            }
        };
        let leaf_arr: jni::objects::JByteArray<'_> = leaf_obj.into();
        let leaf_bytes = match env.convert_byte_array(&leaf_arr) {
            Ok(b) => b,
            Err(e) => {
                throw_exception(&mut env, &format!("convert leaf {i}: {e}"));
                return jni::objects::JByteArray::default();
            }
        };
        if leaf_bytes.len() != 32 {
            throw_exception(
                &mut env,
                &format!("leaf {i} must be 32 bytes, got {}", leaf_bytes.len()),
            );
            return jni::objects::JByteArray::default();
        }
        let mut buf = [0_u8; 32];
        for (j, b) in leaf_bytes.iter().enumerate() {
            buf[j] = *b;
        }
        typed.push(buf);
    }
    let root = ::stateset_crypto::merkle::compute_merkle_root(&typed);
    match env.byte_array_from_slice(&root) {
        Ok(arr) => arr,
        Err(e) => {
            throw_exception(&mut env, &format!("byte_array_from_slice: {e}"));
            jni::objects::JByteArray::default()
        }
    }
}

// =============================================================================
// Governed Trust Kernel & Host Effects (JNI)
// =============================================================================

fn execute_kernel_command_json(
    ptr: jlong,
    command_json: &str,
    policy_json: &str,
) -> Result<String, String> {
    let command: serde_json::Value = serde_json::from_str(command_json)
        .map_err(|e| format!("Invalid kernel command JSON: {e}"))?;
    let policy: stateset_core::KernelPolicy = serde_json::from_str(policy_json)
        .map_err(|e| format!("Invalid kernel policy JSON: {e}"))?;
    let receipt = use_handle(ptr, |commerce| {
        commerce
            .execute_kernel_command(command, policy)
            .map_err(|e| format!("Kernel execution failed: {e}"))
    })?;
    serde_json::to_string(&receipt).map_err(|e| format!("Failed to serialize receipt: {e}"))
}

fn begin_kernel_host_effect_json(
    ptr: jlong,
    command_json: &str,
    policy_json: &str,
) -> Result<String, String> {
    let command: stateset_core::CommandEnvelope<stateset_core::HostEffectIntent> =
        serde_json::from_str(command_json)
            .map_err(|e| format!("Invalid host-effect command JSON: {e}"))?;
    let policy: stateset_core::KernelPolicy = serde_json::from_str(policy_json)
        .map_err(|e| format!("Invalid kernel policy JSON: {e}"))?;
    let begun = use_handle(ptr, |commerce| {
        commerce
            .begin_kernel_host_effect(&command, policy)
            .map_err(|e| format!("Host-effect begin failed: {e}"))
    })?;
    serde_json::to_string(&begun).map_err(|e| format!("Failed to serialize begin response: {e}"))
}

fn finish_kernel_host_effect_json(
    ptr: jlong,
    command_json: &str,
    policy_json: &str,
    confirmation_json: &str,
) -> Result<String, String> {
    let command: stateset_core::CommandEnvelope<stateset_core::HostEffectIntent> =
        serde_json::from_str(command_json)
            .map_err(|e| format!("Invalid host-effect command JSON: {e}"))?;
    let policy: stateset_core::KernelPolicy = serde_json::from_str(policy_json)
        .map_err(|e| format!("Invalid kernel policy JSON: {e}"))?;
    let confirmation: stateset_core::HostEffectFinish = serde_json::from_str(confirmation_json)
        .map_err(|e| format!("Invalid host-effect finish JSON: {e}"))?;
    let receipt = use_handle(ptr, |commerce| {
        commerce
            .finish_kernel_host_effect(&command, policy, &confirmation)
            .map_err(|e| format!("Host-effect finish failed: {e}"))
    })?;
    serde_json::to_string(&receipt).map_err(|e| format!("Failed to serialize receipt: {e}"))
}

fn reconcile_kernel_host_effect_json(
    ptr: jlong,
    command_json: &str,
    policy_json: &str,
) -> Result<String, String> {
    let command: stateset_core::CommandEnvelope<stateset_core::ReconcileHostEffect> =
        serde_json::from_str(command_json)
            .map_err(|e| format!("Invalid host-effect reconcile JSON: {e}"))?;
    let policy: stateset_core::KernelPolicy = serde_json::from_str(policy_json)
        .map_err(|e| format!("Invalid kernel policy JSON: {e}"))?;
    let receipt = use_handle(ptr, |commerce| {
        commerce
            .reconcile_kernel_host_effect(&command, policy)
            .map_err(|e| format!("Host-effect reconcile failed: {e}"))
    })?;
    serde_json::to_string(&receipt).map_err(|e| format!("Failed to serialize receipt: {e}"))
}

fn jstring_result<'local>(
    env: &mut JNIEnv<'local>,
    result: Result<String, String>,
) -> JString<'local> {
    match result {
        Ok(json) => match env.new_string(json) {
            Ok(s) => s,
            Err(e) => {
                throw_exception(env, &format!("new_string: {e}"));
                JString::default()
            }
        },
        Err(msg) => {
            throw_exception(env, &msg);
            JString::default()
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeExecuteKernelCommand<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    command_json: JString<'local>,
    policy_json: JString<'local>,
) -> JString<'local> {
    let cmd = get_string(&mut env, &command_json);
    let pol = get_string(&mut env, &policy_json);
    jstring_result(&mut env, execute_kernel_command_json(ptr, &cmd, &pol))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeBeginKernelHostEffect<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    command_json: JString<'local>,
    policy_json: JString<'local>,
) -> JString<'local> {
    let cmd = get_string(&mut env, &command_json);
    let pol = get_string(&mut env, &policy_json);
    jstring_result(&mut env, begin_kernel_host_effect_json(ptr, &cmd, &pol))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeFinishKernelHostEffect<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    command_json: JString<'local>,
    policy_json: JString<'local>,
    confirmation_json: JString<'local>,
) -> JString<'local> {
    let cmd = get_string(&mut env, &command_json);
    let pol = get_string(&mut env, &policy_json);
    let conf = get_string(&mut env, &confirmation_json);
    jstring_result(&mut env, finish_kernel_host_effect_json(ptr, &cmd, &pol, &conf))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeReconcileKernelHostEffect<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    command_json: JString<'local>,
    policy_json: JString<'local>,
) -> JString<'local> {
    let cmd = get_string(&mut env, &command_json);
    let pol = get_string(&mut env, &policy_json);
    jstring_result(&mut env, reconcile_kernel_host_effect_json(ptr, &cmd, &pol))
}

fn export_state_proof_json(ptr: jlong, store_id: Option<&str>) -> Result<String, String> {
    let proof = use_handle(ptr, |commerce| {
        commerce.export_verifiable_state_proof(store_id).map_err(|e| e.to_string())
    })?;
    serde_json::to_string(&proof).map_err(|e| format!("State proof serialization failed: {e}"))
}

fn export_signed_state_proof_json(
    ptr: jlong,
    signer_id: &str,
    signing_key_seed_hex: &str,
    store_id: Option<&str>,
) -> Result<String, String> {
    let (public_key_hex, signed_state_proof) = use_handle(ptr, |commerce| {
        commerce
            .export_signed_state_proof_ed25519_hex(
                store_id,
                signer_id.to_owned(),
                signing_key_seed_hex,
            )
            .map_err(|e| e.to_string())
    })?;
    serde_json::to_string(&serde_json::json!({
        "public_key_hex": public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| format!("Signed state proof serialization failed: {e}"))
}

fn export_signed_state_proof_mldsa87_json(
    ptr: jlong,
    signer_id: &str,
    mldsa87_seed_hex: &str,
    store_id: Option<&str>,
) -> Result<String, String> {
    let (public_key_hex, signed_state_proof) = use_handle(ptr, |commerce| {
        commerce
            .export_signed_state_proof_mldsa87_hex(store_id, signer_id.to_owned(), mldsa87_seed_hex)
            .map_err(|e| e.to_string())
    })?;
    serde_json::to_string(&serde_json::json!({
        "public_key_hex": public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| format!("ML-DSA-87 state proof serialization failed: {e}"))
}

fn verify_state_proof_json(proof_json: &str) -> Result<String, String> {
    let proof =
        serde_json::from_str(proof_json).map_err(|e| format!("Invalid state proof JSON: {e}"))?;
    let report = stateset_embedded::KernelAudit::verify_state_proof(&proof);
    serde_json::to_string(&report).map_err(|e| format!("Verification serialization failed: {e}"))
}

fn verify_signed_state_proof_json(
    signed_json: &str,
    public_key_hex: &str,
) -> Result<String, String> {
    let signed = serde_json::from_str(signed_json)
        .map_err(|e| format!("Invalid signed state proof JSON: {e}"))?;
    let report =
        stateset_embedded::KernelAudit::verify_signed_state_proof_hex(&signed, public_key_hex)
            .map_err(|e| e.to_string())?;
    serde_json::to_string(&report).map_err(|e| format!("Verification serialization failed: {e}"))
}

fn verify_signed_state_proof_mldsa87_json(
    signed_json: &str,
    mldsa87_public_key_hex: &str,
) -> Result<String, String> {
    let signed = serde_json::from_str(signed_json)
        .map_err(|e| format!("Invalid signed state proof JSON: {e}"))?;
    let report = stateset_embedded::KernelAudit::verify_signed_state_proof_mldsa87_hex(
        &signed,
        mldsa87_public_key_hex,
    )
    .map_err(|e| e.to_string())?;
    serde_json::to_string(&report).map_err(|e| format!("Verification serialization failed: {e}"))
}

fn verify_quorum_state_proof_json(
    quorum_json: &str,
    trusted_keys_json: &str,
    required_threshold: jint,
) -> Result<String, String> {
    let threshold = usize::try_from(required_threshold)
        .map_err(|_| "required_threshold must be non-negative".to_owned())?;
    let quorum = serde_json::from_str(quorum_json)
        .map_err(|e| format!("Invalid quorum state proof JSON: {e}"))?;
    let trusted_keys: std::collections::BTreeMap<String, String> =
        serde_json::from_str(trusted_keys_json)
            .map_err(|e| format!("Invalid trusted keys JSON: {e}"))?;
    let report = stateset_embedded::KernelAudit::verify_quorum_state_proof_hex(
        &quorum,
        &trusted_keys,
        threshold,
    )
    .map_err(|e| e.to_string())?;
    serde_json::to_string(&report).map_err(|e| format!("Verification serialization failed: {e}"))
}

fn export_signed_state_proof_mldsa87_sha384_json(
    ptr: jlong,
    signer_id: &str,
    mldsa87_seed_hex: &str,
    store_id: Option<&str>,
) -> Result<String, String> {
    let (public_key_hex, signed_state_proof) = use_handle(ptr, |commerce| {
        commerce
            .export_signed_state_proof_mldsa87_sha384_hex(
                store_id,
                signer_id.to_owned(),
                mldsa87_seed_hex,
            )
            .map_err(|e| e.to_string())
    })?;
    serde_json::to_string(&serde_json::json!({
        "public_key_hex": public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| format!("ML-DSA-87 SHA-384 state proof serialization failed: {e}"))
}

fn export_signed_state_proof_hybrid_sha384_json(
    ptr: jlong,
    signer_id: &str,
    ed25519_seed_hex: &str,
    mldsa87_seed_hex: &str,
    store_id: Option<&str>,
) -> Result<String, String> {
    let (ed25519_public_key_hex, mldsa87_public_key_hex, signed_state_proof) =
        use_handle(ptr, |commerce| {
            commerce
                .export_signed_state_proof_hybrid_sha384_hex(
                    store_id,
                    signer_id.to_owned(),
                    ed25519_seed_hex,
                    mldsa87_seed_hex,
                )
                .map_err(|e| e.to_string())
        })?;
    serde_json::to_string(&serde_json::json!({
        "ed25519_public_key_hex": ed25519_public_key_hex,
        "mldsa87_public_key_hex": mldsa87_public_key_hex,
        "signed_state_proof": signed_state_proof,
    }))
    .map_err(|e| format!("Hybrid SHA-384 state proof serialization failed: {e}"))
}

fn verify_signed_state_proof_mldsa87_with_policy_json(
    signed_json: &str,
    mldsa87_public_key_hex: &str,
    policy: &str,
) -> Result<String, String> {
    let signed = serde_json::from_str(signed_json)
        .map_err(|e| format!("Invalid signed state proof JSON: {e}"))?;
    let parsed_policy: stateset_embedded::StateProofSecurityPolicy =
        policy.parse().map_err(|e| format!("Invalid security policy: {e}"))?;
    let report = stateset_embedded::KernelAudit::verify_signed_state_proof_mldsa87_hex_with_policy(
        &signed,
        mldsa87_public_key_hex,
        parsed_policy,
    )
    .map_err(|e| e.to_string())?;
    serde_json::to_string(&report).map_err(|e| format!("Verification serialization failed: {e}"))
}

fn verify_signed_state_proof_hybrid_with_policy_json(
    signed_json: &str,
    ed25519_public_key_hex: &str,
    mldsa87_public_key_hex: &str,
    policy: &str,
) -> Result<String, String> {
    let signed = serde_json::from_str(signed_json)
        .map_err(|e| format!("Invalid signed state proof JSON: {e}"))?;
    let parsed_policy: stateset_embedded::StateProofSecurityPolicy =
        policy.parse().map_err(|e| format!("Invalid security policy: {e}"))?;
    let report = stateset_embedded::KernelAudit::verify_signed_state_proof_hybrid_hex_with_policy(
        &signed,
        ed25519_public_key_hex,
        mldsa87_public_key_hex,
        parsed_policy,
    )
    .map_err(|e| e.to_string())?;
    serde_json::to_string(&report).map_err(|e| format!("Verification serialization failed: {e}"))
}

fn verify_quorum_state_proof_with_policy_json(
    quorum_json: &str,
    trusted_pqc_keys_json: &str,
    required_threshold: jint,
    policy: &str,
) -> Result<String, String> {
    let threshold = usize::try_from(required_threshold)
        .map_err(|_| "required_threshold must be non-negative".to_owned())?;
    let quorum = serde_json::from_str(quorum_json)
        .map_err(|e| format!("Invalid quorum state proof JSON: {e}"))?;
    let trusted_keys: std::collections::BTreeMap<String, stateset_embedded::QuorumTrustedKey> =
        serde_json::from_str(trusted_pqc_keys_json)
            .map_err(|e| format!("Invalid trusted_pqc_keys JSON: {e}"))?;
    let parsed_policy: stateset_embedded::StateProofSecurityPolicy =
        policy.parse().map_err(|e| format!("Invalid security policy: {e}"))?;
    let report = stateset_embedded::KernelAudit::verify_quorum_state_proof_with_policy(
        &quorum,
        &trusted_keys,
        threshold,
        parsed_policy,
    )
    .map_err(|e| e.to_string())?;
    serde_json::to_string(&report).map_err(|e| format!("Verification serialization failed: {e}"))
}

fn optional_jstring(env: &mut JNIEnv<'_>, value: &JString<'_>) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let s = get_string(env, value);
    if s.trim().is_empty() { None } else { Some(s) }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeExportStateProof<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    store_id: JString<'local>,
) -> JString<'local> {
    let store = optional_jstring(&mut env, &store_id);
    jstring_result(&mut env, export_state_proof_json(ptr, store.as_deref()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeExportSignedStateProof<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    signer_id: JString<'local>,
    signing_key_seed_hex: JString<'local>,
    store_id: JString<'local>,
) -> JString<'local> {
    let signer = get_string(&mut env, &signer_id);
    let seed = get_string(&mut env, &signing_key_seed_hex);
    let store = optional_jstring(&mut env, &store_id);
    jstring_result(&mut env, export_signed_state_proof_json(ptr, &signer, &seed, store.as_deref()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeExportSignedStateProofMlDsa87<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    signer_id: JString<'local>,
    mldsa87_seed_hex: JString<'local>,
    store_id: JString<'local>,
) -> JString<'local> {
    let signer = get_string(&mut env, &signer_id);
    let seed = get_string(&mut env, &mldsa87_seed_hex);
    let store = optional_jstring(&mut env, &store_id);
    jstring_result(
        &mut env,
        export_signed_state_proof_mldsa87_json(ptr, &signer, &seed, store.as_deref()),
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeVerifyStateProof<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    proof_json: JString<'local>,
) -> JString<'local> {
    let raw = get_string(&mut env, &proof_json);
    jstring_result(&mut env, verify_state_proof_json(&raw))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeVerifySignedStateProof<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    signed_json: JString<'local>,
    public_key_hex: JString<'local>,
) -> JString<'local> {
    let raw = get_string(&mut env, &signed_json);
    let pk = get_string(&mut env, &public_key_hex);
    jstring_result(&mut env, verify_signed_state_proof_json(&raw, &pk))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeVerifySignedStateProofMlDsa87<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    signed_json: JString<'local>,
    mldsa87_public_key_hex: JString<'local>,
) -> JString<'local> {
    let raw = get_string(&mut env, &signed_json);
    let pk = get_string(&mut env, &mldsa87_public_key_hex);
    jstring_result(&mut env, verify_signed_state_proof_mldsa87_json(&raw, &pk))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeVerifyQuorumStateProof<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    quorum_json: JString<'local>,
    trusted_keys_json: JString<'local>,
    required_threshold: jint,
) -> JString<'local> {
    let quorum = get_string(&mut env, &quorum_json);
    let keys = get_string(&mut env, &trusted_keys_json);
    jstring_result(&mut env, verify_quorum_state_proof_json(&quorum, &keys, required_threshold))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeExportSignedStateProofMlDsa87Sha384<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    signer_id: JString<'local>,
    mldsa87_seed_hex: JString<'local>,
    store_id: JString<'local>,
) -> JString<'local> {
    let signer = get_string(&mut env, &signer_id);
    let seed = get_string(&mut env, &mldsa87_seed_hex);
    let store = optional_jstring(&mut env, &store_id);
    jstring_result(
        &mut env,
        export_signed_state_proof_mldsa87_sha384_json(ptr, &signer, &seed, store.as_deref()),
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeExportSignedStateProofHybridSha384<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ptr: jlong,
    signer_id: JString<'local>,
    ed25519_seed_hex: JString<'local>,
    mldsa87_seed_hex: JString<'local>,
    store_id: JString<'local>,
) -> JString<'local> {
    let signer = get_string(&mut env, &signer_id);
    let ed_seed = get_string(&mut env, &ed25519_seed_hex);
    let pq_seed = get_string(&mut env, &mldsa87_seed_hex);
    let store = optional_jstring(&mut env, &store_id);
    jstring_result(
        &mut env,
        export_signed_state_proof_hybrid_sha384_json(
            ptr,
            &signer,
            &ed_seed,
            &pq_seed,
            store.as_deref(),
        ),
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeVerifySignedStateProofMlDsa87WithPolicy<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    signed_json: JString<'local>,
    mldsa87_public_key_hex: JString<'local>,
    policy: JString<'local>,
) -> JString<'local> {
    let raw = get_string(&mut env, &signed_json);
    let pk = get_string(&mut env, &mldsa87_public_key_hex);
    let pol = get_string(&mut env, &policy);
    jstring_result(&mut env, verify_signed_state_proof_mldsa87_with_policy_json(&raw, &pk, &pol))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeVerifySignedStateProofHybridWithPolicy<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    signed_json: JString<'local>,
    ed25519_public_key_hex: JString<'local>,
    mldsa87_public_key_hex: JString<'local>,
    policy: JString<'local>,
) -> JString<'local> {
    let raw = get_string(&mut env, &signed_json);
    let ed_pk = get_string(&mut env, &ed25519_public_key_hex);
    let pq_pk = get_string(&mut env, &mldsa87_public_key_hex);
    let pol = get_string(&mut env, &policy);
    jstring_result(
        &mut env,
        verify_signed_state_proof_hybrid_with_policy_json(&raw, &ed_pk, &pq_pk, &pol),
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeVerifyQuorumStateProofWithPolicy<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    quorum_json: JString<'local>,
    trusted_pqc_keys_json: JString<'local>,
    required_threshold: jint,
    policy: JString<'local>,
) -> JString<'local> {
    let quorum = get_string(&mut env, &quorum_json);
    let keys = get_string(&mut env, &trusted_pqc_keys_json);
    let pol = get_string(&mut env, &policy);
    jstring_result(
        &mut env,
        verify_quorum_state_proof_with_policy_json(&quorum, &keys, required_threshold, &pol),
    )
}

fn verify_pq_finality_checkpoint_json(
    checkpoint_json: &str,
    policy_json: &str,
) -> Result<String, String> {
    let report = stateset_embedded::KernelAudit::verify_pq_finality_checkpoint_json(
        checkpoint_json,
        policy_json,
    )
    .map_err(|e| e.to_string())?;
    serde_json::to_string(&report)
        .map_err(|e| format!("Failed to serialize PQ finality verdict: {e}"))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeVerifyPqFinalityCheckpoint<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    checkpoint_json: JString<'local>,
    policy_json: JString<'local>,
) -> JString<'local> {
    let cp = get_string(&mut env, &checkpoint_json);
    let pol = get_string(&mut env, &policy_json);
    jstring_result(&mut env, verify_pq_finality_checkpoint_json(&cp, &pol))
}

fn anchor_pq_finality_checkpoint_json(
    ptr: jlong,
    checkpoint_json: &str,
    policy_json: &str,
    expected_checkpoint_sha384: Option<&str>,
    strict_cnsa2: bool,
) -> Result<String, String> {
    let out = use_handle(ptr, |commerce| {
        let audit = commerce.kernel_audit().map_err(|e| e.to_string())?;
        audit
            .anchor_pq_finality_checkpoint_json(
                checkpoint_json,
                policy_json,
                expected_checkpoint_sha384,
                strict_cnsa2,
            )
            .map_err(|e| e.to_string())
    })?;
    serde_json::to_string(&out).map_err(|e| format!("Failed to serialize PQ finality anchor: {e}"))
}

fn list_pq_finality_checkpoints_json(ptr: jlong, limit: jint) -> Result<String, String> {
    let opt_limit = if limit > 0 { u32::try_from(limit).ok() } else { None };
    let out = use_handle(ptr, |commerce| {
        let audit = commerce.kernel_audit().map_err(|e| e.to_string())?;
        audit.list_pq_finality_checkpoints_json(opt_limit).map_err(|e| e.to_string())
    })?;
    serde_json::to_string(&out)
        .map_err(|e| format!("Failed to serialize PQ finality checkpoints: {e}"))
}

fn generate_mlkem1024_keypair_json(kid: jint) -> Result<String, String> {
    let kid_u32 =
        u32::try_from(kid).map_err(|_| "kid must be a non-negative integer".to_string())?;
    let kp = stateset_embedded::KernelAudit::generate_mlkem1024_keypair_json(kid_u32)
        .map_err(|e| e.to_string())?;
    serde_json::to_string(&kp).map_err(|e| format!("Failed to serialize ML-KEM-1024 keypair: {e}"))
}

fn encrypt_payload_cnsa2_json(
    payload_json: &str,
    aad_params_json: &str,
    recipients_json: &str,
) -> Result<String, String> {
    let enc = stateset_embedded::KernelAudit::encrypt_payload_cnsa2_json(
        payload_json,
        aad_params_json,
        recipients_json,
    )
    .map_err(|e| e.to_string())?;
    serde_json::to_string(&enc).map_err(|e| format!("Failed to serialize CNSA 2.0 ciphertext: {e}"))
}

fn decrypt_payload_cnsa2_json(
    payload_encrypted_json: &str,
    aad_hex: &str,
    recipient_kid: jint,
    pq_seed_hex: &str,
    expected_plain_hash_hex: &str,
) -> Result<String, String> {
    let kid_u32 = u32::try_from(recipient_kid)
        .map_err(|_| "recipient_kid must be a non-negative integer".to_string())?;
    let plain = stateset_embedded::KernelAudit::decrypt_payload_cnsa2_json(
        payload_encrypted_json,
        aad_hex,
        kid_u32,
        pq_seed_hex,
        expected_plain_hash_hex,
    )
    .map_err(|e| e.to_string())?;
    serde_json::to_string(&plain).map_err(|e| format!("Failed to serialize plaintext: {e}"))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeAnchorPqFinalityCheckpoint<
    'local,
>(
    mut env: JNIEnv<'local>,
    _obj: JObject<'local>,
    ptr: jlong,
    checkpoint_json: JString<'local>,
    policy_json: JString<'local>,
    expected_checkpoint_sha384: JString<'local>,
    strict_cnsa2: jni::sys::jboolean,
) -> JString<'local> {
    let cp = get_string(&mut env, &checkpoint_json);
    let pol = get_string(&mut env, &policy_json);
    let expected = optional_jstring(&mut env, &expected_checkpoint_sha384);
    jstring_result(
        &mut env,
        anchor_pq_finality_checkpoint_json(ptr, &cp, &pol, expected.as_deref(), strict_cnsa2 != 0),
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeListPqFinalityCheckpoints<
    'local,
>(
    mut env: JNIEnv<'local>,
    _obj: JObject<'local>,
    ptr: jlong,
    limit: jint,
) -> JString<'local> {
    jstring_result(&mut env, list_pq_finality_checkpoints_json(ptr, limit))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeGenerateMlKem1024Keypair<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    kid: jint,
) -> JString<'local> {
    jstring_result(&mut env, generate_mlkem1024_keypair_json(kid))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeEncryptPayloadCnsa2<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    payload_json: JString<'local>,
    aad_params_json: JString<'local>,
    recipients_json: JString<'local>,
) -> JString<'local> {
    let payload = get_string(&mut env, &payload_json);
    let aad = get_string(&mut env, &aad_params_json);
    let recipients = get_string(&mut env, &recipients_json);
    jstring_result(&mut env, encrypt_payload_cnsa2_json(&payload, &aad, &recipients))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_stateset_embedded_StateSetCommerce_nativeDecryptPayloadCnsa2<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    payload_encrypted_json: JString<'local>,
    aad_hex: JString<'local>,
    recipient_kid: jint,
    pq_seed_hex: JString<'local>,
    expected_plain_hash_hex: JString<'local>,
) -> JString<'local> {
    let enc = get_string(&mut env, &payload_encrypted_json);
    let aad = get_string(&mut env, &aad_hex);
    let seed = get_string(&mut env, &pq_seed_hex);
    let plain_hash = get_string(&mut env, &expected_plain_hash_hex);
    jstring_result(
        &mut env,
        decrypt_payload_cnsa2_json(&enc, &aad, recipient_kid, &seed, &plain_hash),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_execute_command_previews_via_jni_helper() {
        let handle = create_handle(RustCommerce::new(":memory:").expect("in-memory commerce"));
        let policy = stateset_core::KernelPolicy::new("kotlin-policy-1").allow(
            "customers.create",
            stateset_core::KernelCommandPolicy::requiring(["customers.create"]),
        );
        let mut cmd = stateset_core::CommandEnvelope::preview(
            "customers.create",
            "kotlin-cust-1",
            stateset_core::KernelPrincipal {
                id: "agent:kotlin".into(),
                kind: stateset_core::PrincipalKind::Agent,
                tenant_id: Some("tenant:kotlin".into()),
                delegated_by: Some("user:op".into()),
                capabilities: vec!["customers.create".into()],
            },
            serde_json::json!({
                "email": "kotlin@example.com",
                "first_name": "Ada",
                "last_name": "Lovelace"
            }),
        );
        cmd.store_id = Some("store:kotlin".into());
        cmd.policy_version = Some("kotlin-policy-1".into());
        let json = execute_kernel_command_json(
            handle,
            &serde_json::to_string(&cmd).unwrap(),
            &serde_json::to_string(&policy).unwrap(),
        )
        .expect("kernel preview");
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["status"], "previewed");
        destroy_handle(handle);
    }

    #[test]
    fn destroyed_handle_becomes_unusable_and_new_handles_do_not_alias() {
        let first = create_handle(RustCommerce::new(":memory:").expect("in-memory commerce"));
        assert_ne!(first, 0);
        assert!(get_handle(first).is_some());

        destroy_handle(first);
        assert!(get_handle(first).is_none());

        let second = create_handle(RustCommerce::new(":memory:").expect("in-memory commerce"));
        assert_ne!(second, 0);
        assert_ne!(first, second);
        assert!(get_handle(second).is_some());

        destroy_handle(second);
    }

    #[test]
    fn kernel_state_proofs_export_and_verify_offline_via_jni_helpers() {
        let handle = create_handle(RustCommerce::new(":memory:").expect("in-memory commerce"));

        let proof_raw = export_state_proof_json(handle, Some("store:kotlin-proof")).unwrap();
        let proof: serde_json::Value = serde_json::from_str(&proof_raw).unwrap();
        assert_eq!(proof["schema_version"], "stateset.state_proof.v1");
        assert_eq!(proof["hash_algorithm"], "sha384-jcs-v1");
        let verify: serde_json::Value =
            serde_json::from_str(&verify_state_proof_json(&proof_raw).unwrap()).unwrap();
        assert_eq!(verify["valid"], true);

        let ed_env: serde_json::Value = serde_json::from_str(
            &export_signed_state_proof_json(
                handle,
                "operator:kotlin-node",
                &"42".repeat(32),
                Some("store:kotlin-proof"),
            )
            .unwrap(),
        )
        .unwrap();
        let ed_verify: serde_json::Value = serde_json::from_str(
            &verify_signed_state_proof_json(
                &serde_json::to_string(&ed_env["signed_state_proof"]).unwrap(),
                ed_env["public_key_hex"].as_str().unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(ed_verify["valid"], true);

        let pqc_env: serde_json::Value = serde_json::from_str(
            &export_signed_state_proof_mldsa87_json(
                handle,
                "operator:kotlin-cnsa2",
                &"55".repeat(32),
                Some("store:kotlin-proof"),
            )
            .unwrap(),
        )
        .unwrap();
        let pqc_verify: serde_json::Value = serde_json::from_str(
            &verify_signed_state_proof_mldsa87_json(
                &serde_json::to_string(&pqc_env["signed_state_proof"]).unwrap(),
                pqc_env["public_key_hex"].as_str().unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(pqc_verify["valid"], true);

        let vec_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../test-vectors/quorum-state-proof-ed25519-v1.json");
        let vec_json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(vec_path).unwrap()).unwrap();
        let q_raw = serde_json::to_string(&vec_json["quorum_state_proof"]).unwrap();
        let k_raw = serde_json::to_string(&vec_json["trusted_keys"]).unwrap();
        let q_ok: serde_json::Value =
            serde_json::from_str(&verify_quorum_state_proof_json(&q_raw, &k_raw, 2).unwrap())
                .unwrap();
        assert_eq!(q_ok["valid"], true);
        let q_short: serde_json::Value =
            serde_json::from_str(&verify_quorum_state_proof_json(&q_raw, &k_raw, 3).unwrap())
                .unwrap();
        assert_eq!(q_short["valid"], false);
        assert!(verify_quorum_state_proof_json(&q_raw, &k_raw, -1).is_err());

        // Full 48-byte SHA-384 ML-DSA-87 + Hybrid + golden pure-PQ 2-of-3 quorum under cnsa2_strict
        let full_pq_env: serde_json::Value = serde_json::from_str(
            &export_signed_state_proof_mldsa87_sha384_json(
                handle,
                "operator:kotlin-cnsa2-full",
                &"55".repeat(32),
                Some("store:kotlin-proof"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(full_pq_env["signed_state_proof"]["signature_algorithm"], "mldsa87-sha384");
        let full_pq_ok: serde_json::Value = serde_json::from_str(
            &verify_signed_state_proof_mldsa87_with_policy_json(
                &serde_json::to_string(&full_pq_env["signed_state_proof"]).unwrap(),
                full_pq_env["public_key_hex"].as_str().unwrap(),
                "cnsa2_strict",
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(full_pq_ok["valid"], true);
        let legacy_strict: serde_json::Value = serde_json::from_str(
            &verify_signed_state_proof_mldsa87_with_policy_json(
                &serde_json::to_string(&pqc_env["signed_state_proof"]).unwrap(),
                pqc_env["public_key_hex"].as_str().unwrap(),
                "cnsa2_strict",
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(legacy_strict["valid"], false);

        let full_hyb_env: serde_json::Value = serde_json::from_str(
            &export_signed_state_proof_hybrid_sha384_json(
                handle,
                "operator:kotlin-hybrid-full",
                &"42".repeat(32),
                &"55".repeat(32),
                Some("store:kotlin-proof"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            full_hyb_env["signed_state_proof"]["signature_algorithm"],
            "ed25519+mldsa87-sha384"
        );
        let full_hyb_ok: serde_json::Value = serde_json::from_str(
            &verify_signed_state_proof_hybrid_with_policy_json(
                &serde_json::to_string(&full_hyb_env["signed_state_proof"]).unwrap(),
                full_hyb_env["ed25519_public_key_hex"].as_str().unwrap(),
                full_hyb_env["mldsa87_public_key_hex"].as_str().unwrap(),
                "cnsa2_strict",
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(full_hyb_ok["valid"], true);

        let pq_vec_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../test-vectors/quorum-state-proof-mldsa87-cnsa2-v1.json");
        let pq_vec: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(pq_vec_path).unwrap()).unwrap();
        let pq_q_raw = serde_json::to_string(&pq_vec["quorum_state_proof"]).unwrap();
        let pq_k_raw = serde_json::to_string(&pq_vec["trusted_pqc_keys"]).unwrap();
        let pq_q_ok: serde_json::Value = serde_json::from_str(
            &verify_quorum_state_proof_with_policy_json(&pq_q_raw, &pq_k_raw, 2, "cnsa2_strict")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(pq_q_ok["valid"], true);

        let finality_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../test-vectors/pq-finality-dual-family-v1.json");
        let finality_vec: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(finality_path).unwrap()).unwrap();
        let finality_cp = serde_json::to_string(&finality_vec["checkpoint"]).unwrap();
        let finality_pol = serde_json::to_string(&finality_vec["policy"]).unwrap();
        let finality_ok: serde_json::Value = serde_json::from_str(
            &verify_pq_finality_checkpoint_json(&finality_cp, &finality_pol).unwrap(),
        )
        .unwrap();
        assert_eq!(finality_ok["finalized"], true);
        assert_eq!(finality_ok["checkpoint_sha384"], finality_vec["expected_checkpoint_sha384"]);
        assert_eq!(
            finality_ok["verified_families"],
            serde_json::json!(["hash-based", "module-lattice"])
        );

        let anchored: serde_json::Value = serde_json::from_str(
            &anchor_pq_finality_checkpoint_json(
                handle,
                &finality_cp,
                &finality_pol,
                finality_vec["expected_checkpoint_sha384"].as_str(),
                true,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(anchored["anchored"], true);
        let listed: serde_json::Value =
            serde_json::from_str(&list_pq_finality_checkpoints_json(handle, 10).unwrap()).unwrap();
        assert_eq!(listed["finalized_epoch"], 1);
        assert_eq!(listed["finalized_sequence"], 100);

        let kem_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../test-vectors/cnsa2-mlkem1024-payload-v1.json");
        let kem_vec: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(kem_path).unwrap()).unwrap();
        let kem_dec: serde_json::Value = serde_json::from_str(
            &decrypt_payload_cnsa2_json(
                &kem_vec["payload_encrypted"].to_string(),
                kem_vec["expected_payload_aad_hex"].as_str().unwrap(),
                i32::try_from(kem_vec["recipient"]["kid"].as_u64().unwrap()).unwrap(),
                kem_vec["recipient"]["pq_seed_hex"].as_str().unwrap(),
                kem_vec["expected_payload_plain_hash_hex"].as_str().unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(kem_dec, kem_vec["plaintext_payload"]);

        let fresh_kp: serde_json::Value =
            serde_json::from_str(&generate_mlkem1024_keypair_json(62).unwrap()).unwrap();
        let fresh_enc: serde_json::Value = serde_json::from_str(
            &encrypt_payload_cnsa2_json(
                &serde_json::json!({"order_id": "ORD-KT-1024", "total": "66.00"}).to_string(),
                &kem_vec["aad_params"].to_string(),
                &serde_json::json!([{
                    "kid": 62,
                    "algorithm": "mlkem1024",
                    "pq_public_key_hex": fresh_kp["pq_public_key_hex"],
                }])
                .to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(fresh_enc["profile"], "cnsa-2.0");
        let fresh_dec: serde_json::Value = serde_json::from_str(
            &decrypt_payload_cnsa2_json(
                &fresh_enc["payload_encrypted"].to_string(),
                fresh_enc["payload_aad_hex"].as_str().unwrap(),
                62,
                fresh_kp["pq_seed_hex"].as_str().unwrap(),
                fresh_enc["payload_plain_hash_hex"].as_str().unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(fresh_dec["order_id"], "ORD-KT-1024");

        destroy_handle(handle);
    }
}
