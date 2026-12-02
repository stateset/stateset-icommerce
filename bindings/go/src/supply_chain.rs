//! Supply Chain, WMS & Procurement C FFI bindings for Go — completing 100% engine
//! parity across Purchase Orders & Suppliers, Warehouse (Zones, Locations, Location
//! Inventory, Movements, Cycle Counts, Bins), Fulfillment (Waves, Picks, Packs,
//! Cartons, Ships), Receiving & Put-Away, Inbound Shipments, and Transfer Orders.
//!
//! All monetary amounts and exact quantities cross the FFI boundary as exact
//! base-10 decimal strings (never floating-point). Symbol namespaces
//! (`stateset_po_v2_*`, `stateset_wh_*`, `stateset_fulfill_*`, `stateset_recv_*`,
//! `stateset_inbound_*`, `stateset_transfer_*`) are intentionally disjoint from
//! legacy `v1.x` exports in `lib.rs` to preserve strict C ABI compatibility.

use super::finance_tax::{
    bool_result, optional_json_result, parse_decimal_str, parse_json, parse_json_or_default,
    parse_uuid, unit_result,
};
use super::*;
use crate::kernel::json_result;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use stateset_core::{
    AddCarton, AddCartonItem, AdjustBinLevel, AdjustLocationInventory, BinType, CompletePick,
    CompletePutAway, CompleteShip, CreateCycleCount, CreateInboundShipment, CreateLocation,
    CreatePackTask, CreatePickTask, CreatePurchaseOrderItem, CreatePutAway, CreateReceipt,
    CreateReceiptItem, CreateShipTask, CreateTransferOrder, CreateWarehouse, CreateWarehouseBin,
    CreateWave, CreateZone, CycleCountFilter, FulfillmentId, InboundShipmentFilter,
    InboundShipmentId, InboundShipmentItemId, LocationFilter, LocationInventoryFilter,
    LocationType, MoveBetweenBins, MoveInventory, MovementFilter, OrderId, PackTaskFilter,
    PackageType, PickTaskFilter, PurchaseOrderFilter, PutAwayFilter, ReceiptFilter, ReceiptType,
    ReceiveItems, ReceivePurchaseOrderItems, RecordCycleCountLine, ShipTaskFilter, SupplierFilter,
    TransferOrderFilter, TransferOrderId, TransferOrderItemId, UpdateLocation, UpdatePurchaseOrder,
    UpdateReceipt, UpdateSupplier, UpdateWarehouse, UpdateWarehouseBin, UpdateZone,
    WarehouseAddress, WarehouseBinFilter, WarehouseFilter, WarehouseType, WaveFilter,
};
use uuid::Uuid;

fn parse_required_string(raw: *const c_char, label: &str) -> Result<String, String> {
    cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))
}

fn parse_optional_nonempty(raw: *const c_char) -> Option<String> {
    cstr_to_string(raw).filter(|s| !s.is_empty())
}

fn parse_decimal_cstr(raw: *const c_char, label: &str) -> Result<rust_decimal::Decimal, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    parse_decimal_str(&text, label)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateWarehouseDto {
    code: String,
    name: String,
    warehouse_type: WarehouseType,
    address: WarehouseAddress,
    timezone: Option<String>,
}

impl From<CreateWarehouseDto> for CreateWarehouse {
    fn from(dto: CreateWarehouseDto) -> Self {
        Self {
            code: dto.code,
            name: dto.name,
            warehouse_type: dto.warehouse_type,
            address: dto.address,
            timezone: dto.timezone,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateLocationDto {
    warehouse_id: i32,
    code: Option<String>,
    location_type: LocationType,
    zone: Option<String>,
    aisle: Option<String>,
    rack: Option<String>,
    level: Option<String>,
    bin: Option<String>,
    max_weight_kg: Option<rust_decimal::Decimal>,
    max_volume_m3: Option<rust_decimal::Decimal>,
    is_pickable: Option<bool>,
    is_receivable: Option<bool>,
}

impl From<CreateLocationDto> for CreateLocation {
    fn from(dto: CreateLocationDto) -> Self {
        Self {
            warehouse_id: dto.warehouse_id,
            code: dto.code,
            location_type: dto.location_type,
            zone: dto.zone,
            aisle: dto.aisle,
            rack: dto.rack,
            level: dto.level,
            bin: dto.bin,
            max_weight_kg: dto.max_weight_kg,
            max_volume_m3: dto.max_volume_m3,
            is_pickable: dto.is_pickable,
            is_receivable: dto.is_receivable,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateWarehouseBinDto {
    warehouse_id: i32,
    code: String,
    zone: Option<String>,
    aisle: Option<String>,
    rack: Option<String>,
    shelf: Option<String>,
    position: Option<String>,
    bin_type: BinType,
    capacity: Option<rust_decimal::Decimal>,
}

impl From<CreateWarehouseBinDto> for CreateWarehouseBin {
    fn from(dto: CreateWarehouseBinDto) -> Self {
        Self {
            warehouse_id: dto.warehouse_id,
            code: dto.code,
            zone: dto.zone,
            aisle: dto.aisle,
            rack: dto.rack,
            shelf: dto.shelf,
            position: dto.position,
            bin_type: dto.bin_type,
            capacity: dto.capacity,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AddCartonDto {
    pack_task_id: Uuid,
    package_type: PackageType,
    weight_kg: Option<rust_decimal::Decimal>,
    length_cm: Option<rust_decimal::Decimal>,
    width_cm: Option<rust_decimal::Decimal>,
    height_cm: Option<rust_decimal::Decimal>,
}

impl From<AddCartonDto> for AddCarton {
    fn from(dto: AddCartonDto) -> Self {
        Self {
            pack_task_id: dto.pack_task_id,
            package_type: dto.package_type,
            weight_kg: dto.weight_kg,
            length_cm: dto.length_cm,
            width_cm: dto.width_cm,
            height_cm: dto.height_cm,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateReceiptDto {
    receipt_number: Option<String>,
    receipt_type: ReceiptType,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    supplier_id: Option<Uuid>,
    warehouse_id: i32,
    carrier: Option<String>,
    tracking_number: Option<String>,
    expected_date: Option<DateTime<Utc>>,
    notes: Option<String>,
    created_by: Option<String>,
    items: Vec<CreateReceiptItem>,
}

impl From<CreateReceiptDto> for CreateReceipt {
    fn from(dto: CreateReceiptDto) -> Self {
        Self {
            receipt_number: dto.receipt_number,
            receipt_type: dto.receipt_type,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            supplier_id: dto.supplier_id,
            warehouse_id: dto.warehouse_id,
            carrier: dto.carrier,
            tracking_number: dto.tracking_number,
            expected_date: dto.expected_date,
            notes: dto.notes,
            created_by: dto.created_by,
            items: dto.items,
        }
    }
}

// =============================================================================
// Purchase Orders & Suppliers v2 (16 remaining methods -> 26/26 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_get_supplier_by_code(
    handle: *mut CommerceHandle,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code = parse_required_string(code, "supplier code")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().get_supplier_by_code(&code).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_update_supplier(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "supplier ID")?;
        let input: UpdateSupplier = parse_json(input_json, "update supplier")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().update_supplier(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_delete_supplier(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "supplier ID")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().delete_supplier(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_count_suppliers(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: SupplierFilter = parse_json_or_default(filter_json, "supplier filter")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().count_suppliers(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_get_by_number(
    handle: *mut CommerceHandle,
    po_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = parse_required_string(po_number, "PO number")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().get_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "purchase order ID")?;
        let input: UpdatePurchaseOrder = parse_json(input_json, "update purchase order")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_for_supplier(
    handle: *mut CommerceHandle,
    supplier_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let supplier_id = parse_uuid(supplier_id, "supplier ID")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().for_supplier(supplier_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_acknowledge(
    handle: *mut CommerceHandle,
    id: *const c_char,
    supplier_reference: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "purchase order ID")?;
        let reference = parse_optional_nonempty(supplier_reference);
        use_handle(handle, |commerce| {
            commerce
                .purchase_orders()
                .acknowledge(id, reference.as_deref())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_hold(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "purchase order ID")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().hold(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_complete(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "purchase order ID")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().complete(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_add_item(
    handle: *mut CommerceHandle,
    po_id: *const c_char,
    item_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let po_id = parse_uuid(po_id, "purchase order ID")?;
        let item: CreatePurchaseOrderItem = parse_json(item_json, "purchase order item")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().add_item(po_id, item).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_update_item(
    handle: *mut CommerceHandle,
    item_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let item_id = parse_uuid(item_id, "purchase order item ID")?;
        let input: CreatePurchaseOrderItem = parse_json(input_json, "update purchase order item")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().update_item(item_id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_remove_item(
    handle: *mut CommerceHandle,
    item_id: *const c_char,
) -> c_int {
    let result = (|| {
        let item_id = parse_uuid(item_id, "purchase order item ID")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().remove_item(item_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_get_items(
    handle: *mut CommerceHandle,
    po_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let po_id = parse_uuid(po_id, "purchase order ID")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().get_items(po_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_receive(
    handle: *mut CommerceHandle,
    po_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let po_id = parse_uuid(po_id, "purchase order ID")?;
        let input: ReceivePurchaseOrderItems =
            parse_json(input_json, "receive purchase order items")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().receive(po_id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_po_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PurchaseOrderFilter = parse_json_or_default(filter_json, "PO filter")?;
        use_handle(handle, |commerce| {
            commerce.purchase_orders().count(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Warehouse, Zones, Locations, Inventory, Movements, Cycle Counts & Bins (52/52)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_create_warehouse(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateWarehouseDto = parse_json(input_json, "create warehouse")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().create_warehouse(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_warehouse(handle: *mut CommerceHandle, id: c_int) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().get_warehouse(id).map_err(|e| e.to_string())
    });
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_warehouse_by_code(
    handle: *mut CommerceHandle,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code = parse_required_string(code, "warehouse code")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().get_warehouse_by_code(&code).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_update_warehouse(
    handle: *mut CommerceHandle,
    id: c_int,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: UpdateWarehouse = parse_json(input_json, "update warehouse")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().update_warehouse(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_list_warehouses(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WarehouseFilter = parse_json_or_default(filter_json, "warehouse filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().list_warehouses(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_delete_warehouse(handle: *mut CommerceHandle, id: c_int) -> c_int {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().delete_warehouse(id).map_err(|e| e.to_string())
    });
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_count_warehouses(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WarehouseFilter = parse_json_or_default(filter_json, "warehouse filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().count_warehouses(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_create_zone(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateZone = parse_json(input_json, "create zone")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().create_zone(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_zone(handle: *mut CommerceHandle, id: c_int) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.warehouse().get_zone(id).map_err(|e| e.to_string()));
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_zones(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().get_zones(warehouse_id).map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_update_zone(
    handle: *mut CommerceHandle,
    id: c_int,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: UpdateZone = parse_json(input_json, "update zone")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().update_zone(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_delete_zone(handle: *mut CommerceHandle, id: c_int) -> c_int {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().delete_zone(id).map_err(|e| e.to_string())
    });
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_create_location(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateLocationDto = parse_json(input_json, "create location")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().create_location(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_location(handle: *mut CommerceHandle, id: c_int) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().get_location(id).map_err(|e| e.to_string())
    });
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_location_by_code(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code = parse_required_string(code, "location code")?;
        use_handle(handle, |commerce| {
            commerce
                .warehouse()
                .get_location_by_code(warehouse_id, &code)
                .map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_update_location(
    handle: *mut CommerceHandle,
    id: c_int,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: UpdateLocation = parse_json(input_json, "update location")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().update_location(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_list_locations(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: LocationFilter = parse_json_or_default(filter_json, "location filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().list_locations(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_delete_location(handle: *mut CommerceHandle, id: c_int) -> c_int {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().delete_location(id).map_err(|e| e.to_string())
    });
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_count_locations(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: LocationFilter = parse_json_or_default(filter_json, "location filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().count_locations(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_locations_for_warehouse(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().get_locations_for_warehouse(warehouse_id).map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_pickable_locations(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce
                .warehouse()
                .get_pickable_locations(warehouse_id, &sku)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_receivable_locations(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().get_receivable_locations(warehouse_id).map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_create_locations_batch(
    handle: *mut CommerceHandle,
    inputs_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dtos: Vec<CreateLocationDto> = parse_json(inputs_json, "create locations batch")?;
        let inputs: Vec<CreateLocation> = dtos.into_iter().map(Into::into).collect();
        use_handle(handle, |commerce| {
            commerce.warehouse().create_locations_batch(inputs).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_locations_batch(
    handle: *mut CommerceHandle,
    ids_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let ids: Vec<i32> = parse_json(ids_json, "location IDs")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().get_locations_batch(ids).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_location_inventory(
    handle: *mut CommerceHandle,
    location_id: c_int,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().get_location_inventory(location_id).map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_inventory_for_sku(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce
                .warehouse()
                .get_inventory_for_sku(warehouse_id, &sku)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_adjust_inventory(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: AdjustLocationInventory = parse_json(input_json, "adjust location inventory")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().adjust_inventory(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_move_inventory(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: MoveInventory = parse_json(input_json, "move inventory")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().move_inventory(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_list_location_inventory(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: LocationInventoryFilter =
            parse_json_or_default(filter_json, "location inventory filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().list_location_inventory(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_total_available(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce
                .warehouse()
                .get_total_available(warehouse_id, &sku)
                .map(|qty| qty.to_string())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_total_on_hand(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce
                .warehouse()
                .get_total_on_hand(warehouse_id, &sku)
                .map(|qty| qty.to_string())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_movements(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: MovementFilter = parse_json_or_default(filter_json, "movement filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().get_movements(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_count_movements(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: MovementFilter = parse_json_or_default(filter_json, "movement filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().count_movements(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_create_cycle_count(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateCycleCount = parse_json(input_json, "create cycle count")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().create_cycle_count(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_cycle_count(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cycle count ID")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().get_cycle_count(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_list_cycle_counts(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CycleCountFilter = parse_json_or_default(filter_json, "cycle count filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().list_cycle_counts(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_start_cycle_count(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cycle count ID")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().start_cycle_count(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_record_cycle_counts(
    handle: *mut CommerceHandle,
    id: *const c_char,
    counts_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cycle count ID")?;
        let counts: Vec<RecordCycleCountLine> = parse_json(counts_json, "cycle count lines")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().record_cycle_counts(id, counts).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_complete_cycle_count(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cycle count ID")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().complete_cycle_count(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_cancel_cycle_count(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cycle count ID")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().cancel_cycle_count(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_create_bin(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateWarehouseBinDto = parse_json(input_json, "create bin")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().create_bin(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_bin(handle: *mut CommerceHandle, id: c_int) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.warehouse().get_bin(id).map_err(|e| e.to_string()));
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_bin_by_code(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code = parse_required_string(code, "bin code")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().get_bin_by_code(warehouse_id, &code).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_update_bin(
    handle: *mut CommerceHandle,
    id: c_int,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: UpdateWarehouseBin = parse_json(input_json, "update bin")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().update_bin(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_list_bins(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WarehouseBinFilter = parse_json_or_default(filter_json, "bin filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().list_bins(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_count_bins(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WarehouseBinFilter = parse_json_or_default(filter_json, "bin filter")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().count_bins(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_delete_bin(handle: *mut CommerceHandle, id: c_int) -> c_int {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().delete_bin(id).map_err(|e| e.to_string())
    });
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_bin_levels(
    handle: *mut CommerceHandle,
    bin_id: c_int,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.warehouse().get_bin_levels(bin_id).map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_get_bin_levels_for_sku(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce
                .warehouse()
                .get_bin_levels_for_sku(warehouse_id, &sku)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_adjust_bin_level(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: AdjustBinLevel = parse_json(input_json, "adjust bin level")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().adjust_bin_level(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_move_between_bins(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: MoveBetweenBins = parse_json(input_json, "move between bins")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().move_between_bins(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wh_reconcile_bins(
    handle: *mut CommerceHandle,
    warehouse_id: c_int,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.warehouse().reconcile_bins(warehouse_id, &sku).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Fulfillment (Waves, Picks, Packs, Cartons, Ships, Helpers, Batch — 46/46)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_create_wave(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateWave = parse_json(input_json, "create wave")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().create_wave(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_wave(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = FulfillmentId::from(parse_uuid(id, "wave ID")?);
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_wave(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_wave_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = parse_required_string(number, "wave number")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_wave_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_list_waves(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WaveFilter = parse_json_or_default(filter_json, "wave filter")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().list_waves(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_release_wave(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = FulfillmentId::from(parse_uuid(id, "wave ID")?);
        use_handle(handle, |commerce| {
            commerce.fulfillment().release_wave(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_complete_wave(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = FulfillmentId::from(parse_uuid(id, "wave ID")?);
        use_handle(handle, |commerce| {
            commerce.fulfillment().complete_wave(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_cancel_wave(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = FulfillmentId::from(parse_uuid(id, "wave ID")?);
        use_handle(handle, |commerce| {
            commerce.fulfillment().cancel_wave(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_wave_orders(
    handle: *mut CommerceHandle,
    wave_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let wave_id = FulfillmentId::from(parse_uuid(wave_id, "wave ID")?);
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_wave_orders(wave_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_count_waves(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WaveFilter = parse_json_or_default(filter_json, "wave filter")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().count_waves(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_create_pick(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreatePickTask = parse_json(input_json, "create pick task")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().create_pick(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_pick(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pick task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_pick(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_list_picks(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PickTaskFilter = parse_json_or_default(filter_json, "pick task filter")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().list_picks(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_assign_pick(
    handle: *mut CommerceHandle,
    id: *const c_char,
    assigned_to: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pick task ID")?;
        let assigned_to = parse_required_string(assigned_to, "assignee")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().assign_pick(id, &assigned_to).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_start_pick(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pick task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().start_pick(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_complete_pick(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CompletePick = parse_json(input_json, "complete pick")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().complete_pick(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_report_short(
    handle: *mut CommerceHandle,
    id: *const c_char,
    short_qty: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pick task ID")?;
        let short_qty = parse_decimal_cstr(short_qty, "short quantity")?;
        let reason = parse_required_string(reason, "short reason")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().report_short(id, short_qty, &reason).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_cancel_pick(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pick task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().cancel_pick(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_picks_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order ID")?);
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_picks_for_order(order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_picks_for_wave(
    handle: *mut CommerceHandle,
    wave_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let wave_id = FulfillmentId::from(parse_uuid(wave_id, "wave ID")?);
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_picks_for_wave(wave_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_count_picks(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PickTaskFilter = parse_json_or_default(filter_json, "pick task filter")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().count_picks(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_create_pack(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreatePackTask = parse_json(input_json, "create pack task")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().create_pack(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_pack(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pack task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_pack(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_list_packs(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PackTaskFilter = parse_json_or_default(filter_json, "pack task filter")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().list_packs(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_assign_pack(
    handle: *mut CommerceHandle,
    id: *const c_char,
    assigned_to: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pack task ID")?;
        let assigned_to = parse_required_string(assigned_to, "assignee")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().assign_pack(id, &assigned_to).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_start_pack(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pack task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().start_pack(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_complete_pack(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pack task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().complete_pack(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_add_carton(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: AddCartonDto = parse_json(input_json, "add carton")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().add_carton(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_add_carton_item(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: AddCartonItem = parse_json(input_json, "add carton item")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().add_carton_item(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_cartons(
    handle: *mut CommerceHandle,
    pack_task_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let pack_task_id = parse_uuid(pack_task_id, "pack task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_cartons(pack_task_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_carton_items(
    handle: *mut CommerceHandle,
    carton_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let carton_id = parse_uuid(carton_id, "carton ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_carton_items(carton_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_mark_label_printed(
    handle: *mut CommerceHandle,
    carton_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let carton_id = parse_uuid(carton_id, "carton ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().mark_label_printed(carton_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_cancel_pack(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "pack task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().cancel_pack(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_count_packs(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PackTaskFilter = parse_json_or_default(filter_json, "pack task filter")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().count_packs(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_create_ship(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateShipTask = parse_json(input_json, "create ship task")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().create_ship(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_ship(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "ship task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_ship(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_list_ships(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ShipTaskFilter = parse_json_or_default(filter_json, "ship task filter")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().list_ships(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_assign_ship(
    handle: *mut CommerceHandle,
    id: *const c_char,
    assigned_to: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "ship task ID")?;
        let assigned_to = parse_required_string(assigned_to, "assignee")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().assign_ship(id, &assigned_to).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_print_label(
    handle: *mut CommerceHandle,
    id: *const c_char,
    label_url: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "ship task ID")?;
        let label_url = parse_required_string(label_url, "label URL")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().print_label(id, &label_url).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_complete_ship(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CompleteShip = parse_json(input_json, "complete ship")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().complete_ship(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_cancel_ship(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "ship task ID")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().cancel_ship(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_count_ships(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ShipTaskFilter = parse_json_or_default(filter_json, "ship task filter")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().count_ships(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_create_picks_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
    warehouse_id: c_int,
) -> *mut c_char {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order ID")?);
        use_handle(handle, |commerce| {
            commerce
                .fulfillment()
                .create_picks_for_order(order_id, warehouse_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_is_order_ready_to_pack(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> c_int {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order ID")?);
        use_handle(handle, |commerce| {
            commerce.fulfillment().is_order_ready_to_pack(order_id).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_is_order_ready_to_ship(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> c_int {
    let result = (|| {
        let order_id = OrderId::from(parse_uuid(order_id, "order ID")?);
        use_handle(handle, |commerce| {
            commerce.fulfillment().is_order_ready_to_ship(order_id).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_create_waves_batch(
    handle: *mut CommerceHandle,
    inputs_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let inputs: Vec<CreateWave> = parse_json(inputs_json, "create waves batch")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().create_waves_batch(inputs).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_fulfill_get_picks_batch(
    handle: *mut CommerceHandle,
    ids_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let ids: Vec<Uuid> = parse_json(ids_json, "pick task IDs")?;
        use_handle(handle, |commerce| {
            commerce.fulfillment().get_picks_batch(ids).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Receiving & Put-Away (24/24 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_create_receipt(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateReceiptDto = parse_json(input_json, "create receipt")?;
        use_handle(handle, |commerce| {
            commerce.receiving().create_receipt(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_get_receipt(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "receipt ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().get_receipt(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_get_receipt_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = parse_required_string(number, "receipt number")?;
        use_handle(handle, |commerce| {
            commerce.receiving().get_receipt_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_update_receipt(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "receipt ID")?;
        let input: UpdateReceipt = parse_json(input_json, "update receipt")?;
        use_handle(handle, |commerce| {
            commerce.receiving().update_receipt(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_list_receipts(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ReceiptFilter = parse_json_or_default(filter_json, "receipt filter")?;
        use_handle(handle, |commerce| {
            commerce.receiving().list_receipts(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_delete_receipt(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "receipt ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().delete_receipt(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_start_receiving(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "receipt ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().start_receiving(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_receive_items(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: ReceiveItems = parse_json(input_json, "receive items")?;
        use_handle(handle, |commerce| {
            commerce.receiving().receive_items(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_complete_receiving(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "receipt ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().complete_receiving(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_cancel_receipt(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "receipt ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().cancel_receipt(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_get_receipt_items(
    handle: *mut CommerceHandle,
    receipt_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let receipt_id = parse_uuid(receipt_id, "receipt ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().get_receipt_items(receipt_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_count_receipts(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ReceiptFilter = parse_json_or_default(filter_json, "receipt filter")?;
        use_handle(handle, |commerce| {
            commerce.receiving().count_receipts(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_create_put_away(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreatePutAway = parse_json(input_json, "create put-away")?;
        use_handle(handle, |commerce| {
            commerce.receiving().create_put_away(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_get_put_away(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "put-away ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().get_put_away(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_list_put_aways(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PutAwayFilter = parse_json_or_default(filter_json, "put-away filter")?;
        use_handle(handle, |commerce| {
            commerce.receiving().list_put_aways(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_assign_put_away(
    handle: *mut CommerceHandle,
    id: *const c_char,
    assigned_to: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "put-away ID")?;
        let assigned_to = parse_required_string(assigned_to, "assignee")?;
        use_handle(handle, |commerce| {
            commerce.receiving().assign_put_away(id, &assigned_to).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_start_put_away(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "put-away ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().start_put_away(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_complete_put_away(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CompletePutAway = parse_json(input_json, "complete put-away")?;
        use_handle(handle, |commerce| {
            commerce.receiving().complete_put_away(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_cancel_put_away(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "put-away ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().cancel_put_away(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_get_pending_put_aways(
    handle: *mut CommerceHandle,
    receipt_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let receipt_id = parse_uuid(receipt_id, "receipt ID")?;
        use_handle(handle, |commerce| {
            commerce.receiving().get_pending_put_aways(receipt_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_count_put_aways(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: PutAwayFilter = parse_json_or_default(filter_json, "put-away filter")?;
        use_handle(handle, |commerce| {
            commerce.receiving().count_put_aways(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_create_receipt_from_po(
    handle: *mut CommerceHandle,
    po_id: *const c_char,
    warehouse_id: c_int,
) -> *mut c_char {
    let result = (|| {
        let po_id = parse_uuid(po_id, "purchase order ID")?;
        use_handle(handle, |commerce| {
            commerce
                .receiving()
                .create_receipt_from_po(po_id, warehouse_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_create_receipts_batch(
    handle: *mut CommerceHandle,
    inputs_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dtos: Vec<CreateReceiptDto> = parse_json(inputs_json, "create receipts batch")?;
        let inputs: Vec<CreateReceipt> = dtos.into_iter().map(Into::into).collect();
        use_handle(handle, |commerce| {
            commerce.receiving().create_receipts_batch(inputs).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_recv_get_receipts_batch(
    handle: *mut CommerceHandle,
    ids_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let ids: Vec<Uuid> = parse_json(ids_json, "receipt IDs")?;
        use_handle(handle, |commerce| {
            commerce.receiving().get_receipts_batch(ids).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Inbound Shipments (8/8 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inbound_is_supported(handle: *mut CommerceHandle) -> c_int {
    let result = use_handle(handle, |commerce| Ok(commerce.inbound_shipments().is_supported()));
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inbound_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateInboundShipment = parse_json(input_json, "create inbound shipment")?;
        use_handle(handle, |commerce| {
            commerce.inbound_shipments().create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inbound_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = InboundShipmentId::from(parse_uuid(id, "inbound shipment ID")?);
        use_handle(handle, |commerce| {
            commerce.inbound_shipments().get(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inbound_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: InboundShipmentFilter =
            parse_json_or_default(filter_json, "inbound shipment filter")?;
        use_handle(handle, |commerce| {
            commerce.inbound_shipments().list(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inbound_mark_in_transit(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = InboundShipmentId::from(parse_uuid(id, "inbound shipment ID")?);
        use_handle(handle, |commerce| {
            commerce.inbound_shipments().mark_in_transit(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inbound_mark_arrived(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = InboundShipmentId::from(parse_uuid(id, "inbound shipment ID")?);
        use_handle(handle, |commerce| {
            commerce.inbound_shipments().mark_arrived(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inbound_receive_line(
    handle: *mut CommerceHandle,
    id: *const c_char,
    item_id: *const c_char,
    quantity: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = InboundShipmentId::from(parse_uuid(id, "inbound shipment ID")?);
        let item_id = InboundShipmentItemId::from(parse_uuid(item_id, "inbound shipment item ID")?);
        let quantity = parse_decimal_cstr(quantity, "receive quantity")?;
        use_handle(handle, |commerce| {
            commerce
                .inbound_shipments()
                .receive_line(id, item_id, quantity)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_inbound_cancel(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = InboundShipmentId::from(parse_uuid(id, "inbound shipment ID")?);
        use_handle(handle, |commerce| {
            commerce.inbound_shipments().cancel(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Transfer Orders (8/8 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_transfer_is_supported(handle: *mut CommerceHandle) -> c_int {
    let result = use_handle(handle, |commerce| Ok(commerce.transfer_orders().is_supported()));
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_transfer_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateTransferOrder = parse_json(input_json, "create transfer order")?;
        use_handle(handle, |commerce| {
            commerce.transfer_orders().create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_transfer_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = TransferOrderId::from(parse_uuid(id, "transfer order ID")?);
        use_handle(handle, |commerce| commerce.transfer_orders().get(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_transfer_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: TransferOrderFilter =
            parse_json_or_default(filter_json, "transfer order filter")?;
        use_handle(handle, |commerce| {
            commerce.transfer_orders().list(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_transfer_ship(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = TransferOrderId::from(parse_uuid(id, "transfer order ID")?);
        use_handle(handle, |commerce| {
            commerce.transfer_orders().ship(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_transfer_receive_line(
    handle: *mut CommerceHandle,
    id: *const c_char,
    item_id: *const c_char,
    quantity: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = TransferOrderId::from(parse_uuid(id, "transfer order ID")?);
        let item_id = TransferOrderItemId::from(parse_uuid(item_id, "transfer order item ID")?);
        let quantity = parse_decimal_cstr(quantity, "receive quantity")?;
        use_handle(handle, |commerce| {
            commerce
                .transfer_orders()
                .receive_line(id, item_id, quantity)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_transfer_complete_receiving(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = TransferOrderId::from(parse_uuid(id, "transfer order ID")?);
        use_handle(handle, |commerce| {
            commerce.transfer_orders().complete_receiving(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_transfer_cancel(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = TransferOrderId::from(parse_uuid(id, "transfer order ID")?);
        use_handle(handle, |commerce| {
            commerce.transfer_orders().cancel(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}
