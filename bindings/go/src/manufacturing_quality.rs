//! Manufacturing, Quality, Backorders, Warranties, Traceability (Lots & Serials),
//! and Cost Accounting C FFI bindings for Go — completing 100% engine parity across
//! BOM (`13/13`), Production Batches (`8/8`), Work Orders (`23/23`), Quality
//! (`33/33`), Backorders (`21/21`), Warranties (`24/24`), Lots (`35/35`),
//! Serials (`36/36`), and Cost Accounting (`29/29`).
//!
//! All monetary amounts and exact quantities cross the FFI boundary as exact
//! base-10 decimal strings (never floating-point). Symbol namespaces
//! (`stateset_bom_v2_*`, `stateset_batch_*`, `stateset_wo_v2_*`,
//! `stateset_qc_*`, `stateset_bo_*`, `stateset_warranty_v2_*`,
//! `stateset_lots_*`, `stateset_serials_*`, `stateset_costing_*`) are intentionally
//! disjoint from legacy `v1.x` exports in `lib.rs` to preserve strict C ABI
//! compatibility.

use super::finance_tax::{
    bool_result, optional_json_result, parse_date_cstr, parse_decimal_str, parse_json,
    parse_json_or_default, parse_uuid, unit_result,
};
use super::*;
use crate::kernel::json_result;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use stateset_core::{
    AddLotCertificate, AddWorkOrderMaterial, AdjustLot, AllocateBackorder, BackorderFilter,
    BackorderPriority, BomFilter, CertificateType, ChangeSerialStatus, ConsumeLot,
    CostAdjustmentFilter, CostAdjustmentType, CostLayerFilter, CostLayerSource, CostMethod,
    CostTransactionFilter, CostTransactionType, CostVarianceFilter, CreateBackorder, CreateBom,
    CreateBomComponent, CreateCostAdjustment, CreateCostLayer, CreateDefectCode, CreateInspection,
    CreateInspectionItem, CreateLot, CreateNonConformance, CreateProductionBatch,
    CreateQualityHold, CreateSerialNumber, CreateSerialNumbersBulk, CreateWarranty,
    CreateWarrantyClaim, CreateWorkOrder, CreateWorkOrderTask, FulfillBackorder,
    FulfillmentSourceType, HoldType, InspectionFilter, InspectionResult, InspectionType,
    IssueCostLayers, ItemCostFilter, LotFilter, MergeLots, MoveSerial, NonConformanceFilter,
    NonConformanceSource, ProductId, ProductionBatchFilter, ProductionBatchId, QualityHoldFilter,
    RecordCostVariance, RecordInspectionResult, ReleaseQualityHold, ReserveLot,
    ReserveSerialNumber, SerialFilter, SerialHistoryFilter, SerialStatus, SetItemCost, Severity,
    SplitLot, TransferLot, TransferSerialOwnership, UpdateBackorder, UpdateBom, UpdateInspection,
    UpdateLot, UpdateNonConformance, UpdateProductionBatch, UpdateSerialNumber, UpdateWarranty,
    UpdateWarrantyClaim, UpdateWorkOrder, UpdateWorkOrderTask, VarianceType, WarrantyClaimFilter,
    WarrantyFilter, WorkOrderFilter, WorkOrderPriority, WorkOrderStock,
};
use std::str::FromStr;
use uuid::Uuid;

fn parse_required_string(raw: *const c_char, label: &str) -> Result<String, String> {
    cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))
}

fn parse_optional_nonempty(raw: *const c_char) -> Option<String> {
    cstr_to_string(raw).filter(|s| !s.is_empty())
}

fn parse_optional_uuid(raw: *const c_char, label: &str) -> Result<Option<Uuid>, String> {
    match parse_optional_nonempty(raw) {
        None => Ok(None),
        Some(text) => Uuid::parse_str(text.trim())
            .map(Some)
            .map_err(|e| format!("Invalid {label} UUID '{text}': {e}")),
    }
}

fn parse_decimal_cstr(raw: *const c_char, label: &str) -> Result<Decimal, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    parse_decimal_str(&text, label)
}

fn parse_optional_decimal_cstr(raw: *const c_char, label: &str) -> Result<Option<Decimal>, String> {
    match parse_optional_nonempty(raw) {
        None => Ok(None),
        Some(text) => parse_decimal_str(&text, label).map(Some),
    }
}

fn parse_datetime_cstr(raw: *const c_char, label: &str) -> Result<DateTime<Utc>, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    DateTime::parse_from_rfc3339(text.trim())
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| format!("Invalid {label} RFC3339 timestamp '{text}': {e}"))
}

fn parse_optional_datetime_or_now(
    raw: *const c_char,
    label: &str,
) -> Result<DateTime<Utc>, String> {
    match parse_optional_nonempty(raw) {
        None => Ok(Utc::now()),
        Some(text) => DateTime::parse_from_rfc3339(text.trim())
            .map(|dt| dt.with_timezone(&Utc))
            .map_err(|e| format!("Invalid {label} RFC3339 timestamp '{text}': {e}")),
    }
}

// =============================================================================
// Serde-Safe DTO Wrappers (for Go omitempty JSON inputs)
// =============================================================================

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateBomComponentDto {
    component_product_id: Option<ProductId>,
    component_sku: Option<String>,
    name: String,
    quantity: Decimal,
    unit_of_measure: Option<String>,
    position: Option<String>,
    notes: Option<String>,
}

impl From<CreateBomComponentDto> for CreateBomComponent {
    fn from(dto: CreateBomComponentDto) -> Self {
        Self {
            component_product_id: dto.component_product_id,
            component_sku: dto.component_sku,
            name: dto.name,
            quantity: dto.quantity,
            unit_of_measure: dto.unit_of_measure,
            position: dto.position,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateBomDto {
    product_id: ProductId,
    name: String,
    description: Option<String>,
    revision: Option<String>,
    components: Option<Vec<CreateBomComponentDto>>,
    created_by: Option<Uuid>,
}

impl From<CreateBomDto> for CreateBom {
    fn from(dto: CreateBomDto) -> Self {
        Self {
            product_id: dto.product_id,
            name: dto.name,
            description: dto.description,
            revision: dto.revision,
            components: dto.components.map(|items| items.into_iter().map(Into::into).collect()),
            created_by: dto.created_by,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateWorkOrderDto {
    stock: Option<WorkOrderStock>,
    product_id: ProductId,
    bom_id: Option<Uuid>,
    work_center_id: Option<String>,
    assigned_to: Option<Uuid>,
    priority: Option<WorkOrderPriority>,
    quantity_to_build: Decimal,
    scheduled_start: Option<DateTime<Utc>>,
    scheduled_end: Option<DateTime<Utc>>,
    notes: Option<String>,
    tasks: Option<Vec<CreateWorkOrderTask>>,
}

impl From<CreateWorkOrderDto> for CreateWorkOrder {
    fn from(dto: CreateWorkOrderDto) -> Self {
        Self {
            stock: dto.stock,
            product_id: dto.product_id,
            bom_id: dto.bom_id,
            work_center_id: dto.work_center_id,
            assigned_to: dto.assigned_to,
            priority: dto.priority,
            quantity_to_build: dto.quantity_to_build,
            scheduled_start: dto.scheduled_start,
            scheduled_end: dto.scheduled_end,
            notes: dto.notes,
            tasks: dto.tasks,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AddWorkOrderMaterialDto {
    component_id: Option<Uuid>,
    component_sku: String,
    component_name: String,
    quantity: Decimal,
}

impl From<AddWorkOrderMaterialDto> for AddWorkOrderMaterial {
    fn from(dto: AddWorkOrderMaterialDto) -> Self {
        Self {
            component_id: dto.component_id,
            component_sku: dto.component_sku,
            component_name: dto.component_name,
            quantity: dto.quantity,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateInspectionItemDto {
    sku: String,
    lot_number: Option<String>,
    serial_number: Option<String>,
    quantity_to_inspect: Decimal,
}

impl From<CreateInspectionItemDto> for CreateInspectionItem {
    fn from(dto: CreateInspectionItemDto) -> Self {
        Self {
            sku: dto.sku,
            lot_number: dto.lot_number,
            serial_number: dto.serial_number,
            quantity_to_inspect: dto.quantity_to_inspect,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateInspectionDto {
    inspection_type: InspectionType,
    reference_type: String,
    reference_id: Uuid,
    inspector_id: Option<String>,
    scheduled_at: Option<DateTime<Utc>>,
    notes: Option<String>,
    items: Vec<CreateInspectionItemDto>,
}

impl From<CreateInspectionDto> for CreateInspection {
    fn from(dto: CreateInspectionDto) -> Self {
        Self {
            inspection_type: dto.inspection_type,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            inspector_id: dto.inspector_id,
            scheduled_at: dto.scheduled_at,
            notes: dto.notes,
            items: dto.items.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RecordInspectionResultDto {
    item_id: Uuid,
    quantity_passed: Decimal,
    quantity_failed: Decimal,
    result: InspectionResult,
    defect_codes: Vec<String>,
    measurements: Option<serde_json::Value>,
    notes: Option<String>,
}

impl From<RecordInspectionResultDto> for RecordInspectionResult {
    fn from(dto: RecordInspectionResultDto) -> Self {
        Self {
            item_id: dto.item_id,
            quantity_passed: dto.quantity_passed,
            quantity_failed: dto.quantity_failed,
            result: dto.result,
            defect_codes: dto.defect_codes,
            measurements: dto.measurements,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateNonConformanceDto {
    inspection_id: Option<Uuid>,
    source: NonConformanceSource,
    severity: Severity,
    sku: String,
    lot_number: Option<String>,
    serial_number: Option<String>,
    quantity_affected: Decimal,
    description: String,
    assigned_to: Option<String>,
}

impl From<CreateNonConformanceDto> for CreateNonConformance {
    fn from(dto: CreateNonConformanceDto) -> Self {
        Self {
            inspection_id: dto.inspection_id,
            source: dto.source,
            severity: dto.severity,
            sku: dto.sku,
            lot_number: dto.lot_number,
            serial_number: dto.serial_number,
            quantity_affected: dto.quantity_affected,
            description: dto.description,
            assigned_to: dto.assigned_to,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateQualityHoldDto {
    sku: String,
    lot_number: Option<String>,
    serial_number: Option<String>,
    location_id: Option<i32>,
    quantity: Decimal,
    reason: String,
    hold_type: HoldType,
    ncr_id: Option<Uuid>,
    inspection_id: Option<Uuid>,
    placed_by: String,
    expires_at: Option<DateTime<Utc>>,
}

impl From<CreateQualityHoldDto> for CreateQualityHold {
    fn from(dto: CreateQualityHoldDto) -> Self {
        Self {
            sku: dto.sku,
            lot_number: dto.lot_number,
            serial_number: dto.serial_number,
            location_id: dto.location_id,
            quantity: dto.quantity,
            reason: dto.reason,
            hold_type: dto.hold_type,
            ncr_id: dto.ncr_id,
            inspection_id: dto.inspection_id,
            placed_by: dto.placed_by,
            expires_at: dto.expires_at,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateDefectCodeDto {
    code: String,
    name: String,
    description: Option<String>,
    category: String,
    severity: Severity,
}

impl From<CreateDefectCodeDto> for CreateDefectCode {
    fn from(dto: CreateDefectCodeDto) -> Self {
        Self {
            code: dto.code,
            name: dto.name,
            description: dto.description,
            category: dto.category,
            severity: dto.severity,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateBackorderDto {
    order_id: Uuid,
    order_line_id: Option<Uuid>,
    customer_id: Uuid,
    sku: String,
    quantity: Decimal,
    priority: Option<BackorderPriority>,
    expected_date: Option<DateTime<Utc>>,
    promised_date: Option<DateTime<Utc>>,
    source_location_id: Option<i32>,
    notes: Option<String>,
}

impl From<CreateBackorderDto> for CreateBackorder {
    fn from(dto: CreateBackorderDto) -> Self {
        Self {
            order_id: dto.order_id,
            order_line_id: dto.order_line_id,
            customer_id: dto.customer_id,
            sku: dto.sku,
            quantity: dto.quantity,
            priority: dto.priority,
            expected_date: dto.expected_date,
            promised_date: dto.promised_date,
            source_location_id: dto.source_location_id,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FulfillBackorderDto {
    backorder_id: Uuid,
    quantity: Decimal,
    source_type: FulfillmentSourceType,
    source_id: Option<Uuid>,
    notes: Option<String>,
    fulfilled_by: Option<String>,
}

impl From<FulfillBackorderDto> for FulfillBackorder {
    fn from(dto: FulfillBackorderDto) -> Self {
        Self {
            backorder_id: dto.backorder_id,
            quantity: dto.quantity,
            source_type: dto.source_type,
            source_id: dto.source_id,
            notes: dto.notes,
            fulfilled_by: dto.fulfilled_by,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AllocateBackorderDto {
    backorder_id: Uuid,
    quantity: Decimal,
    location_id: Option<i32>,
    lot_id: Option<Uuid>,
    expires_at: Option<DateTime<Utc>>,
}

impl From<AllocateBackorderDto> for AllocateBackorder {
    fn from(dto: AllocateBackorderDto) -> Self {
        Self {
            backorder_id: dto.backorder_id,
            quantity: dto.quantity,
            location_id: dto.location_id,
            lot_id: dto.lot_id,
            expires_at: dto.expires_at,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateLotDto {
    lot_number: Option<String>,
    sku: String,
    quantity: Decimal,
    production_date: Option<DateTime<Utc>>,
    expiration_date: Option<DateTime<Utc>>,
    best_before_date: Option<DateTime<Utc>>,
    supplier_lot: Option<String>,
    supplier_id: Option<Uuid>,
    work_order_id: Option<Uuid>,
    purchase_order_id: Option<Uuid>,
    cost_per_unit: Option<Decimal>,
    attributes: Option<serde_json::Value>,
    notes: Option<String>,
    initial_location_id: Option<i32>,
}

impl From<CreateLotDto> for CreateLot {
    fn from(dto: CreateLotDto) -> Self {
        Self {
            lot_number: dto.lot_number,
            sku: dto.sku,
            quantity: dto.quantity,
            production_date: dto.production_date,
            expiration_date: dto.expiration_date,
            best_before_date: dto.best_before_date,
            supplier_lot: dto.supplier_lot,
            supplier_id: dto.supplier_id,
            work_order_id: dto.work_order_id,
            purchase_order_id: dto.purchase_order_id,
            cost_per_unit: dto.cost_per_unit,
            attributes: dto.attributes,
            notes: dto.notes,
            initial_location_id: dto.initial_location_id,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AdjustLotDto {
    lot_id: Uuid,
    quantity_change: Decimal,
    reason: String,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    location_id: Option<i32>,
    performed_by: Option<String>,
}

impl From<AdjustLotDto> for AdjustLot {
    fn from(dto: AdjustLotDto) -> Self {
        Self {
            lot_id: dto.lot_id,
            quantity_change: dto.quantity_change,
            reason: dto.reason,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            location_id: dto.location_id,
            performed_by: dto.performed_by,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ConsumeLotDto {
    lot_id: Uuid,
    quantity: Decimal,
    reference_type: String,
    reference_id: Uuid,
    location_id: Option<i32>,
    performed_by: Option<String>,
}

impl From<ConsumeLotDto> for ConsumeLot {
    fn from(dto: ConsumeLotDto) -> Self {
        Self {
            lot_id: dto.lot_id,
            quantity: dto.quantity,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            location_id: dto.location_id,
            performed_by: dto.performed_by,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ReserveLotDto {
    lot_id: Uuid,
    quantity: Decimal,
    reference_type: String,
    reference_id: Uuid,
    expires_in_seconds: Option<i64>,
}

impl From<ReserveLotDto> for ReserveLot {
    fn from(dto: ReserveLotDto) -> Self {
        Self {
            lot_id: dto.lot_id,
            quantity: dto.quantity,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            expires_in_seconds: dto.expires_in_seconds,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TransferLotDto {
    lot_id: Uuid,
    quantity: Decimal,
    from_location_id: i32,
    to_location_id: i32,
    reason: Option<String>,
    performed_by: Option<String>,
}

impl From<TransferLotDto> for TransferLot {
    fn from(dto: TransferLotDto) -> Self {
        Self {
            lot_id: dto.lot_id,
            quantity: dto.quantity,
            from_location_id: dto.from_location_id,
            to_location_id: dto.to_location_id,
            reason: dto.reason,
            performed_by: dto.performed_by,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SplitLotDto {
    lot_id: Uuid,
    quantity: Decimal,
    new_lot_number: Option<String>,
    reason: Option<String>,
}

impl From<SplitLotDto> for SplitLot {
    fn from(dto: SplitLotDto) -> Self {
        Self {
            lot_id: dto.lot_id,
            quantity: dto.quantity,
            new_lot_number: dto.new_lot_number,
            reason: dto.reason,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AddLotCertificateDto {
    lot_id: Uuid,
    certificate_type: CertificateType,
    certificate_number: Option<String>,
    document_url: Option<String>,
    issued_by: Option<String>,
    issued_at: Option<DateTime<Utc>>,
    expires_at: Option<DateTime<Utc>>,
    notes: Option<String>,
}

impl From<AddLotCertificateDto> for AddLotCertificate {
    fn from(dto: AddLotCertificateDto) -> Self {
        Self {
            lot_id: dto.lot_id,
            certificate_type: dto.certificate_type,
            certificate_number: dto.certificate_number,
            document_url: dto.document_url,
            issued_by: dto.issued_by,
            issued_at: dto.issued_at,
            expires_at: dto.expires_at,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateSerialNumberDto {
    serial: Option<String>,
    sku: String,
    lot_id: Option<Uuid>,
    lot_number: Option<String>,
    location_id: Option<i32>,
    manufactured_at: Option<DateTime<Utc>>,
    notes: Option<String>,
    attributes: Option<serde_json::Value>,
}

impl From<CreateSerialNumberDto> for CreateSerialNumber {
    fn from(dto: CreateSerialNumberDto) -> Self {
        Self {
            serial: dto.serial,
            sku: dto.sku,
            lot_id: dto.lot_id,
            lot_number: dto.lot_number,
            location_id: dto.location_id,
            manufactured_at: dto.manufactured_at,
            notes: dto.notes,
            attributes: dto.attributes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateSerialNumbersBulkDto {
    sku: String,
    quantity: i32,
    prefix: Option<String>,
    lot_id: Option<Uuid>,
    lot_number: Option<String>,
    location_id: Option<i32>,
    manufactured_at: Option<DateTime<Utc>>,
}

impl From<CreateSerialNumbersBulkDto> for CreateSerialNumbersBulk {
    fn from(dto: CreateSerialNumbersBulkDto) -> Self {
        Self {
            sku: dto.sku,
            quantity: dto.quantity,
            prefix: dto.prefix,
            lot_id: dto.lot_id,
            lot_number: dto.lot_number,
            location_id: dto.location_id,
            manufactured_at: dto.manufactured_at,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ChangeSerialStatusDto {
    serial_id: Uuid,
    new_status: SerialStatus,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    location_id: Option<i32>,
    owner_id: Option<Uuid>,
    owner_type: Option<String>,
    performed_by: Option<String>,
    notes: Option<String>,
}

impl From<ChangeSerialStatusDto> for ChangeSerialStatus {
    fn from(dto: ChangeSerialStatusDto) -> Self {
        Self {
            serial_id: dto.serial_id,
            new_status: dto.new_status,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            location_id: dto.location_id,
            owner_id: dto.owner_id,
            owner_type: dto.owner_type,
            performed_by: dto.performed_by,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ReserveSerialNumberDto {
    serial_id: Uuid,
    reference_type: String,
    reference_id: Uuid,
    reserved_by: Option<String>,
    expires_in_seconds: Option<i64>,
}

impl From<ReserveSerialNumberDto> for ReserveSerialNumber {
    fn from(dto: ReserveSerialNumberDto) -> Self {
        Self {
            serial_id: dto.serial_id,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            reserved_by: dto.reserved_by,
            expires_in_seconds: dto.expires_in_seconds,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TransferSerialOwnershipDto {
    serial_id: Uuid,
    new_owner_id: Uuid,
    new_owner_type: String,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    notes: Option<String>,
}

impl From<TransferSerialOwnershipDto> for TransferSerialOwnership {
    fn from(dto: TransferSerialOwnershipDto) -> Self {
        Self {
            serial_id: dto.serial_id,
            new_owner_id: dto.new_owner_id,
            new_owner_type: dto.new_owner_type,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct MoveSerialDto {
    serial_id: Uuid,
    to_location_id: i32,
    performed_by: Option<String>,
    notes: Option<String>,
}

impl From<MoveSerialDto> for MoveSerial {
    fn from(dto: MoveSerialDto) -> Self {
        Self {
            serial_id: dto.serial_id,
            to_location_id: dto.to_location_id,
            performed_by: dto.performed_by,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateCostLayerDto {
    sku: String,
    quantity: Decimal,
    unit_cost: Decimal,
    source_type: CostLayerSource,
    source_id: Option<Uuid>,
    lot_id: Option<Uuid>,
    location_id: Option<i32>,
}

impl From<CreateCostLayerDto> for CreateCostLayer {
    fn from(dto: CreateCostLayerDto) -> Self {
        Self {
            sku: dto.sku,
            quantity: dto.quantity,
            unit_cost: dto.unit_cost,
            source_type: dto.source_type,
            source_id: dto.source_id,
            lot_id: dto.lot_id,
            location_id: dto.location_id,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct IssueCostLayersDto {
    sku: String,
    quantity: Decimal,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    notes: Option<String>,
}

impl From<IssueCostLayersDto> for IssueCostLayers {
    fn from(dto: IssueCostLayersDto) -> Self {
        Self {
            sku: dto.sku,
            quantity: dto.quantity,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RecordCostTransactionDto {
    sku: String,
    transaction_type: CostTransactionType,
    quantity: Decimal,
    unit_cost: Decimal,
    layer_id: Option<Uuid>,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    notes: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RecordCostVarianceDto {
    sku: String,
    variance_type: VarianceType,
    standard_cost: Decimal,
    actual_cost: Decimal,
    quantity: Decimal,
    reference_type: Option<String>,
    reference_id: Option<Uuid>,
    notes: Option<String>,
}

impl From<RecordCostVarianceDto> for RecordCostVariance {
    fn from(dto: RecordCostVarianceDto) -> Self {
        Self {
            sku: dto.sku,
            variance_type: dto.variance_type,
            standard_cost: dto.standard_cost,
            actual_cost: dto.actual_cost,
            quantity: dto.quantity,
            reference_type: dto.reference_type,
            reference_id: dto.reference_id,
            notes: dto.notes,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateCostAdjustmentDto {
    sku: String,
    adjustment_type: CostAdjustmentType,
    new_cost: Decimal,
    reason: String,
    created_by: Option<String>,
}

impl From<CreateCostAdjustmentDto> for CreateCostAdjustment {
    fn from(dto: CreateCostAdjustmentDto) -> Self {
        Self {
            sku: dto.sku,
            adjustment_type: dto.adjustment_type,
            new_cost: dto.new_cost,
            reason: dto.reason,
            created_by: dto.created_by,
        }
    }
}

// =============================================================================
// BOM v2 (7 remaining methods + CreateDetailed/ListFiltered -> 13/13 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bom_v2_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateBomDto = parse_json(input_json, "BOM create input")?;
        use_handle(handle, |commerce| commerce.bom().create(dto.into()).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bom_v2_get_by_number(
    handle: *mut CommerceHandle,
    bom_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = parse_required_string(bom_number, "BOM number")?;
        use_handle(handle, |commerce| {
            commerce.bom().get_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bom_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "BOM ID")?;
        let input: UpdateBom = parse_json(input_json, "BOM update input")?;
        use_handle(handle, |commerce| commerce.bom().update(id, input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bom_v2_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: BomFilter = parse_json_or_default(filter_json, "BOM filter")?;
        use_handle(handle, |commerce| commerce.bom().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bom_v2_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "BOM ID")?;
        use_handle(handle, |commerce| commerce.bom().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bom_v2_update_component(
    handle: *mut CommerceHandle,
    component_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let component_id = parse_uuid(component_id, "BOM component ID")?;
        let dto: CreateBomComponentDto = parse_json(input_json, "BOM component update input")?;
        use_handle(handle, |commerce| {
            commerce.bom().update_component(component_id, dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bom_v2_remove_component(
    handle: *mut CommerceHandle,
    component_id: *const c_char,
) -> c_int {
    let result = (|| {
        let component_id = parse_uuid(component_id, "BOM component ID")?;
        use_handle(handle, |commerce| {
            commerce.bom().remove_component(component_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bom_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: BomFilter = parse_json_or_default(filter_json, "BOM filter")?;
        use_handle(handle, |commerce| commerce.bom().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bom_v2_for_product(
    handle: *mut CommerceHandle,
    product_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let product_id = ProductId::from_uuid(parse_uuid(product_id, "product ID")?);
        use_handle(handle, |commerce| {
            commerce.bom().for_product(product_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Production Batches (8/8 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_batch_is_supported(handle: *mut CommerceHandle) -> c_int {
    let result = use_handle(handle, |commerce| Ok(commerce.production_batches().is_supported()));
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_batch_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateProductionBatch = parse_json(input_json, "production batch create input")?;
        use_handle(handle, |commerce| {
            commerce.production_batches().create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_batch_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ProductionBatchId::from_uuid(parse_uuid(id, "production batch ID")?);
        use_handle(handle, |commerce| {
            commerce.production_batches().get(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_batch_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ProductionBatchId::from_uuid(parse_uuid(id, "production batch ID")?);
        let input: UpdateProductionBatch = parse_json(input_json, "production batch update input")?;
        use_handle(handle, |commerce| {
            commerce.production_batches().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_batch_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ProductionBatchFilter =
            parse_json_or_default(filter_json, "production batch filter")?;
        use_handle(handle, |commerce| {
            commerce.production_batches().list(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_batch_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    let result = (|| {
        let id = ProductionBatchId::from_uuid(parse_uuid(id, "production batch ID")?);
        use_handle(handle, |commerce| {
            commerce.production_batches().delete(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_batch_add_work_orders(
    handle: *mut CommerceHandle,
    id: *const c_char,
    work_order_ids_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ProductionBatchId::from_uuid(parse_uuid(id, "production batch ID")?);
        let work_order_ids: Vec<Uuid> = parse_json(work_order_ids_json, "work order IDs")?;
        use_handle(handle, |commerce| {
            commerce
                .production_batches()
                .add_work_orders(id, work_order_ids)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_batch_remove_work_order(
    handle: *mut CommerceHandle,
    id: *const c_char,
    work_order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = ProductionBatchId::from_uuid(parse_uuid(id, "production batch ID")?);
        let work_order_id = parse_uuid(work_order_id, "work order ID")?;
        use_handle(handle, |commerce| {
            commerce
                .production_batches()
                .remove_work_order(id, work_order_id)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Work Orders v2 (17 remaining methods + CreateDetailed/ListFiltered -> 23/23 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateWorkOrderDto = parse_json(input_json, "work order create input")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().create(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_get_by_number(
    handle: *mut CommerceHandle,
    work_order_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = parse_required_string(work_order_number, "work order number")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().get_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "work order ID")?;
        let input: UpdateWorkOrder = parse_json(input_json, "work order update input")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WorkOrderFilter = parse_json_or_default(filter_json, "work order filter")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().list(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "work order ID")?;
        use_handle(handle, |commerce| commerce.work_orders().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_hold(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "work order ID")?;
        use_handle(handle, |commerce| commerce.work_orders().hold(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_resume(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "work order ID")?;
        use_handle(handle, |commerce| commerce.work_orders().resume(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_add_task(
    handle: *mut CommerceHandle,
    work_order_id: *const c_char,
    task_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let work_order_id = parse_uuid(work_order_id, "work order ID")?;
        let task: CreateWorkOrderTask = parse_json(task_json, "work order task input")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().add_task(work_order_id, task).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_update_task(
    handle: *mut CommerceHandle,
    task_id: *const c_char,
    task_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let task_id = parse_uuid(task_id, "work order task ID")?;
        let task: UpdateWorkOrderTask = parse_json(task_json, "work order task update input")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().update_task(task_id, task).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_remove_task(
    handle: *mut CommerceHandle,
    task_id: *const c_char,
) -> c_int {
    let result = (|| {
        let task_id = parse_uuid(task_id, "work order task ID")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().remove_task(task_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_get_tasks(
    handle: *mut CommerceHandle,
    work_order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let work_order_id = parse_uuid(work_order_id, "work order ID")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().get_tasks(work_order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_start_task(
    handle: *mut CommerceHandle,
    task_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let task_id = parse_uuid(task_id, "work order task ID")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().start_task(task_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_complete_task(
    handle: *mut CommerceHandle,
    task_id: *const c_char,
    actual_hours: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let task_id = parse_uuid(task_id, "work order task ID")?;
        let actual_hours = parse_optional_decimal_cstr(actual_hours, "actual_hours")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().complete_task(task_id, actual_hours).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_add_material(
    handle: *mut CommerceHandle,
    work_order_id: *const c_char,
    material_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let work_order_id = parse_uuid(work_order_id, "work order ID")?;
        let dto: AddWorkOrderMaterialDto = parse_json(material_json, "work order material input")?;
        use_handle(handle, |commerce| {
            commerce
                .work_orders()
                .add_material(work_order_id, dto.into())
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_consume_material(
    handle: *mut CommerceHandle,
    material_id: *const c_char,
    quantity: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let material_id = parse_uuid(material_id, "work order material ID")?;
        let quantity = parse_decimal_cstr(quantity, "quantity")?;
        use_handle(handle, |commerce| {
            commerce
                .work_orders()
                .consume_material(material_id, quantity)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_get_materials(
    handle: *mut CommerceHandle,
    work_order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let work_order_id = parse_uuid(work_order_id, "work order ID")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().get_materials(work_order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WorkOrderFilter = parse_json_or_default(filter_json, "work order filter")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().count(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_for_product(
    handle: *mut CommerceHandle,
    product_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let product_id = ProductId::from_uuid(parse_uuid(product_id, "product ID")?);
        use_handle(handle, |commerce| {
            commerce.work_orders().for_product(product_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_wo_v2_for_bom(
    handle: *mut CommerceHandle,
    bom_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let bom_id = parse_uuid(bom_id, "BOM ID")?;
        use_handle(handle, |commerce| {
            commerce.work_orders().for_bom(bom_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Quality Control (33/33 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_create_inspection(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateInspectionDto = parse_json(input_json, "inspection create input")?;
        use_handle(handle, |commerce| {
            commerce.quality().create_inspection(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_inspection(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "inspection ID")?;
        use_handle(handle, |commerce| {
            commerce.quality().get_inspection(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_inspection_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = parse_required_string(number, "inspection number")?;
        use_handle(handle, |commerce| {
            commerce.quality().get_inspection_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_list_inspections(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: InspectionFilter = parse_json_or_default(filter_json, "inspection filter")?;
        use_handle(handle, |commerce| {
            commerce.quality().list_inspections(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_update_inspection(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "inspection ID")?;
        let input: UpdateInspection = parse_json(input_json, "inspection update input")?;
        use_handle(handle, |commerce| {
            commerce.quality().update_inspection(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_start_inspection(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "inspection ID")?;
        use_handle(handle, |commerce| {
            commerce.quality().start_inspection(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_record_inspection_result(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: RecordInspectionResultDto =
            parse_json(input_json, "record inspection result input")?;
        use_handle(handle, |commerce| {
            commerce.quality().record_inspection_result(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_inspection_items(
    handle: *mut CommerceHandle,
    inspection_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let inspection_id = parse_uuid(inspection_id, "inspection ID")?;
        use_handle(handle, |commerce| {
            commerce.quality().get_inspection_items(inspection_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_complete_inspection(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "inspection ID")?;
        use_handle(handle, |commerce| {
            commerce.quality().complete_inspection(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_delete_inspection(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "inspection ID")?;
        use_handle(handle, |commerce| {
            commerce.quality().delete_inspection(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_count_inspections(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: InspectionFilter = parse_json_or_default(filter_json, "inspection filter")?;
        use_handle(handle, |commerce| {
            commerce.quality().count_inspections(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_create_ncr(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateNonConformanceDto = parse_json(input_json, "NCR create input")?;
        use_handle(handle, |commerce| {
            commerce.quality().create_ncr(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_ncr(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "NCR ID")?;
        use_handle(handle, |commerce| commerce.quality().get_ncr(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_ncr_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = parse_required_string(number, "NCR number")?;
        use_handle(handle, |commerce| {
            commerce.quality().get_ncr_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_list_ncrs(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: NonConformanceFilter = parse_json_or_default(filter_json, "NCR filter")?;
        use_handle(handle, |commerce| {
            commerce.quality().list_ncrs(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_update_ncr(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "NCR ID")?;
        let input: UpdateNonConformance = parse_json(input_json, "NCR update input")?;
        use_handle(handle, |commerce| {
            commerce.quality().update_ncr(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_close_ncr(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "NCR ID")?;
        use_handle(handle, |commerce| commerce.quality().close_ncr(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_cancel_ncr(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "NCR ID")?;
        use_handle(handle, |commerce| commerce.quality().cancel_ncr(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_count_ncrs(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: NonConformanceFilter = parse_json_or_default(filter_json, "NCR filter")?;
        use_handle(handle, |commerce| {
            commerce.quality().count_ncrs(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_create_hold(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateQualityHoldDto = parse_json(input_json, "quality hold create input")?;
        use_handle(handle, |commerce| {
            commerce.quality().create_hold(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_hold(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "quality hold ID")?;
        use_handle(handle, |commerce| commerce.quality().get_hold(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_list_holds(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: QualityHoldFilter = parse_json_or_default(filter_json, "quality hold filter")?;
        use_handle(handle, |commerce| {
            commerce.quality().list_holds(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_release_hold(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "quality hold ID")?;
        let input: ReleaseQualityHold = parse_json(input_json, "quality hold release input")?;
        use_handle(handle, |commerce| {
            commerce.quality().release_hold(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_active_holds_for_sku(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.quality().get_active_holds_for_sku(&sku).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_active_holds_for_lot(
    handle: *mut CommerceHandle,
    lot_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_number = parse_required_string(lot_number, "lot number")?;
        use_handle(handle, |commerce| {
            commerce.quality().get_active_holds_for_lot(&lot_number).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_count_active_holds(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.quality().count_active_holds().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_create_defect_code(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateDefectCodeDto = parse_json(input_json, "defect code create input")?;
        use_handle(handle, |commerce| {
            commerce.quality().create_defect_code(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_defect_code(
    handle: *mut CommerceHandle,
    code: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let code = parse_required_string(code, "defect code")?;
        use_handle(handle, |commerce| {
            commerce.quality().get_defect_code(&code).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_list_defect_codes(
    handle: *mut CommerceHandle,
    category: *const c_char,
) -> *mut c_char {
    let category = parse_optional_nonempty(category);
    let result = use_handle(handle, |commerce| {
        commerce.quality().list_defect_codes(category.as_deref()).map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_deactivate_defect_code(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "defect code ID")?;
        use_handle(handle, |commerce| {
            commerce.quality().deactivate_defect_code(id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_pending_inspections(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.quality().get_pending_inspections().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_open_ncrs(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.quality().get_open_ncrs().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_qc_get_active_holds(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.quality().get_active_holds().map_err(|e| e.to_string())
    });
    json_result(result)
}

// =============================================================================
// Backorder Management (21/21 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateBackorderDto = parse_json(input_json, "backorder create input")?;
        use_handle(handle, |commerce| {
            commerce.backorder().create_backorder(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_get(handle: *mut CommerceHandle, id: *const c_char) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "backorder ID")?;
        use_handle(handle, |commerce| {
            commerce.backorder().get_backorder(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_get_by_number(
    handle: *mut CommerceHandle,
    number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let number = parse_required_string(number, "backorder number")?;
        use_handle(handle, |commerce| {
            commerce.backorder().get_backorder_by_number(&number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "backorder ID")?;
        let input: UpdateBackorder = parse_json(input_json, "backorder update input")?;
        use_handle(handle, |commerce| {
            commerce.backorder().update_backorder(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: BackorderFilter = parse_json_or_default(filter_json, "backorder filter")?;
        use_handle(handle, |commerce| {
            commerce.backorder().list_backorders(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_cancel(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "backorder ID")?;
        use_handle(handle, |commerce| {
            commerce.backorder().cancel_backorder(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = parse_uuid(order_id, "order ID")?;
        use_handle(handle, |commerce| {
            commerce.backorder().get_backorders_for_order(order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_for_customer(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = parse_uuid(customer_id, "customer ID")?;
        use_handle(handle, |commerce| {
            commerce.backorder().get_backorders_for_customer(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_for_sku(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.backorder().get_backorders_for_sku(&sku).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_fulfill(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: FulfillBackorderDto = parse_json(input_json, "fulfill backorder input")?;
        use_handle(handle, |commerce| {
            commerce.backorder().fulfill_backorder(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_get_fulfillment_history(
    handle: *mut CommerceHandle,
    backorder_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let backorder_id = parse_uuid(backorder_id, "backorder ID")?;
        use_handle(handle, |commerce| {
            commerce.backorder().get_fulfillment_history(backorder_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_allocate(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: AllocateBackorderDto = parse_json(input_json, "allocate backorder input")?;
        use_handle(handle, |commerce| {
            commerce.backorder().allocate_backorder(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_get_allocations(
    handle: *mut CommerceHandle,
    backorder_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let backorder_id = parse_uuid(backorder_id, "backorder ID")?;
        use_handle(handle, |commerce| {
            commerce.backorder().get_allocations(backorder_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_release_allocation(
    handle: *mut CommerceHandle,
    allocation_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let allocation_id = parse_uuid(allocation_id, "allocation ID")?;
        use_handle(handle, |commerce| {
            commerce.backorder().release_allocation(allocation_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_confirm_allocation(
    handle: *mut CommerceHandle,
    allocation_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let allocation_id = parse_uuid(allocation_id, "allocation ID")?;
        use_handle(handle, |commerce| {
            commerce.backorder().confirm_allocation(allocation_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_expire_allocations(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.backorder().expire_allocations().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_auto_allocate(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.backorder().auto_allocate_inventory(&sku).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_get_summary(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.backorder().get_summary().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_get_sku_summary(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.backorder().get_sku_summary(&sku).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_get_overdue(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.backorder().get_overdue_backorders().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_bo_count_pending(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.backorder().count_pending().map_err(|e| e.to_string())
    });
    json_result(result)
}

// =============================================================================
// Warranties v2 (17 remaining methods + CreateDetailed/ListFiltered -> 24/24 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateWarranty = parse_json(input_json, "warranty create input")?;
        use_handle(handle, |commerce| {
            commerce.warranties().create(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_get_by_number(
    handle: *mut CommerceHandle,
    warranty_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let warranty_number = parse_required_string(warranty_number, "warranty number")?;
        use_handle(handle, |commerce| {
            commerce.warranties().get_by_number(&warranty_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_get_by_serial(
    handle: *mut CommerceHandle,
    serial_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let serial_number = parse_required_string(serial_number, "serial number")?;
        use_handle(handle, |commerce| {
            commerce.warranties().get_by_serial(&serial_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "warranty ID")?;
        let input: UpdateWarranty = parse_json(input_json, "warranty update input")?;
        use_handle(handle, |commerce| {
            commerce.warranties().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WarrantyFilter = parse_json_or_default(filter_json, "warranty filter")?;
        use_handle(handle, |commerce| commerce.warranties().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_for_customer(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = parse_uuid(customer_id, "customer ID")?;
        use_handle(handle, |commerce| {
            commerce.warranties().for_customer(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_for_order(
    handle: *mut CommerceHandle,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let order_id = parse_uuid(order_id, "order ID")?;
        use_handle(handle, |commerce| {
            commerce.warranties().for_order(order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_expire(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "warranty ID")?;
        use_handle(handle, |commerce| commerce.warranties().expire(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_void(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "warranty ID")?;
        use_handle(handle, |commerce| commerce.warranties().void(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_transfer(
    handle: *mut CommerceHandle,
    id: *const c_char,
    new_customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "warranty ID")?;
        let new_customer_id = parse_uuid(new_customer_id, "new customer ID")?;
        use_handle(handle, |commerce| {
            commerce.warranties().transfer(id, new_customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_is_valid(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "warranty ID")?;
        use_handle(handle, |commerce| commerce.warranties().is_valid(id).map_err(|e| e.to_string()))
    })();
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_create_claim(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: CreateWarrantyClaim = parse_json(input_json, "warranty claim create input")?;
        use_handle(handle, |commerce| {
            commerce.warranties().create_claim(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_get_claim(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "warranty claim ID")?;
        use_handle(handle, |commerce| {
            commerce.warranties().get_claim(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_get_claim_by_number(
    handle: *mut CommerceHandle,
    claim_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let claim_number = parse_required_string(claim_number, "claim number")?;
        use_handle(handle, |commerce| {
            commerce.warranties().get_claim_by_number(&claim_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_update_claim(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "warranty claim ID")?;
        let input: UpdateWarrantyClaim = parse_json(input_json, "warranty claim update input")?;
        use_handle(handle, |commerce| {
            commerce.warranties().update_claim(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_get_claims(
    handle: *mut CommerceHandle,
    warranty_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let warranty_id = parse_uuid(warranty_id, "warranty ID")?;
        use_handle(handle, |commerce| {
            commerce.warranties().get_claims(warranty_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_list_claims(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WarrantyClaimFilter =
            parse_json_or_default(filter_json, "warranty claim filter")?;
        use_handle(handle, |commerce| {
            commerce.warranties().list_claims(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_cancel_claim(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "warranty claim ID")?;
        use_handle(handle, |commerce| {
            commerce.warranties().cancel_claim(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WarrantyFilter = parse_json_or_default(filter_json, "warranty filter")?;
        use_handle(handle, |commerce| {
            commerce.warranties().count(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_warranty_v2_count_claims(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: WarrantyClaimFilter =
            parse_json_or_default(filter_json, "warranty claim filter")?;
        use_handle(handle, |commerce| {
            commerce.warranties().count_claims(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

// =============================================================================
// Lot & Batch Traceability (35/35 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateLotDto = parse_json(input_json, "lot create input")?;
        use_handle(handle, |commerce| commerce.lots().create(dto.into()).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get(handle: *mut CommerceHandle, id: *const c_char) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "lot ID")?;
        use_handle(handle, |commerce| commerce.lots().get(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_by_number(
    handle: *mut CommerceHandle,
    lot_number: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_number = parse_required_string(lot_number, "lot number")?;
        use_handle(handle, |commerce| {
            commerce.lots().get_by_number(&lot_number).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: LotFilter = parse_json_or_default(filter_json, "lot filter")?;
        use_handle(handle, |commerce| commerce.lots().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "lot ID")?;
        let input: UpdateLot = parse_json(input_json, "lot update input")?;
        use_handle(handle, |commerce| commerce.lots().update(id, input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "lot ID")?;
        use_handle(handle, |commerce| commerce.lots().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_quarantine(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "lot ID")?;
        let reason = parse_required_string(reason, "quarantine reason")?;
        use_handle(handle, |commerce| {
            commerce.lots().quarantine(id, &reason).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_release_quarantine(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "lot ID")?;
        use_handle(handle, |commerce| {
            commerce.lots().release_quarantine(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_adjust(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: AdjustLotDto = parse_json(input_json, "adjust lot input")?;
        use_handle(handle, |commerce| commerce.lots().adjust(dto.into()).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_consume(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: ConsumeLotDto = parse_json(input_json, "consume lot input")?;
        use_handle(handle, |commerce| {
            commerce.lots().consume(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_reserve(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: ReserveLotDto = parse_json(input_json, "reserve lot input")?;
        use_handle(handle, |commerce| {
            commerce.lots().reserve(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_release_reservation(
    handle: *mut CommerceHandle,
    reservation_id: *const c_char,
) -> c_int {
    let result = (|| {
        let reservation_id = parse_uuid(reservation_id, "lot reservation ID")?;
        use_handle(handle, |commerce| {
            commerce.lots().release_reservation(reservation_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_confirm_reservation(
    handle: *mut CommerceHandle,
    reservation_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let reservation_id = parse_uuid(reservation_id, "lot reservation ID")?;
        use_handle(handle, |commerce| {
            commerce.lots().confirm_reservation(reservation_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_transfer(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: TransferLotDto = parse_json(input_json, "transfer lot input")?;
        use_handle(handle, |commerce| {
            commerce.lots().transfer(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_split(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: SplitLotDto = parse_json(input_json, "split lot input")?;
        use_handle(handle, |commerce| commerce.lots().split(dto.into()).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_merge(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: MergeLots = parse_json(input_json, "merge lots input")?;
        use_handle(handle, |commerce| commerce.lots().merge(input).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_add_certificate(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: AddLotCertificateDto = parse_json(input_json, "add lot certificate input")?;
        use_handle(handle, |commerce| {
            commerce.lots().add_certificate(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_certificates(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        use_handle(handle, |commerce| {
            commerce.lots().get_certificates(lot_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_delete_certificate(
    handle: *mut CommerceHandle,
    certificate_id: *const c_char,
) -> c_int {
    let result = (|| {
        let certificate_id = parse_uuid(certificate_id, "certificate ID")?;
        use_handle(handle, |commerce| {
            commerce.lots().delete_certificate(certificate_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_locations(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        use_handle(handle, |commerce| {
            commerce.lots().get_locations(lot_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_quantity_at_location(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
    location_id: c_int,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        use_handle(handle, |commerce| {
            commerce.lots().get_quantity_at_location(lot_id, location_id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_parents(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        use_handle(handle, |commerce| {
            commerce.lots().get_parents(lot_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_children(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        use_handle(handle, |commerce| {
            commerce.lots().get_children(lot_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_transactions(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
    limit: c_int,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        let limit = if limit <= 0 { 100 } else { limit as u32 };
        use_handle(handle, |commerce| {
            commerce.lots().get_transactions(lot_id, limit).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_trace(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        use_handle(handle, |commerce| commerce.lots().trace(lot_id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_expiring_lots(
    handle: *mut CommerceHandle,
    days: c_int,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.lots().get_expiring_lots(days).map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_expired_lots(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.lots().get_expired_lots().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_expire_lots(handle: *mut CommerceHandle) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.lots().expire_lots().map_err(|e| e.to_string()));
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_release_expired_reservations(
    handle: *mut CommerceHandle,
    now_rfc3339: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let now = parse_optional_datetime_or_now(now_rfc3339, "now")?;
        use_handle(handle, |commerce| {
            commerce.lots().release_expired_reservations(now).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_available_lots_for_sku(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.lots().get_available_lots_for_sku(&sku).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: LotFilter = parse_json_or_default(filter_json, "lot filter")?;
        use_handle(handle, |commerce| commerce.lots().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_create_batch(
    handle: *mut CommerceHandle,
    inputs_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dtos: Vec<CreateLotDto> = parse_json(inputs_json, "lot batch inputs")?;
        let inputs: Vec<CreateLot> = dtos.into_iter().map(Into::into).collect();
        use_handle(handle, |commerce| {
            commerce.lots().create_batch(inputs).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_batch(
    handle: *mut CommerceHandle,
    ids_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let ids: Vec<Uuid> = parse_json(ids_json, "lot IDs")?;
        use_handle(handle, |commerce| commerce.lots().get_batch(ids).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_active_lots(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.lots().get_active_lots(&sku).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_lots_get_quarantined(handle: *mut CommerceHandle) -> *mut c_char {
    let result =
        use_handle(handle, |commerce| commerce.lots().get_quarantined().map_err(|e| e.to_string()));
    json_result(result)
}

// =============================================================================
// Serial Number Management (36/36 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateSerialNumberDto = parse_json(input_json, "serial create input")?;
        use_handle(handle, |commerce| {
            commerce.serials().create(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_create_bulk(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateSerialNumbersBulkDto = parse_json(input_json, "serial bulk create input")?;
        use_handle(handle, |commerce| {
            commerce.serials().create_bulk(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        use_handle(handle, |commerce| commerce.serials().get(id).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_get_by_serial(
    handle: *mut CommerceHandle,
    serial: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let serial = parse_required_string(serial, "serial")?;
        use_handle(handle, |commerce| {
            commerce.serials().get_by_serial(&serial).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: SerialFilter = parse_json_or_default(filter_json, "serial filter")?;
        use_handle(handle, |commerce| commerce.serials().list(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        let input: UpdateSerialNumber = parse_json(input_json, "serial update input")?;
        use_handle(handle, |commerce| {
            commerce.serials().update(id, input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        use_handle(handle, |commerce| commerce.serials().delete(id).map_err(|e| e.to_string()))
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_change_status(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: ChangeSerialStatusDto = parse_json(input_json, "change serial status input")?;
        use_handle(handle, |commerce| {
            commerce.serials().change_status(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_mark_sold(
    handle: *mut CommerceHandle,
    id: *const c_char,
    customer_id: *const c_char,
    order_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        let customer_id = parse_uuid(customer_id, "customer ID")?;
        let order_id = parse_optional_uuid(order_id, "order ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().mark_sold(id, customer_id, order_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_mark_shipped(
    handle: *mut CommerceHandle,
    id: *const c_char,
    shipment_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        let shipment_id = parse_uuid(shipment_id, "shipment ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().mark_shipped(id, shipment_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_mark_returned(
    handle: *mut CommerceHandle,
    id: *const c_char,
    return_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        let return_id = parse_uuid(return_id, "return ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().mark_returned(id, return_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_activate(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        use_handle(handle, |commerce| commerce.serials().activate(id).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_quarantine(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        let reason = parse_required_string(reason, "quarantine reason")?;
        use_handle(handle, |commerce| {
            commerce.serials().quarantine(id, &reason).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_release_quarantine(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().release_quarantine(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_quarantine_for_lot(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        let reason = parse_required_string(reason, "quarantine reason")?;
        use_handle(handle, |commerce| {
            commerce.serials().quarantine_for_lot(lot_id, &reason).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_release_quarantine_for_lot(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().release_quarantine_for_lot(lot_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_scrap(
    handle: *mut CommerceHandle,
    id: *const c_char,
    reason: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "serial ID")?;
        let reason = parse_required_string(reason, "scrap reason")?;
        use_handle(handle, |commerce| {
            commerce.serials().scrap(id, &reason).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_reserve(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: ReserveSerialNumberDto = parse_json(input_json, "reserve serial input")?;
        use_handle(handle, |commerce| {
            commerce.serials().reserve(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_release_reservation(
    handle: *mut CommerceHandle,
    reservation_id: *const c_char,
) -> c_int {
    let result = (|| {
        let reservation_id = parse_uuid(reservation_id, "serial reservation ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().release_reservation(reservation_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_confirm_reservation(
    handle: *mut CommerceHandle,
    reservation_id: *const c_char,
) -> c_int {
    let result = (|| {
        let reservation_id = parse_uuid(reservation_id, "serial reservation ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().confirm_reservation(reservation_id).map_err(|e| e.to_string())
        })
    })();
    unit_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_get_reservation(
    handle: *mut CommerceHandle,
    reservation_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let reservation_id = parse_uuid(reservation_id, "serial reservation ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().get_reservation(reservation_id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_release_expired_reservations(
    handle: *mut CommerceHandle,
    now_rfc3339: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let now = parse_optional_datetime_or_now(now_rfc3339, "now")?;
        use_handle(handle, |commerce| {
            commerce.serials().release_expired_reservations(now).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_move_serial(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: MoveSerialDto = parse_json(input_json, "move serial input")?;
        use_handle(handle, |commerce| {
            commerce.serials().move_serial(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_transfer_ownership(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: TransferSerialOwnershipDto =
            parse_json(input_json, "transfer serial ownership input")?;
        use_handle(handle, |commerce| {
            commerce.serials().transfer_ownership(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_get_history(
    handle: *mut CommerceHandle,
    serial_id: *const c_char,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let serial_id = parse_uuid(serial_id, "serial ID")?;
        let filter: SerialHistoryFilter =
            parse_json_or_default(filter_json, "serial history filter")?;
        use_handle(handle, |commerce| {
            commerce.serials().get_history(serial_id, filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_lookup(
    handle: *mut CommerceHandle,
    serial: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let serial = parse_required_string(serial, "serial")?;
        use_handle(handle, |commerce| commerce.serials().lookup(&serial).map_err(|e| e.to_string()))
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_validate(
    handle: *mut CommerceHandle,
    serial: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let serial = parse_required_string(serial, "serial")?;
        use_handle(handle, |commerce| {
            commerce.serials().validate(&serial).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_get_available(
    handle: *mut CommerceHandle,
    sku: *const c_char,
    limit: c_int,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        let limit = if limit <= 0 { 100 } else { limit as u32 };
        use_handle(handle, |commerce| {
            commerce.serials().get_available(&sku, limit).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_get_for_lot(
    handle: *mut CommerceHandle,
    lot_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let lot_id = parse_uuid(lot_id, "lot ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().get_for_lot(lot_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_get_for_customer(
    handle: *mut CommerceHandle,
    customer_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let customer_id = parse_uuid(customer_id, "customer ID")?;
        use_handle(handle, |commerce| {
            commerce.serials().get_for_customer(customer_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_count(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: SerialFilter = parse_json_or_default(filter_json, "serial filter")?;
        use_handle(handle, |commerce| commerce.serials().count(filter).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_create_batch(
    handle: *mut CommerceHandle,
    inputs_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dtos: Vec<CreateSerialNumberDto> = parse_json(inputs_json, "serial batch inputs")?;
        let inputs: Vec<CreateSerialNumber> = dtos.into_iter().map(Into::into).collect();
        use_handle(handle, |commerce| {
            commerce.serials().create_batch(inputs).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_get_batch(
    handle: *mut CommerceHandle,
    ids_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let ids: Vec<Uuid> = parse_json(ids_json, "serial IDs")?;
        use_handle(handle, |commerce| commerce.serials().get_batch(ids).map_err(|e| e.to_string()))
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_get_batch_by_serial(
    handle: *mut CommerceHandle,
    serials_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let serials: Vec<String> = parse_json(serials_json, "serial numbers")?;
        use_handle(handle, |commerce| {
            commerce.serials().get_batch_by_serial(serials).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_is_available(
    handle: *mut CommerceHandle,
    serial: *const c_char,
) -> c_int {
    let result = (|| {
        let serial = parse_required_string(serial, "serial")?;
        use_handle(handle, |commerce| {
            commerce.serials().is_available(&serial).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_serials_can_ship(
    handle: *mut CommerceHandle,
    serial: *const c_char,
) -> c_int {
    let result = (|| {
        let serial = parse_required_string(serial, "serial")?;
        use_handle(handle, |commerce| {
            commerce.serials().can_ship(&serial).map_err(|e| e.to_string())
        })
    })();
    bool_result(result)
}

// =============================================================================
// Cost Accounting (29/29 parity)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_transaction_cogs(
    handle: *mut CommerceHandle,
    from_date: *const c_char,
    to_date: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let from = parse_date_cstr(from_date, "from_date")?;
        let to = parse_date_cstr(to_date, "to_date")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().transaction_cogs(from, to).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_close_books_check(handle: *mut CommerceHandle) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.cost_accounting().close_books_check().map_err(|e| e.to_string())
    });
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_get_item_cost(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().get_item_cost(&sku).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_set_item_cost(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let input: SetItemCost = parse_json(input_json, "set item cost input")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().set_item_cost(input).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_list_item_costs(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: ItemCostFilter = parse_json_or_default(filter_json, "item cost filter")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().list_item_costs(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_update_average_cost(
    handle: *mut CommerceHandle,
    sku: *const c_char,
    quantity: *const c_char,
    unit_cost: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        let quantity = parse_decimal_cstr(quantity, "quantity")?;
        let unit_cost = parse_decimal_cstr(unit_cost, "unit_cost")?;
        use_handle(handle, |commerce| {
            commerce
                .cost_accounting()
                .update_average_cost(&sku, quantity, unit_cost)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_update_last_cost(
    handle: *mut CommerceHandle,
    sku: *const c_char,
    unit_cost: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        let unit_cost = parse_decimal_cstr(unit_cost, "unit_cost")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().update_last_cost(&sku, unit_cost).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_create_cost_layer(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateCostLayerDto = parse_json(input_json, "create cost layer input")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().create_cost_layer(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_get_cost_layer(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cost layer ID")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().get_cost_layer(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_list_cost_layers(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CostLayerFilter = parse_json_or_default(filter_json, "cost layer filter")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().list_cost_layers(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_issue_fifo(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: IssueCostLayersDto = parse_json(input_json, "issue FIFO input")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().issue_fifo(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_issue_lifo(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: IssueCostLayersDto = parse_json(input_json, "issue LIFO input")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().issue_lifo(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_get_layers_remaining(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().get_layers_remaining(&sku).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_record_cost_transaction(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: RecordCostTransactionDto =
            parse_json(input_json, "record cost transaction input")?;
        use_handle(handle, |commerce| {
            commerce
                .cost_accounting()
                .record_cost_transaction(
                    &dto.sku,
                    dto.transaction_type,
                    dto.quantity,
                    dto.unit_cost,
                    dto.layer_id,
                    dto.reference_type.as_deref(),
                    dto.reference_id,
                    dto.notes.as_deref(),
                )
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_list_cost_transactions(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CostTransactionFilter =
            parse_json_or_default(filter_json, "cost transaction filter")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().list_cost_transactions(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_record_variance(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: RecordCostVarianceDto = parse_json(input_json, "record cost variance input")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().record_variance(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_list_variances(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CostVarianceFilter =
            parse_json_or_default(filter_json, "cost variance filter")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().list_variances(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_get_variance_summary(
    handle: *mut CommerceHandle,
    from_rfc3339: *const c_char,
    to_rfc3339: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let from = parse_datetime_cstr(from_rfc3339, "from")?;
        let to = parse_datetime_cstr(to_rfc3339, "to")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().get_variance_summary(from, to).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_create_adjustment(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let dto: CreateCostAdjustmentDto = parse_json(input_json, "create cost adjustment input")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().create_adjustment(dto.into()).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_get_adjustment(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cost adjustment ID")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().get_adjustment(id).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_list_adjustments(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let filter: CostAdjustmentFilter =
            parse_json_or_default(filter_json, "cost adjustment filter")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().list_adjustments(filter).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_approve_adjustment(
    handle: *mut CommerceHandle,
    id: *const c_char,
    approved_by: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cost adjustment ID")?;
        let approved_by = parse_required_string(approved_by, "approved_by")?;
        use_handle(handle, |commerce| {
            commerce
                .cost_accounting()
                .approve_adjustment(id, &approved_by)
                .map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_apply_adjustment(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cost adjustment ID")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().apply_adjustment(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_reject_adjustment(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let id = parse_uuid(id, "cost adjustment ID")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().reject_adjustment(id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_calculate_rollup(
    handle: *mut CommerceHandle,
    sku: *const c_char,
    bom_id: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        let bom_id = parse_optional_uuid(bom_id, "BOM ID")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().calculate_rollup(&sku, bom_id).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_get_rollup(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().get_rollup(&sku).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_get_inventory_valuation(
    handle: *mut CommerceHandle,
    cost_method: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let method_text = parse_required_string(cost_method, "cost method")?;
        let method = CostMethod::from_str(method_text.trim())
            .map_err(|e| format!("Invalid cost method '{method_text}': {e}"))?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().get_inventory_valuation(method).map_err(|e| e.to_string())
        })
    })();
    json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_get_sku_cost_summary(
    handle: *mut CommerceHandle,
    sku: *const c_char,
) -> *mut c_char {
    let result = (|| {
        let sku = parse_required_string(sku, "SKU")?;
        use_handle(handle, |commerce| {
            commerce.cost_accounting().get_sku_cost_summary(&sku).map_err(|e| e.to_string())
        })
    })();
    optional_json_result(result)
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_costing_get_total_inventory_value(
    handle: *mut CommerceHandle,
) -> *mut c_char {
    let result = use_handle(handle, |commerce| {
        commerce.cost_accounting().get_total_inventory_value().map_err(|e| e.to_string())
    });
    json_result(result)
}
