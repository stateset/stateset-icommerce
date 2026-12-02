//! Catalog, Pricing, Integrations, Maintenance & Operational Snapshot C FFI bindings for Go.
//!
//! Completes 100% engine coverage across all 16 domains:
//! - Activity Logs (`5/5`)
//! - Channels (`9/9`)
//! - Custom Objects (`12/12`)
//! - EDI Documents (`6/6`)
//! - Integration Field Mappings (`9/9`)
//! - Integration Mappings (`8/8`)
//! - Maintenance (`10/10`)
//! - Price Levels (`9/9`)
//! - Price Schedules (`10/10`)
//! - Print Stations (`9/9`)
//! - Purgatory (`7/7`)
//! - Search Config (`8/8`)
//! - Stock Snapshots (`7/7`)
//! - Supplier SKUs (`7/7`)
//! - Topology Snapshots (`6/6`)
//! - Units of Measure (`11/11`)
//!
//! All monetary amounts, prices, quantities, and conversion factors cross the FFI
//! boundary as exact base-10 decimal strings (never floating-point).

use super::finance_tax::{
    bool_result, optional_json_result, parse_date_cstr, parse_decimal_str, parse_json,
    parse_json_or_default, parse_uuid, unit_result,
};
use super::*;
use crate::kernel::json_result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use stateset_core::{
    ActivityLogFilter, ActivityLogId, ActorKind, BoostRule, BulkSupplierSkuItem, CaptureStockLine,
    CaptureStockSnapshot, CaptureTopologySnapshot, ChannelFilter, ChannelId,
    ChannelProductSyncItem, ChannelType, ConversionRuleType, CreateChannel, CreateCustomObject,
    CreateCustomObjectType, CreateEdiDocument, CreateIntegrationFieldMapping,
    CreateIntegrationMapping, CreatePriceLevel, CreatePriceSchedule, CreatePrintStation,
    CreateSearchConfig, CreateSupplierSku, CreateUnitClass, CreateUnitConversionRule,
    CreateUnitOfMeasure, CurrencyCode, CustomFieldDefinition, CustomObjectFilter,
    CustomObjectTypeFilter, EdiDirection, EdiDocumentFilter, EdiDocumentId, EdiStatus,
    EnqueuePrintJob, FacetConfig, FieldTransform, IngestLineItem, IngestOrder,
    IntegrationFieldMappingFilter, IntegrationFieldMappingId, IntegrationMappingFilter,
    IntegrationMappingId, MapPurgatoryLine, MappingLookup, PriceAdjustmentType, PriceLevelFilter,
    PriceLevelId, PriceScheduleFilter, PriceScheduleId, PrintJobFilter, PrintJobId,
    PrintPayloadKind, PrintStationId, ProductId, PurgatoryFilter, PurgatoryLineItemId,
    PurgatoryOrderId, RecordActivity, SearchConfigFilter, SearchConfigId, SearchField,
    StockSnapshotFilter, StockSnapshotId, SupplierSkuFilter, SupplierSkuId, SynonymGroup,
    TopologySnapshotFilter, TopologySnapshotId, UnitClassId, UnitConversionRuleId,
    UnitOfMeasureFilter, UnitOfMeasureId, UpdateChannel, UpdateCustomObject,
    UpdateCustomObjectType, UpdateIntegrationFieldMapping, UpdateIntegrationMapping,
    UpdatePriceLevel, UpdatePriceSchedule, UpdateSearchConfig, UpdateSupplierSku, WarehouseId,
};
use stateset_embedded::maintenance::{
    BackupManifest, ConflictPolicy, ExportOptions, ImportOptions, RestoreOptions,
};
use std::str::FromStr;
use uuid::Uuid;

fn parse_req_str(raw: *const c_char, label: &str) -> Result<String, String> {
    cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))
}

fn parse_opt_nonempty(raw: *const c_char) -> Option<String> {
    cstr_to_string(raw).filter(|s| !s.is_empty())
}

fn parse_dec_cstr(raw: *const c_char, label: &str) -> Result<Decimal, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    parse_decimal_str(&text, label)
}

fn parse_dt_cstr(raw: *const c_char, label: &str) -> Result<DateTime<Utc>, String> {
    let text = cstr_to_string(raw).ok_or_else(|| format!("Missing {label}"))?;
    DateTime::parse_from_rfc3339(text.trim())
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| format!("Invalid {label} RFC3339 timestamp '{text}': {e}"))
}

// =============================================================================
// Serde-Safe DTO Wrappers (for Go omitempty JSON inputs & non-Serialize reports)
// =============================================================================

#[derive(Deserialize)]
struct RecordActivityDto {
    subject_type: String,
    subject_id: Uuid,
    action: String,
    summary: String,
    #[serde(default)]
    actor_kind: ActorKind,
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    metadata: serde_json::Value,
}

impl From<RecordActivityDto> for RecordActivity {
    fn from(d: RecordActivityDto) -> Self {
        Self {
            subject_type: d.subject_type,
            subject_id: d.subject_id,
            action: d.action,
            summary: d.summary,
            actor_kind: d.actor_kind,
            actor: d.actor,
            metadata: d.metadata,
        }
    }
}

#[derive(Deserialize)]
struct CreateChannelDto {
    name: String,
    #[serde(default)]
    channel_type: ChannelType,
    #[serde(default)]
    integration: Option<String>,
    #[serde(default)]
    default_warehouse_id: Option<WarehouseId>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    metadata: serde_json::Value,
}

impl From<CreateChannelDto> for CreateChannel {
    fn from(d: CreateChannelDto) -> Self {
        Self {
            name: d.name,
            channel_type: d.channel_type,
            integration: d.integration,
            default_warehouse_id: d.default_warehouse_id,
            tags: d.tags,
            metadata: d.metadata,
        }
    }
}

#[derive(Deserialize)]
struct ChannelProductSyncItemDto {
    channel_sku: String,
    #[serde(default)]
    product_id: Option<ProductId>,
    #[serde(default)]
    internal_sku: Option<String>,
    #[serde(default)]
    delete: bool,
}

impl From<ChannelProductSyncItemDto> for ChannelProductSyncItem {
    fn from(d: ChannelProductSyncItemDto) -> Self {
        Self {
            channel_sku: d.channel_sku,
            product_id: d.product_id,
            internal_sku: d.internal_sku,
            delete: d.delete,
        }
    }
}

#[derive(Deserialize)]
struct CreateCustomObjectTypeDto {
    handle: String,
    display_name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    fields: Vec<CustomFieldDefinition>,
}

impl From<CreateCustomObjectTypeDto> for CreateCustomObjectType {
    fn from(d: CreateCustomObjectTypeDto) -> Self {
        Self {
            handle: d.handle,
            display_name: d.display_name,
            description: d.description,
            fields: d.fields,
        }
    }
}

#[derive(Deserialize)]
struct CreateCustomObjectDto {
    type_handle: String,
    #[serde(default)]
    handle: Option<String>,
    #[serde(default)]
    owner_type: Option<String>,
    #[serde(default)]
    owner_id: Option<String>,
    #[serde(default)]
    values: serde_json::Value,
}

impl From<CreateCustomObjectDto> for CreateCustomObject {
    fn from(d: CreateCustomObjectDto) -> Self {
        Self {
            type_handle: d.type_handle,
            handle: d.handle,
            owner_type: d.owner_type,
            owner_id: d.owner_id,
            values: d.values,
        }
    }
}

#[derive(Deserialize)]
struct CreateEdiDocumentDto {
    document_type: String,
    #[serde(default)]
    direction: EdiDirection,
    #[serde(default)]
    partner: Option<String>,
    #[serde(default)]
    reference: Option<String>,
    #[serde(default)]
    payload: Option<String>,
}

impl From<CreateEdiDocumentDto> for CreateEdiDocument {
    fn from(d: CreateEdiDocumentDto) -> Self {
        Self {
            document_type: d.document_type,
            direction: d.direction,
            partner: d.partner,
            reference: d.reference,
            payload: d.payload,
        }
    }
}

#[derive(Deserialize)]
struct CreateIntegrationFieldMappingDto {
    integration_account: String,
    mapping_group: String,
    source_field: String,
    destination_field: String,
    #[serde(default)]
    template: Option<String>,
    #[serde(default)]
    transform: FieldTransform,
    #[serde(default)]
    fallback: Option<String>,
}

impl From<CreateIntegrationFieldMappingDto> for CreateIntegrationFieldMapping {
    fn from(d: CreateIntegrationFieldMappingDto) -> Self {
        Self {
            integration_account: d.integration_account,
            mapping_group: d.mapping_group,
            source_field: d.source_field,
            destination_field: d.destination_field,
            template: d.template,
            transform: d.transform,
            fallback: d.fallback,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RestoreOptionsDto {
    overwrite: bool,
    skip_checksum: bool,
    allow_newer_schema: bool,
}

impl From<RestoreOptionsDto> for RestoreOptions {
    fn from(d: RestoreOptionsDto) -> Self {
        Self {
            overwrite: d.overwrite,
            skip_checksum: d.skip_checksum,
            allow_newer_schema: d.allow_newer_schema,
        }
    }
}

#[derive(Serialize)]
struct BackupReportDto {
    backup_path: String,
    manifest_path: String,
    manifest: BackupManifest,
}

#[derive(Serialize)]
struct RestoreReportDto {
    target_path: String,
    schema_version: String,
    size_bytes: u64,
    checksum_verified: bool,
    replaced_existing: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ExportOptionsDto {
    domains: Vec<String>,
    page_size: Option<u32>,
    pretty: bool,
    schema_version: String,
}

impl From<ExportOptionsDto> for ExportOptions {
    fn from(d: ExportOptionsDto) -> Self {
        let defaults = Self::default();
        Self {
            domains: d.domains,
            page_size: d.page_size.filter(|&ps| ps > 0).unwrap_or(defaults.page_size),
            pretty: d.pretty,
            schema_version: if d.schema_version.is_empty() {
                defaults.schema_version
            } else {
                d.schema_version
            },
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ImportOptionsDto {
    domains: Vec<String>,
    on_conflict: ConflictPolicy,
    dry_run: bool,
}

impl From<ImportOptionsDto> for ImportOptions {
    fn from(d: ImportOptionsDto) -> Self {
        Self { domains: d.domains, on_conflict: d.on_conflict, dry_run: d.dry_run }
    }
}

#[derive(Serialize)]
struct ExportAllResultDto {
    data: String,
    counts: Vec<(String, usize)>,
    total: usize,
}

#[derive(Deserialize)]
struct CreatePriceLevelDto {
    name: String,
    code: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    adjustment_type: PriceAdjustmentType,
    #[serde(default)]
    adjustment_value: Decimal,
    #[serde(default)]
    currency: Option<CurrencyCode>,
}

impl From<CreatePriceLevelDto> for CreatePriceLevel {
    fn from(d: CreatePriceLevelDto) -> Self {
        Self {
            name: d.name,
            code: d.code,
            description: d.description,
            adjustment_type: d.adjustment_type,
            adjustment_value: d.adjustment_value,
            currency: d.currency,
        }
    }
}

#[derive(Deserialize)]
struct CreatePriceScheduleDto {
    name: String,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    currency: Option<CurrencyCode>,
    #[serde(default)]
    starts_at: Option<DateTime<Utc>>,
    #[serde(default)]
    ends_at: Option<DateTime<Utc>>,
    #[serde(default)]
    priority: i32,
}

impl From<CreatePriceScheduleDto> for CreatePriceSchedule {
    fn from(d: CreatePriceScheduleDto) -> Self {
        Self {
            name: d.name,
            code: d.code,
            currency: d.currency,
            starts_at: d.starts_at,
            ends_at: d.ends_at,
            priority: d.priority,
        }
    }
}

#[derive(Deserialize)]
struct CreatePrintStationDto {
    name: String,
    #[serde(default)]
    printers: Vec<String>,
}

impl From<CreatePrintStationDto> for CreatePrintStation {
    fn from(d: CreatePrintStationDto) -> Self {
        Self { name: d.name, printers: d.printers }
    }
}

#[derive(Deserialize)]
struct EnqueuePrintJobDto {
    #[serde(default)]
    printer_name: Option<String>,
    #[serde(default)]
    payload_kind: PrintPayloadKind,
    payload: String,
}

impl From<EnqueuePrintJobDto> for EnqueuePrintJob {
    fn from(d: EnqueuePrintJobDto) -> Self {
        Self { printer_name: d.printer_name, payload_kind: d.payload_kind, payload: d.payload }
    }
}

#[derive(Deserialize)]
struct IngestLineItemDto {
    external_sku: String,
    quantity: Decimal,
    #[serde(default)]
    product_id: Option<ProductId>,
}

impl From<IngestLineItemDto> for IngestLineItem {
    fn from(d: IngestLineItemDto) -> Self {
        Self { external_sku: d.external_sku, quantity: d.quantity, product_id: d.product_id }
    }
}

#[derive(Deserialize)]
struct IngestOrderDto {
    #[serde(default)]
    channel_id: Option<ChannelId>,
    external_order_id: String,
    #[serde(default)]
    external_status: Option<String>,
    #[serde(default)]
    metadata: serde_json::Value,
    #[serde(default)]
    items: Vec<IngestLineItemDto>,
}

impl From<IngestOrderDto> for IngestOrder {
    fn from(d: IngestOrderDto) -> Self {
        Self {
            channel_id: d.channel_id,
            external_order_id: d.external_order_id,
            external_status: d.external_status,
            metadata: d.metadata,
            items: d.items.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Deserialize)]
struct CreateSearchConfigDto {
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    searchable_fields: Vec<SearchField>,
    #[serde(default)]
    facets: Vec<FacetConfig>,
    #[serde(default)]
    synonyms: Vec<SynonymGroup>,
    #[serde(default)]
    boost_rules: Vec<BoostRule>,
}

impl From<CreateSearchConfigDto> for CreateSearchConfig {
    fn from(d: CreateSearchConfigDto) -> Self {
        Self {
            name: d.name,
            description: d.description,
            searchable_fields: d.searchable_fields,
            facets: d.facets,
            synonyms: d.synonyms,
            boost_rules: d.boost_rules,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UpdateSearchConfigDto {
    name: Option<String>,
    description: Option<String>,
    clear_description: Option<bool>,
    searchable_fields: Option<Vec<SearchField>>,
    facets: Option<Vec<FacetConfig>>,
    synonyms: Option<Vec<SynonymGroup>>,
    boost_rules: Option<Vec<BoostRule>>,
    is_active: Option<bool>,
}

impl From<UpdateSearchConfigDto> for UpdateSearchConfig {
    fn from(d: UpdateSearchConfigDto) -> Self {
        let description =
            if d.clear_description == Some(true) { Some(None) } else { d.description.map(Some) };
        Self {
            name: d.name,
            description,
            searchable_fields: d.searchable_fields,
            facets: d.facets,
            synonyms: d.synonyms,
            boost_rules: d.boost_rules,
            is_active: d.is_active,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CaptureStockSnapshotDto {
    label: Option<String>,
    lines: Vec<CaptureStockLine>,
}

impl From<CaptureStockSnapshotDto> for CaptureStockSnapshot {
    fn from(d: CaptureStockSnapshotDto) -> Self {
        Self { label: d.label, lines: d.lines }
    }
}

#[derive(Deserialize)]
struct CreateSupplierSkuDto {
    product_id: ProductId,
    supplier_id: Uuid,
    sku: String,
    #[serde(default)]
    unit_cost: Option<Decimal>,
    #[serde(default)]
    currency: Option<CurrencyCode>,
    #[serde(default)]
    min_order_qty: Option<Decimal>,
    #[serde(default)]
    lead_time_days: Option<i32>,
}

impl From<CreateSupplierSkuDto> for CreateSupplierSku {
    fn from(d: CreateSupplierSkuDto) -> Self {
        Self {
            product_id: d.product_id,
            supplier_id: d.supplier_id,
            sku: d.sku,
            unit_cost: d.unit_cost,
            currency: d.currency,
            min_order_qty: d.min_order_qty,
            lead_time_days: d.lead_time_days,
        }
    }
}

#[derive(Deserialize)]
struct BulkSupplierSkuItemDto {
    product_id: ProductId,
    sku: String,
    #[serde(default)]
    unit_cost: Option<Decimal>,
}

impl From<BulkSupplierSkuItemDto> for BulkSupplierSkuItem {
    fn from(d: BulkSupplierSkuItemDto) -> Self {
        Self { product_id: d.product_id, sku: d.sku, unit_cost: d.unit_cost }
    }
}

#[derive(Deserialize)]
struct CreateUnitClassDto {
    name: String,
    #[serde(default)]
    description: Option<String>,
}

impl From<CreateUnitClassDto> for CreateUnitClass {
    fn from(d: CreateUnitClassDto) -> Self {
        Self { name: d.name, description: d.description }
    }
}

#[derive(Deserialize)]
struct CreateUnitConversionRuleDto {
    #[serde(default)]
    rule_type: ConversionRuleType,
    #[serde(default)]
    product_id: Option<ProductId>,
    from_uom_id: UnitOfMeasureId,
    to_uom_id: UnitOfMeasureId,
    factor: Decimal,
}

impl From<CreateUnitConversionRuleDto> for CreateUnitConversionRule {
    fn from(d: CreateUnitConversionRuleDto) -> Self {
        Self {
            rule_type: d.rule_type,
            product_id: d.product_id,
            from_uom_id: d.from_uom_id,
            to_uom_id: d.to_uom_id,
            factor: d.factor,
        }
    }
}

// =============================================================================
// Activity Logs (5/5 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_actlog_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.activity_logs().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_actlog_record(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: RecordActivityDto = parse_json(input_json, "record activity")?;
        use_handle(handle, |c| c.activity_logs().record(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_actlog_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: ActivityLogId = parse_uuid(id, "activity_log_id")?.into();
        use_handle(handle, |c| c.activity_logs().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_actlog_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: ActivityLogFilter = parse_json_or_default(filter_json, "activity log filter")?;
        use_handle(handle, |c| c.activity_logs().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_actlog_history_for_subject(
    handle: *mut CommerceHandle,
    subject_type: *const c_char,
    subject_id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let stype = parse_req_str(subject_type, "subject_type")?;
        let sid = parse_uuid(subject_id, "subject_id")?;
        use_handle(handle, |c| {
            c.activity_logs().history_for_subject(&stype, sid).map_err(|e| e.to_string())
        })
    })())
}

// =============================================================================
// Channels (9/9 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_chan_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.channels().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_chan_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateChannelDto = parse_json(input_json, "create channel")?;
        use_handle(handle, |c| c.channels().create(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_chan_get(handle: *mut CommerceHandle, id: *const c_char) -> *mut c_char {
    optional_json_result((|| {
        let id: ChannelId = parse_uuid(id, "channel_id")?.into();
        use_handle(handle, |c| c.channels().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_chan_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: ChannelId = parse_uuid(id, "channel_id")?.into();
        let input: UpdateChannel = parse_json(input_json, "update channel")?;
        use_handle(handle, |c| c.channels().update(id, input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_chan_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: ChannelFilter = parse_json_or_default(filter_json, "channel filter")?;
        use_handle(handle, |c| c.channels().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_chan_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: ChannelId = parse_uuid(id, "channel_id")?.into();
        use_handle(handle, |c| c.channels().delete(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_chan_set_lock(
    handle: *mut CommerceHandle,
    id: *const c_char,
    locked: c_int,
) -> *mut c_char {
    json_result((|| {
        let id: ChannelId = parse_uuid(id, "channel_id")?.into();
        use_handle(handle, |c| c.channels().set_lock(id, locked != 0).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_chan_sync_products(
    handle: *mut CommerceHandle,
    id: *const c_char,
    items_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: ChannelId = parse_uuid(id, "channel_id")?.into();
        let dtos: Vec<ChannelProductSyncItemDto> =
            parse_json(items_json, "channel product sync items")?;
        let items: Vec<ChannelProductSyncItem> = dtos.into_iter().map(Into::into).collect();
        use_handle(handle, |c| c.channels().sync_products(id, items).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_chan_list_product_mappings(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: ChannelId = parse_uuid(id, "channel_id")?.into();
        use_handle(handle, |c| c.channels().list_product_mappings(id).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// Custom Objects (12/12 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_create_type(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateCustomObjectTypeDto = parse_json(input_json, "create custom object type")?;
        use_handle(handle, |c| {
            c.custom_objects().create_type(dto.into()).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_get_type(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id = parse_uuid(id, "type_id")?;
        use_handle(handle, |c| c.custom_objects().get_type(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_get_type_by_handle(
    handle: *mut CommerceHandle,
    type_handle: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let h = parse_req_str(type_handle, "handle")?;
        use_handle(handle, |c| c.custom_objects().get_type_by_handle(&h).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_update_type(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "type_id")?;
        let input: UpdateCustomObjectType = parse_json(input_json, "update custom object type")?;
        use_handle(handle, |c| c.custom_objects().update_type(id, input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_list_types(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: CustomObjectTypeFilter =
            parse_json_or_default(filter_json, "custom object type filter")?;
        use_handle(handle, |c| c.custom_objects().list_types(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_delete_type(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    unit_result((|| {
        let id = parse_uuid(id, "type_id")?;
        use_handle(handle, |c| c.custom_objects().delete_type(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_create_object(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateCustomObjectDto = parse_json(input_json, "create custom object")?;
        use_handle(handle, |c| {
            c.custom_objects().create_object(dto.into()).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_get_object(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id = parse_uuid(id, "object_id")?;
        use_handle(handle, |c| c.custom_objects().get_object(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_get_object_by_handle(
    handle: *mut CommerceHandle,
    type_handle: *const c_char,
    object_handle: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let th = parse_req_str(type_handle, "type_handle")?;
        let oh = parse_req_str(object_handle, "object_handle")?;
        use_handle(handle, |c| {
            c.custom_objects().get_object_by_handle(&th, &oh).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_update_object(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id = parse_uuid(id, "object_id")?;
        let input: UpdateCustomObject = parse_json(input_json, "update custom object")?;
        use_handle(handle, |c| {
            c.custom_objects().update_object(id, input).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_list_objects(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: CustomObjectFilter =
            parse_json_or_default(filter_json, "custom object filter")?;
        use_handle(handle, |c| c.custom_objects().list_objects(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_cobj_delete_object(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    unit_result((|| {
        let id = parse_uuid(id, "object_id")?;
        use_handle(handle, |c| c.custom_objects().delete_object(id).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// EDI Documents (6/6 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_edi_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.edi_documents().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_edi_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateEdiDocumentDto = parse_json(input_json, "create edi document")?;
        use_handle(handle, |c| c.edi_documents().create(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_edi_get(handle: *mut CommerceHandle, id: *const c_char) -> *mut c_char {
    optional_json_result((|| {
        let id: EdiDocumentId = parse_uuid(id, "edi_document_id")?.into();
        use_handle(handle, |c| c.edi_documents().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_edi_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: EdiDocumentFilter = parse_json_or_default(filter_json, "edi document filter")?;
        use_handle(handle, |c| c.edi_documents().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_edi_set_status(
    handle: *mut CommerceHandle,
    id: *const c_char,
    status: *const c_char,
    error_message: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: EdiDocumentId = parse_uuid(id, "edi_document_id")?.into();
        let status_str = parse_req_str(status, "status")?;
        let parsed = EdiStatus::from_str(status_str.trim())
            .map_err(|e| format!("Invalid EDI status '{status_str}': {e}"))?;
        let err_msg = parse_opt_nonempty(error_message);
        use_handle(handle, |c| {
            c.edi_documents().set_status(id, parsed, err_msg).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_edi_summary(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| c.edi_documents().summary().map_err(|e| e.to_string())))
}

// =============================================================================
// Integration Field Mappings (9/9 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ifmap_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.integration_field_mappings().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ifmap_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateIntegrationFieldMappingDto =
            parse_json(input_json, "create integration field mapping")?;
        use_handle(handle, |c| {
            c.integration_field_mappings().create(dto.into()).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ifmap_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: IntegrationFieldMappingId = parse_uuid(id, "integration_field_mapping_id")?.into();
        use_handle(handle, |c| c.integration_field_mappings().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ifmap_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: IntegrationFieldMappingId = parse_uuid(id, "integration_field_mapping_id")?.into();
        let input: UpdateIntegrationFieldMapping =
            parse_json(input_json, "update integration field mapping")?;
        use_handle(handle, |c| {
            c.integration_field_mappings().update(id, input).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ifmap_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: IntegrationFieldMappingFilter =
            parse_json_or_default(filter_json, "integration field mapping filter")?;
        use_handle(handle, |c| {
            c.integration_field_mappings().list(filter).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ifmap_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: IntegrationFieldMappingId = parse_uuid(id, "integration_field_mapping_id")?.into();
        use_handle(handle, |c| c.integration_field_mappings().delete(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ifmap_bulk_create(
    handle: *mut CommerceHandle,
    items_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dtos: Vec<CreateIntegrationFieldMappingDto> =
            parse_json(items_json, "bulk create integration field mappings")?;
        let items: Vec<CreateIntegrationFieldMapping> = dtos.into_iter().map(Into::into).collect();
        use_handle(handle, |c| {
            c.integration_field_mappings().bulk_create(items).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ifmap_bulk_delete(
    handle: *mut CommerceHandle,
    ids_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let raw_ids: Vec<Uuid> = parse_json(ids_json, "integration field mapping ids")?;
        let ids: Vec<IntegrationFieldMappingId> = raw_ids.into_iter().map(Into::into).collect();
        use_handle(handle, |c| {
            c.integration_field_mappings().bulk_delete(ids).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ifmap_distinct_groups(
    handle: *mut CommerceHandle,
    integration_account: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let acct = parse_req_str(integration_account, "integration_account")?;
        use_handle(handle, |c| {
            c.integration_field_mappings().distinct_groups(&acct).map_err(|e| e.to_string())
        })
    })())
}

// =============================================================================
// Integration Mappings (8/8 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_imap_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.integration_mappings().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_imap_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateIntegrationMapping = parse_json(input_json, "create integration mapping")?;
        use_handle(handle, |c| c.integration_mappings().create(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_imap_get(handle: *mut CommerceHandle, id: *const c_char) -> *mut c_char {
    optional_json_result((|| {
        let id: IntegrationMappingId = parse_uuid(id, "integration_mapping_id")?.into();
        use_handle(handle, |c| c.integration_mappings().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_imap_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: IntegrationMappingId = parse_uuid(id, "integration_mapping_id")?.into();
        let input: UpdateIntegrationMapping = parse_json(input_json, "update integration mapping")?;
        use_handle(handle, |c| {
            c.integration_mappings().update(id, input).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_imap_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: IntegrationMappingFilter =
            parse_json_or_default(filter_json, "integration mapping filter")?;
        use_handle(handle, |c| c.integration_mappings().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_imap_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: IntegrationMappingId = parse_uuid(id, "integration_mapping_id")?.into();
        use_handle(handle, |c| c.integration_mappings().delete(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_imap_bulk_upsert(
    handle: *mut CommerceHandle,
    items_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let items: Vec<CreateIntegrationMapping> =
            parse_json(items_json, "bulk upsert integration mappings")?;
        use_handle(handle, |c| {
            c.integration_mappings().bulk_upsert(items).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_imap_resolve(
    handle: *mut CommerceHandle,
    lookup_json: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let lookup: MappingLookup = parse_json(lookup_json, "mapping lookup")?;
        use_handle(handle, |c| c.integration_mappings().resolve(&lookup).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// Maintenance: Backup, Restore, Export & Import (10/10 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_supports_backup(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.maintenance().supports_backup())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_backup_to(
    handle: *mut CommerceHandle,
    backup_path: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let path = parse_req_str(backup_path, "backup_path")?;
        let report =
            use_handle(handle, |c| c.maintenance().backup_to(&path).map_err(|e| e.to_string()))?;
        Ok(BackupReportDto {
            backup_path: report.backup_path.to_string_lossy().into_owned(),
            manifest_path: report.manifest_path.to_string_lossy().into_owned(),
            manifest: report.manifest,
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_restore_from(
    handle: *mut CommerceHandle,
    backup_path: *const c_char,
    target_path: *const c_char,
    options_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let src = parse_req_str(backup_path, "backup_path")?;
        let dst = parse_req_str(target_path, "target_path")?;
        let opts: RestoreOptions =
            parse_json_or_default::<RestoreOptionsDto>(options_json, "restore options")?.into();
        let report = use_handle(handle, |c| {
            c.maintenance().restore_from(&src, &dst, &opts).map_err(|e| e.to_string())
        })?;
        Ok(RestoreReportDto {
            target_path: report.target_path.to_string_lossy().into_owned(),
            schema_version: report.schema_version,
            size_bytes: report.size_bytes,
            checksum_verified: report.checksum_verified,
            replaced_existing: report.replaced_existing,
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_export_all(
    handle: *mut CommerceHandle,
    options_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let opts: ExportOptions =
            parse_json_or_default::<ExportOptionsDto>(options_json, "export options")?.into();
        let mut buf: Vec<u8> = Vec::new();
        let report = use_handle(handle, |c| {
            c.maintenance().export_all(&mut buf, &opts).map_err(|e| e.to_string())
        })?;
        let data = String::from_utf8(buf).map_err(|e| format!("Invalid UTF-8 export: {e}"))?;
        Ok(ExportAllResultDto { data, counts: report.counts, total: report.total })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_export_to_file(
    handle: *mut CommerceHandle,
    path: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let path = parse_req_str(path, "path")?;
        use_handle(handle, |c| c.maintenance().export_to_file(&path).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_export_to_file_with(
    handle: *mut CommerceHandle,
    path: *const c_char,
    options_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let path = parse_req_str(path, "path")?;
        let opts: ExportOptions =
            parse_json_or_default::<ExportOptionsDto>(options_json, "export options")?.into();
        use_handle(handle, |c| {
            c.maintenance().export_to_file_with(&path, &opts).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_import_all(
    handle: *mut CommerceHandle,
    data_json: *const c_char,
    options_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let data = parse_req_str(data_json, "export data")?;
        let opts: ImportOptions =
            parse_json_or_default::<ImportOptionsDto>(options_json, "import options")?.into();
        let mut cursor = std::io::Cursor::new(data.as_bytes());
        use_handle(handle, |c| {
            c.maintenance().import_all(&mut cursor, &opts).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_import_from_file(
    handle: *mut CommerceHandle,
    path: *const c_char,
    options_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let path = parse_req_str(path, "path")?;
        let opts: ImportOptions =
            parse_json_or_default::<ImportOptionsDto>(options_json, "import options")?.into();
        use_handle(handle, |c| {
            c.maintenance().import_from_file(&path, &opts).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_exportable_domains(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| Ok(c.maintenance().exportable_domains())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_maint_importable_domains(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| Ok(c.maintenance().importable_domains())))
}

// =============================================================================
// Price Levels (9/9 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_plevel_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.price_levels().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_plevel_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreatePriceLevelDto = parse_json(input_json, "create price level")?;
        use_handle(handle, |c| c.price_levels().create(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_plevel_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: PriceLevelId = parse_uuid(id, "price_level_id")?.into();
        use_handle(handle, |c| c.price_levels().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_plevel_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PriceLevelId = parse_uuid(id, "price_level_id")?.into();
        let input: UpdatePriceLevel = parse_json(input_json, "update price level")?;
        use_handle(handle, |c| c.price_levels().update(id, input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_plevel_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: PriceLevelFilter = parse_json_or_default(filter_json, "price level filter")?;
        use_handle(handle, |c| c.price_levels().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_plevel_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: PriceLevelId = parse_uuid(id, "price_level_id")?.into();
        use_handle(handle, |c| c.price_levels().delete(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_plevel_set_entry(
    handle: *mut CommerceHandle,
    id: *const c_char,
    product_id: *const c_char,
    price: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PriceLevelId = parse_uuid(id, "price_level_id")?.into();
        let pid: ProductId = parse_uuid(product_id, "product_id")?.into();
        let price = parse_dec_cstr(price, "price")?;
        use_handle(handle, |c| {
            c.price_levels().set_entry(id, pid, price).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_plevel_delete_entry(
    handle: *mut CommerceHandle,
    id: *const c_char,
    product_id: *const c_char,
) -> c_int {
    unit_result((|| {
        let id: PriceLevelId = parse_uuid(id, "price_level_id")?.into();
        let pid: ProductId = parse_uuid(product_id, "product_id")?.into();
        use_handle(handle, |c| c.price_levels().delete_entry(id, pid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_plevel_list_entries(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PriceLevelId = parse_uuid(id, "price_level_id")?.into();
        use_handle(handle, |c| c.price_levels().list_entries(id).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// Price Schedules (10/10 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.price_schedules().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreatePriceScheduleDto = parse_json(input_json, "create price schedule")?;
        use_handle(handle, |c| c.price_schedules().create(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: PriceScheduleId = parse_uuid(id, "price_schedule_id")?.into();
        use_handle(handle, |c| c.price_schedules().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PriceScheduleId = parse_uuid(id, "price_schedule_id")?.into();
        let input: UpdatePriceSchedule = parse_json(input_json, "update price schedule")?;
        use_handle(handle, |c| c.price_schedules().update(id, input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: PriceScheduleFilter =
            parse_json_or_default(filter_json, "price schedule filter")?;
        use_handle(handle, |c| c.price_schedules().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: PriceScheduleId = parse_uuid(id, "price_schedule_id")?.into();
        use_handle(handle, |c| c.price_schedules().delete(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_set_entry(
    handle: *mut CommerceHandle,
    id: *const c_char,
    product_id: *const c_char,
    price: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PriceScheduleId = parse_uuid(id, "price_schedule_id")?.into();
        let pid: ProductId = parse_uuid(product_id, "product_id")?.into();
        let price = parse_dec_cstr(price, "price")?;
        use_handle(handle, |c| {
            c.price_schedules().set_entry(id, pid, price).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_delete_entry(
    handle: *mut CommerceHandle,
    id: *const c_char,
    product_id: *const c_char,
) -> c_int {
    unit_result((|| {
        let id: PriceScheduleId = parse_uuid(id, "price_schedule_id")?.into();
        let pid: ProductId = parse_uuid(product_id, "product_id")?.into();
        use_handle(handle, |c| c.price_schedules().delete_entry(id, pid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_list_entries(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PriceScheduleId = parse_uuid(id, "price_schedule_id")?.into();
        use_handle(handle, |c| c.price_schedules().list_entries(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_psched_resolve_price(
    handle: *mut CommerceHandle,
    product_id: *const c_char,
    at_rfc3339: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let pid: ProductId = parse_uuid(product_id, "product_id")?.into();
        let at = parse_dt_cstr(at_rfc3339, "at")?;
        use_handle(handle, |c| {
            c.price_schedules().resolve_price(pid, at).map_err(|e| e.to_string())
        })
    })())
}

// =============================================================================
// Print Stations (9/9 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pstat_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.print_stations().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pstat_pair(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreatePrintStationDto = parse_json(input_json, "create print station")?;
        use_handle(handle, |c| c.print_stations().pair(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pstat_list_stations(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| {
        c.print_stations().list_stations().map_err(|e| e.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pstat_get_station(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: PrintStationId = parse_uuid(id, "station_id")?.into();
        use_handle(handle, |c| c.print_stations().get_station(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pstat_revoke_station(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PrintStationId = parse_uuid(id, "station_id")?.into();
        use_handle(handle, |c| c.print_stations().revoke_station(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pstat_enqueue_job(
    handle: *mut CommerceHandle,
    station_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let sid: PrintStationId = parse_uuid(station_id, "station_id")?.into();
        let dto: EnqueuePrintJobDto = parse_json(input_json, "enqueue print job")?;
        use_handle(handle, |c| {
            c.print_stations().enqueue_job(sid, dto.into()).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pstat_next_job(
    handle: *mut CommerceHandle,
    station_id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let sid: PrintStationId = parse_uuid(station_id, "station_id")?.into();
        use_handle(handle, |c| c.print_stations().next_job(sid).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pstat_complete_job(
    handle: *mut CommerceHandle,
    job_id: *const c_char,
    success: c_int,
) -> *mut c_char {
    json_result((|| {
        let jid: PrintJobId = parse_uuid(job_id, "job_id")?.into();
        use_handle(handle, |c| {
            c.print_stations().complete_job(jid, success != 0).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_pstat_list_jobs(
    handle: *mut CommerceHandle,
    station_id: *const c_char,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let sid: PrintStationId = parse_uuid(station_id, "station_id")?.into();
        let filter: PrintJobFilter = parse_json_or_default(filter_json, "print job filter")?;
        use_handle(handle, |c| c.print_stations().list_jobs(sid, filter).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// Purgatory (7/7 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_purg_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.purgatory().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_purg_ingest(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: IngestOrderDto = parse_json(input_json, "ingest order")?;
        use_handle(handle, |c| c.purgatory().ingest(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_purg_get(handle: *mut CommerceHandle, id: *const c_char) -> *mut c_char {
    optional_json_result((|| {
        let id: PurgatoryOrderId = parse_uuid(id, "purgatory_order_id")?.into();
        use_handle(handle, |c| c.purgatory().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_purg_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: PurgatoryFilter = parse_json_or_default(filter_json, "purgatory filter")?;
        use_handle(handle, |c| c.purgatory().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_purg_map_line(
    handle: *mut CommerceHandle,
    id: *const c_char,
    line_id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PurgatoryOrderId = parse_uuid(id, "purgatory_order_id")?.into();
        let lid: PurgatoryLineItemId = parse_uuid(line_id, "line_id")?.into();
        let input: MapPurgatoryLine = parse_json(input_json, "map purgatory line")?;
        use_handle(handle, |c| c.purgatory().map_line(id, lid, input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_purg_post(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: PurgatoryOrderId = parse_uuid(id, "purgatory_order_id")?.into();
        use_handle(handle, |c| c.purgatory().post(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_purg_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: PurgatoryOrderId = parse_uuid(id, "purgatory_order_id")?.into();
        use_handle(handle, |c| c.purgatory().delete(id).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// Search Config (8/8 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_scfg_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.search_config().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_scfg_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateSearchConfigDto = parse_json(input_json, "create search config")?;
        use_handle(handle, |c| c.search_config().create(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_scfg_get(handle: *mut CommerceHandle, id: *const c_char) -> *mut c_char {
    optional_json_result((|| {
        let id: SearchConfigId = parse_uuid(id, "search_config_id")?.into();
        use_handle(handle, |c| c.search_config().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_scfg_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: SearchConfigId = parse_uuid(id, "search_config_id")?.into();
        let dto: UpdateSearchConfigDto = parse_json(input_json, "update search config")?;
        use_handle(handle, |c| c.search_config().update(id, dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_scfg_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: SearchConfigFilter =
            parse_json_or_default(filter_json, "search config filter")?;
        use_handle(handle, |c| c.search_config().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_scfg_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: SearchConfigId = parse_uuid(id, "search_config_id")?.into();
        use_handle(handle, |c| c.search_config().delete(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_scfg_get_active(handle: *mut CommerceHandle) -> *mut c_char {
    optional_json_result(use_handle(handle, |c| {
        c.search_config().get_active().map_err(|e| e.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_scfg_set_active(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: SearchConfigId = parse_uuid(id, "search_config_id")?.into();
        use_handle(handle, |c| c.search_config().set_active(id).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// Stock Snapshots (7/7 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssnap_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.stock_snapshots().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssnap_inventory_aging(
    handle: *mut CommerceHandle,
    as_of_date: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let as_of = parse_date_cstr(as_of_date, "as_of")?;
        use_handle(handle, |c| {
            c.stock_snapshots().inventory_aging(as_of).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssnap_capture(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CaptureStockSnapshotDto =
            parse_json_or_default(input_json, "capture stock snapshot")?;
        use_handle(handle, |c| c.stock_snapshots().capture(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssnap_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: StockSnapshotId = parse_uuid(id, "stock_snapshot_id")?.into();
        use_handle(handle, |c| c.stock_snapshots().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssnap_latest(handle: *mut CommerceHandle) -> *mut c_char {
    optional_json_result(use_handle(handle, |c| {
        c.stock_snapshots().latest().map_err(|e| e.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssnap_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: StockSnapshotFilter =
            parse_json_or_default(filter_json, "stock snapshot filter")?;
        use_handle(handle, |c| c.stock_snapshots().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssnap_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: StockSnapshotId = parse_uuid(id, "stock_snapshot_id")?.into();
        use_handle(handle, |c| c.stock_snapshots().delete(id).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// Supplier SKUs (7/7 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssku_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.supplier_skus().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssku_create(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateSupplierSkuDto = parse_json(input_json, "create supplier sku")?;
        use_handle(handle, |c| c.supplier_skus().create(dto.into()).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssku_get(handle: *mut CommerceHandle, id: *const c_char) -> *mut c_char {
    optional_json_result((|| {
        let id: SupplierSkuId = parse_uuid(id, "supplier_sku_id")?.into();
        use_handle(handle, |c| c.supplier_skus().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssku_update(
    handle: *mut CommerceHandle,
    id: *const c_char,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: SupplierSkuId = parse_uuid(id, "supplier_sku_id")?.into();
        let input: UpdateSupplierSku = parse_json(input_json, "update supplier sku")?;
        use_handle(handle, |c| c.supplier_skus().update(id, input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssku_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: SupplierSkuFilter = parse_json_or_default(filter_json, "supplier sku filter")?;
        use_handle(handle, |c| c.supplier_skus().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssku_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: SupplierSkuId = parse_uuid(id, "supplier_sku_id")?.into();
        use_handle(handle, |c| c.supplier_skus().delete(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_ssku_bulk_upsert(
    handle: *mut CommerceHandle,
    supplier_id: *const c_char,
    items_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let sid = parse_uuid(supplier_id, "supplier_id")?;
        let dtos: Vec<BulkSupplierSkuItemDto> = parse_json(items_json, "bulk supplier sku items")?;
        let items: Vec<BulkSupplierSkuItem> = dtos.into_iter().map(Into::into).collect();
        use_handle(handle, |c| c.supplier_skus().bulk_upsert(sid, items).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// Topology Snapshots (6/6 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_tsnap_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.topology_snapshots().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_tsnap_capture(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CaptureTopologySnapshot =
            parse_json_or_default(input_json, "capture topology snapshot")?;
        use_handle(handle, |c| c.topology_snapshots().capture(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_tsnap_get(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    optional_json_result((|| {
        let id: TopologySnapshotId = parse_uuid(id, "topology_snapshot_id")?.into();
        use_handle(handle, |c| c.topology_snapshots().get(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_tsnap_latest(handle: *mut CommerceHandle) -> *mut c_char {
    optional_json_result(use_handle(handle, |c| {
        c.topology_snapshots().latest().map_err(|e| e.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_tsnap_list(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: TopologySnapshotFilter =
            parse_json_or_default(filter_json, "topology snapshot filter")?;
        use_handle(handle, |c| c.topology_snapshots().list(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_tsnap_delete(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: TopologySnapshotId = parse_uuid(id, "topology_snapshot_id")?.into();
        use_handle(handle, |c| c.topology_snapshots().delete(id).map_err(|e| e.to_string()))
    })())
}

// =============================================================================
// Units of Measure (11/11 = 100%)
// =============================================================================

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_is_supported(handle: *mut CommerceHandle) -> c_int {
    bool_result(use_handle(handle, |c| Ok(c.units_of_measure().is_supported())))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_create_class(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateUnitClassDto = parse_json(input_json, "create unit class")?;
        use_handle(handle, |c| {
            c.units_of_measure().create_class(dto.into()).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_list_classes(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| {
        c.units_of_measure().list_classes().map_err(|e| e.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_delete_class(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    unit_result((|| {
        let id: UnitClassId = parse_uuid(id, "unit_class_id")?.into();
        use_handle(handle, |c| c.units_of_measure().delete_class(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_create_uom(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let input: CreateUnitOfMeasure = parse_json(input_json, "create unit of measure")?;
        use_handle(handle, |c| c.units_of_measure().create_uom(input).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_list_uoms(
    handle: *mut CommerceHandle,
    filter_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let filter: UnitOfMeasureFilter =
            parse_json_or_default(filter_json, "unit of measure filter")?;
        use_handle(handle, |c| c.units_of_measure().list_uoms(filter).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_set_base_uom(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let id: UnitOfMeasureId = parse_uuid(id, "uom_id")?.into();
        use_handle(handle, |c| c.units_of_measure().set_base_uom(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_delete_uom(handle: *mut CommerceHandle, id: *const c_char) -> c_int {
    unit_result((|| {
        let id: UnitOfMeasureId = parse_uuid(id, "uom_id")?.into();
        use_handle(handle, |c| c.units_of_measure().delete_uom(id).map_err(|e| e.to_string()))
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_create_rule(
    handle: *mut CommerceHandle,
    input_json: *const c_char,
) -> *mut c_char {
    json_result((|| {
        let dto: CreateUnitConversionRuleDto =
            parse_json(input_json, "create unit conversion rule")?;
        use_handle(handle, |c| {
            c.units_of_measure().create_rule(dto.into()).map_err(|e| e.to_string())
        })
    })())
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_list_rules(handle: *mut CommerceHandle) -> *mut c_char {
    json_result(use_handle(handle, |c| {
        c.units_of_measure().list_rules().map_err(|e| e.to_string())
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn stateset_uom_delete_rule(
    handle: *mut CommerceHandle,
    id: *const c_char,
) -> c_int {
    unit_result((|| {
        let id: UnitConversionRuleId = parse_uuid(id, "rule_id")?.into();
        use_handle(handle, |c| c.units_of_measure().delete_rule(id).map_err(|e| e.to_string()))
    })())
}
