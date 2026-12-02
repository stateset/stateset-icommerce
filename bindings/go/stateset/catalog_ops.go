package stateset

/*
#include <stdlib.h>

typedef void* StateSetHandle;

// Activity Logs (5/5 = 100%)
extern int stateset_actlog_is_supported(StateSetHandle handle);
extern char* stateset_actlog_record(StateSetHandle handle, const char* input_json);
extern char* stateset_actlog_get(StateSetHandle handle, const char* id);
extern char* stateset_actlog_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_actlog_history_for_subject(StateSetHandle handle, const char* subject_type, const char* subject_id);

// Channels (9/9 = 100%)
extern int stateset_chan_is_supported(StateSetHandle handle);
extern char* stateset_chan_create(StateSetHandle handle, const char* input_json);
extern char* stateset_chan_get(StateSetHandle handle, const char* id);
extern char* stateset_chan_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_chan_list(StateSetHandle handle, const char* filter_json);
extern int stateset_chan_delete(StateSetHandle handle, const char* id);
extern char* stateset_chan_set_lock(StateSetHandle handle, const char* id, int locked);
extern char* stateset_chan_sync_products(StateSetHandle handle, const char* id, const char* items_json);
extern char* stateset_chan_list_product_mappings(StateSetHandle handle, const char* id);

// Custom Objects (12/12 = 100%)
extern char* stateset_cobj_create_type(StateSetHandle handle, const char* input_json);
extern char* stateset_cobj_get_type(StateSetHandle handle, const char* id);
extern char* stateset_cobj_get_type_by_handle(StateSetHandle handle, const char* type_handle);
extern char* stateset_cobj_update_type(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_cobj_list_types(StateSetHandle handle, const char* filter_json);
extern int stateset_cobj_delete_type(StateSetHandle handle, const char* id);
extern char* stateset_cobj_create_object(StateSetHandle handle, const char* input_json);
extern char* stateset_cobj_get_object(StateSetHandle handle, const char* id);
extern char* stateset_cobj_get_object_by_handle(StateSetHandle handle, const char* type_handle, const char* object_handle);
extern char* stateset_cobj_update_object(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_cobj_list_objects(StateSetHandle handle, const char* filter_json);
extern int stateset_cobj_delete_object(StateSetHandle handle, const char* id);

// EDI Documents (6/6 = 100%)
extern int stateset_edi_is_supported(StateSetHandle handle);
extern char* stateset_edi_create(StateSetHandle handle, const char* input_json);
extern char* stateset_edi_get(StateSetHandle handle, const char* id);
extern char* stateset_edi_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_edi_set_status(StateSetHandle handle, const char* id, const char* status, const char* error_message);
extern char* stateset_edi_summary(StateSetHandle handle);

// Integration Field Mappings (9/9 = 100%)
extern int stateset_ifmap_is_supported(StateSetHandle handle);
extern char* stateset_ifmap_create(StateSetHandle handle, const char* input_json);
extern char* stateset_ifmap_get(StateSetHandle handle, const char* id);
extern char* stateset_ifmap_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_ifmap_list(StateSetHandle handle, const char* filter_json);
extern int stateset_ifmap_delete(StateSetHandle handle, const char* id);
extern char* stateset_ifmap_bulk_create(StateSetHandle handle, const char* items_json);
extern char* stateset_ifmap_bulk_delete(StateSetHandle handle, const char* ids_json);
extern char* stateset_ifmap_distinct_groups(StateSetHandle handle, const char* integration_account);

// Integration Mappings (8/8 = 100%)
extern int stateset_imap_is_supported(StateSetHandle handle);
extern char* stateset_imap_create(StateSetHandle handle, const char* input_json);
extern char* stateset_imap_get(StateSetHandle handle, const char* id);
extern char* stateset_imap_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_imap_list(StateSetHandle handle, const char* filter_json);
extern int stateset_imap_delete(StateSetHandle handle, const char* id);
extern char* stateset_imap_bulk_upsert(StateSetHandle handle, const char* items_json);
extern char* stateset_imap_resolve(StateSetHandle handle, const char* lookup_json);

// Maintenance (10/10 = 100%)
extern int stateset_maint_supports_backup(StateSetHandle handle);
extern char* stateset_maint_backup_to(StateSetHandle handle, const char* backup_path);
extern char* stateset_maint_restore_from(StateSetHandle handle, const char* backup_path, const char* target_path, const char* options_json);
extern char* stateset_maint_export_all(StateSetHandle handle, const char* options_json);
extern char* stateset_maint_export_to_file(StateSetHandle handle, const char* path);
extern char* stateset_maint_export_to_file_with(StateSetHandle handle, const char* path, const char* options_json);
extern char* stateset_maint_import_all(StateSetHandle handle, const char* data_json, const char* options_json);
extern char* stateset_maint_import_from_file(StateSetHandle handle, const char* path, const char* options_json);
extern char* stateset_maint_exportable_domains(StateSetHandle handle);
extern char* stateset_maint_importable_domains(StateSetHandle handle);

// Price Levels (9/9 = 100%)
extern int stateset_plevel_is_supported(StateSetHandle handle);
extern char* stateset_plevel_create(StateSetHandle handle, const char* input_json);
extern char* stateset_plevel_get(StateSetHandle handle, const char* id);
extern char* stateset_plevel_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_plevel_list(StateSetHandle handle, const char* filter_json);
extern int stateset_plevel_delete(StateSetHandle handle, const char* id);
extern char* stateset_plevel_set_entry(StateSetHandle handle, const char* id, const char* product_id, const char* price);
extern int stateset_plevel_delete_entry(StateSetHandle handle, const char* id, const char* product_id);
extern char* stateset_plevel_list_entries(StateSetHandle handle, const char* id);

// Price Schedules (10/10 = 100%)
extern int stateset_psched_is_supported(StateSetHandle handle);
extern char* stateset_psched_create(StateSetHandle handle, const char* input_json);
extern char* stateset_psched_get(StateSetHandle handle, const char* id);
extern char* stateset_psched_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_psched_list(StateSetHandle handle, const char* filter_json);
extern int stateset_psched_delete(StateSetHandle handle, const char* id);
extern char* stateset_psched_set_entry(StateSetHandle handle, const char* id, const char* product_id, const char* price);
extern int stateset_psched_delete_entry(StateSetHandle handle, const char* id, const char* product_id);
extern char* stateset_psched_list_entries(StateSetHandle handle, const char* id);
extern char* stateset_psched_resolve_price(StateSetHandle handle, const char* product_id, const char* at_rfc3339);

// Print Stations (9/9 = 100%)
extern int stateset_pstat_is_supported(StateSetHandle handle);
extern char* stateset_pstat_pair(StateSetHandle handle, const char* input_json);
extern char* stateset_pstat_list_stations(StateSetHandle handle);
extern char* stateset_pstat_get_station(StateSetHandle handle, const char* id);
extern char* stateset_pstat_revoke_station(StateSetHandle handle, const char* id);
extern char* stateset_pstat_enqueue_job(StateSetHandle handle, const char* station_id, const char* input_json);
extern char* stateset_pstat_next_job(StateSetHandle handle, const char* station_id);
extern char* stateset_pstat_complete_job(StateSetHandle handle, const char* job_id, int success);
extern char* stateset_pstat_list_jobs(StateSetHandle handle, const char* station_id, const char* filter_json);

// Purgatory (7/7 = 100%)
extern int stateset_purg_is_supported(StateSetHandle handle);
extern char* stateset_purg_ingest(StateSetHandle handle, const char* input_json);
extern char* stateset_purg_get(StateSetHandle handle, const char* id);
extern char* stateset_purg_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_purg_map_line(StateSetHandle handle, const char* id, const char* line_id, const char* input_json);
extern char* stateset_purg_post(StateSetHandle handle, const char* id);
extern int stateset_purg_delete(StateSetHandle handle, const char* id);

// Search Config (8/8 = 100%)
extern int stateset_scfg_is_supported(StateSetHandle handle);
extern char* stateset_scfg_create(StateSetHandle handle, const char* input_json);
extern char* stateset_scfg_get(StateSetHandle handle, const char* id);
extern char* stateset_scfg_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_scfg_list(StateSetHandle handle, const char* filter_json);
extern int stateset_scfg_delete(StateSetHandle handle, const char* id);
extern char* stateset_scfg_get_active(StateSetHandle handle);
extern char* stateset_scfg_set_active(StateSetHandle handle, const char* id);

// Stock Snapshots (7/7 = 100%)
extern int stateset_ssnap_is_supported(StateSetHandle handle);
extern char* stateset_ssnap_inventory_aging(StateSetHandle handle, const char* as_of_date);
extern char* stateset_ssnap_capture(StateSetHandle handle, const char* input_json);
extern char* stateset_ssnap_get(StateSetHandle handle, const char* id);
extern char* stateset_ssnap_latest(StateSetHandle handle);
extern char* stateset_ssnap_list(StateSetHandle handle, const char* filter_json);
extern int stateset_ssnap_delete(StateSetHandle handle, const char* id);

// Supplier SKUs (7/7 = 100%)
extern int stateset_ssku_is_supported(StateSetHandle handle);
extern char* stateset_ssku_create(StateSetHandle handle, const char* input_json);
extern char* stateset_ssku_get(StateSetHandle handle, const char* id);
extern char* stateset_ssku_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_ssku_list(StateSetHandle handle, const char* filter_json);
extern int stateset_ssku_delete(StateSetHandle handle, const char* id);
extern char* stateset_ssku_bulk_upsert(StateSetHandle handle, const char* supplier_id, const char* items_json);

// Topology Snapshots (6/6 = 100%)
extern int stateset_tsnap_is_supported(StateSetHandle handle);
extern char* stateset_tsnap_capture(StateSetHandle handle, const char* input_json);
extern char* stateset_tsnap_get(StateSetHandle handle, const char* id);
extern char* stateset_tsnap_latest(StateSetHandle handle);
extern char* stateset_tsnap_list(StateSetHandle handle, const char* filter_json);
extern int stateset_tsnap_delete(StateSetHandle handle, const char* id);

// Units of Measure (11/11 = 100%)
extern int stateset_uom_is_supported(StateSetHandle handle);
extern char* stateset_uom_create_class(StateSetHandle handle, const char* input_json);
extern char* stateset_uom_list_classes(StateSetHandle handle);
extern int stateset_uom_delete_class(StateSetHandle handle, const char* id);
extern char* stateset_uom_create_uom(StateSetHandle handle, const char* input_json);
extern char* stateset_uom_list_uoms(StateSetHandle handle, const char* filter_json);
extern char* stateset_uom_set_base_uom(StateSetHandle handle, const char* id);
extern int stateset_uom_delete_uom(StateSetHandle handle, const char* id);
extern char* stateset_uom_create_rule(StateSetHandle handle, const char* input_json);
extern char* stateset_uom_list_rules(StateSetHandle handle);
extern int stateset_uom_delete_rule(StateSetHandle handle, const char* id);
*/
import "C"

import (
	"encoding/json"
	"unsafe"
)

// =============================================================================
// Activity Logs API (5/5 = 100%)
// =============================================================================

type ActivityLogEntry struct {
	ID          string          `json:"id"`
	SubjectType string          `json:"subject_type"`
	SubjectID   string          `json:"subject_id"`
	Action      string          `json:"action"`
	Summary     string          `json:"summary"`
	ActorKind   string          `json:"actor_kind"`
	Actor       *string         `json:"actor,omitempty"`
	Metadata    json.RawMessage `json:"metadata,omitempty"`
	CreatedAt   string          `json:"created_at"`
}

type RecordActivityInput struct {
	SubjectType string          `json:"subject_type"`
	SubjectID   string          `json:"subject_id"`
	Action      string          `json:"action"`
	Summary     string          `json:"summary"`
	ActorKind   string          `json:"actor_kind,omitempty"`
	Actor       *string         `json:"actor,omitempty"`
	Metadata    json.RawMessage `json:"metadata,omitempty"`
}

type ActivityLogFilter struct {
	SubjectType *string `json:"subject_type,omitempty"`
	SubjectID   *string `json:"subject_id,omitempty"`
	Action      *string `json:"action,omitempty"`
	ActorKind   *string `json:"actor_kind,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

type ActivityLogsAPI struct {
	commerce *Commerce
}

func (api *ActivityLogsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_actlog_is_supported(api.commerce.handle))
}

func (api *ActivityLogsAPI) Record(input RecordActivityInput) (*ActivityLogEntry, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ActivityLogEntry](C.stateset_actlog_record(api.commerce.handle, cJSON))
}

func (api *ActivityLogsAPI) Get(id string) (*ActivityLogEntry, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ActivityLogEntry](C.stateset_actlog_get(api.commerce.handle, cID))
}

func (api *ActivityLogsAPI) List(filter *ActivityLogFilter) ([]ActivityLogEntry, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[ActivityLogEntry](C.stateset_actlog_list(api.commerce.handle, cJSON))
}

func (api *ActivityLogsAPI) HistoryForSubject(subjectType, subjectID string) ([]ActivityLogEntry, error) {
	cType := C.CString(subjectType)
	cID := C.CString(subjectID)
	defer C.free(unsafe.Pointer(cType))
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ActivityLogEntry](C.stateset_actlog_history_for_subject(api.commerce.handle, cType, cID))
}

// =============================================================================
// Channels API (9/9 = 100%)
// =============================================================================

type Channel struct {
	ID                 string          `json:"id"`
	Name               string          `json:"name"`
	ChannelType        string          `json:"channel_type"`
	Integration        *string         `json:"integration,omitempty"`
	Status             string          `json:"status"`
	APILocked          bool            `json:"api_locked"`
	DefaultWarehouseID *int32          `json:"default_warehouse_id,omitempty"`
	Tags               []string        `json:"tags"`
	Metadata           json.RawMessage `json:"metadata,omitempty"`
	CreatedAt          string          `json:"created_at"`
	UpdatedAt          string          `json:"updated_at"`
}

type ChannelProductMapping struct {
	ChannelID   string `json:"channel_id"`
	ChannelSKU  string `json:"channel_sku"`
	ProductID   string `json:"product_id"`
	InternalSKU string `json:"internal_sku"`
	CreatedAt   string `json:"created_at"`
	UpdatedAt   string `json:"updated_at"`
}

type CreateChannelInput struct {
	Name               string          `json:"name"`
	ChannelType        string          `json:"channel_type,omitempty"`
	Integration        *string         `json:"integration,omitempty"`
	DefaultWarehouseID *int32          `json:"default_warehouse_id,omitempty"`
	Tags               []string        `json:"tags,omitempty"`
	Metadata           json.RawMessage `json:"metadata,omitempty"`
}

type UpdateChannelInput struct {
	Name               *string         `json:"name,omitempty"`
	Integration        *string         `json:"integration,omitempty"`
	Status             *string         `json:"status,omitempty"`
	DefaultWarehouseID *int32          `json:"default_warehouse_id,omitempty"`
	Tags               []string        `json:"tags,omitempty"`
	Metadata           json.RawMessage `json:"metadata,omitempty"`
}

type ChannelProductSyncItem struct {
	ChannelSKU  string  `json:"channel_sku"`
	ProductID   *string `json:"product_id,omitempty"`
	InternalSKU *string `json:"internal_sku,omitempty"`
	Delete      bool    `json:"delete,omitempty"`
}

type ChannelFilter struct {
	ChannelType *string `json:"channel_type,omitempty"`
	Status      *string `json:"status,omitempty"`
	Integration *string `json:"integration,omitempty"`
	APILocked   *bool   `json:"api_locked,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

type ChannelsAPI struct {
	commerce *Commerce
}

func (api *ChannelsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_chan_is_supported(api.commerce.handle))
}

func (api *ChannelsAPI) Create(input CreateChannelInput) (*Channel, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Channel](C.stateset_chan_create(api.commerce.handle, cJSON))
}

func (api *ChannelsAPI) Get(id string) (*Channel, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Channel](C.stateset_chan_get(api.commerce.handle, cID))
}

func (api *ChannelsAPI) Update(id string, input UpdateChannelInput) (*Channel, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Channel](C.stateset_chan_update(api.commerce.handle, cID, cJSON))
}

func (api *ChannelsAPI) List(filter *ChannelFilter) ([]Channel, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Channel](C.stateset_chan_list(api.commerce.handle, cJSON))
}

func (api *ChannelsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_chan_delete(api.commerce.handle, cID))
}

func (api *ChannelsAPI) SetLock(id string, locked bool) (*Channel, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	flag := C.int(0)
	if locked {
		flag = 1
	}
	return parseStorefrontJSON[Channel](C.stateset_chan_set_lock(api.commerce.handle, cID, flag))
}

func (api *ChannelsAPI) SyncProducts(id string, items []ChannelProductSyncItem) (uint64, error) {
	payload, err := marshalCoreV2JSON(items)
	if err != nil {
		return 0, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_chan_sync_products(api.commerce.handle, cID, cJSON))
}

func (api *ChannelsAPI) ListProductMappings(id string) ([]ChannelProductMapping, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ChannelProductMapping](C.stateset_chan_list_product_mappings(api.commerce.handle, cID))
}

// =============================================================================
// Custom Objects API (12/12 = 100%)
// =============================================================================

type CustomFieldDefinition struct {
	Key         string  `json:"key"`
	FieldType   string  `json:"field_type"`
	Required    bool    `json:"required"`
	List        bool    `json:"list"`
	Description *string `json:"description,omitempty"`
}

type CustomObjectType struct {
	ID          string                  `json:"id"`
	Handle      string                  `json:"handle"`
	DisplayName string                  `json:"display_name"`
	Description string                  `json:"description"`
	Fields      []CustomFieldDefinition `json:"fields"`
	CreatedAt   string                  `json:"created_at"`
	UpdatedAt   string                  `json:"updated_at"`
	Version     int32                   `json:"version"`
}

type CreateCustomObjectTypeInput struct {
	Handle      string                  `json:"handle"`
	DisplayName string                  `json:"display_name"`
	Description *string                 `json:"description,omitempty"`
	Fields      []CustomFieldDefinition `json:"fields,omitempty"`
}

type UpdateCustomObjectTypeInput struct {
	DisplayName *string                 `json:"display_name,omitempty"`
	Description *string                 `json:"description,omitempty"`
	Fields      []CustomFieldDefinition `json:"fields,omitempty"`
}

type CustomObjectTypeFilter struct {
	Search *string `json:"search,omitempty"`
	Limit  *uint32 `json:"limit,omitempty"`
	Offset *uint32 `json:"offset,omitempty"`
}

type CustomObject struct {
	ID         string          `json:"id"`
	TypeID     string          `json:"type_id"`
	TypeHandle string          `json:"type_handle"`
	Handle     *string         `json:"handle,omitempty"`
	OwnerType  *string         `json:"owner_type,omitempty"`
	OwnerID    *string         `json:"owner_id,omitempty"`
	Values     json.RawMessage `json:"values"`
	CreatedAt  string          `json:"created_at"`
	UpdatedAt  string          `json:"updated_at"`
	Version    int32           `json:"version"`
}

type CreateCustomObjectInput struct {
	TypeHandle string          `json:"type_handle"`
	Handle     *string         `json:"handle,omitempty"`
	OwnerType  *string         `json:"owner_type,omitempty"`
	OwnerID    *string         `json:"owner_id,omitempty"`
	Values     json.RawMessage `json:"values"`
}

type UpdateCustomObjectInput struct {
	Handle    *string         `json:"handle,omitempty"`
	OwnerType *string         `json:"owner_type,omitempty"`
	OwnerID   *string         `json:"owner_id,omitempty"`
	Values    json.RawMessage `json:"values,omitempty"`
}

type CustomObjectFilter struct {
	TypeHandle *string `json:"type_handle,omitempty"`
	OwnerType  *string `json:"owner_type,omitempty"`
	OwnerID    *string `json:"owner_id,omitempty"`
	Handle     *string `json:"handle,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

type CustomObjectsAPI struct {
	commerce *Commerce
}

func (api *CustomObjectsAPI) CreateType(input CreateCustomObjectTypeInput) (*CustomObjectType, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CustomObjectType](C.stateset_cobj_create_type(api.commerce.handle, cJSON))
}

func (api *CustomObjectsAPI) GetType(id string) (*CustomObjectType, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CustomObjectType](C.stateset_cobj_get_type(api.commerce.handle, cID))
}

func (api *CustomObjectsAPI) GetTypeByHandle(handle string) (*CustomObjectType, error) {
	cHandle := C.CString(handle)
	defer C.free(unsafe.Pointer(cHandle))
	return parseOptionalStorefrontJSON[CustomObjectType](C.stateset_cobj_get_type_by_handle(api.commerce.handle, cHandle))
}

func (api *CustomObjectsAPI) UpdateType(id string, input UpdateCustomObjectTypeInput) (*CustomObjectType, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CustomObjectType](C.stateset_cobj_update_type(api.commerce.handle, cID, cJSON))
}

func (api *CustomObjectsAPI) ListTypes(filter *CustomObjectTypeFilter) ([]CustomObjectType, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CustomObjectType](C.stateset_cobj_list_types(api.commerce.handle, cJSON))
}

func (api *CustomObjectsAPI) DeleteType(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_cobj_delete_type(api.commerce.handle, cID))
}

func (api *CustomObjectsAPI) CreateObject(input CreateCustomObjectInput) (*CustomObject, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CustomObject](C.stateset_cobj_create_object(api.commerce.handle, cJSON))
}

func (api *CustomObjectsAPI) GetObject(id string) (*CustomObject, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CustomObject](C.stateset_cobj_get_object(api.commerce.handle, cID))
}

func (api *CustomObjectsAPI) GetObjectByHandle(typeHandle, objectHandle string) (*CustomObject, error) {
	cType := C.CString(typeHandle)
	cObj := C.CString(objectHandle)
	defer C.free(unsafe.Pointer(cType))
	defer C.free(unsafe.Pointer(cObj))
	return parseOptionalStorefrontJSON[CustomObject](C.stateset_cobj_get_object_by_handle(api.commerce.handle, cType, cObj))
}

func (api *CustomObjectsAPI) UpdateObject(id string, input UpdateCustomObjectInput) (*CustomObject, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CustomObject](C.stateset_cobj_update_object(api.commerce.handle, cID, cJSON))
}

func (api *CustomObjectsAPI) ListObjects(filter *CustomObjectFilter) ([]CustomObject, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CustomObject](C.stateset_cobj_list_objects(api.commerce.handle, cJSON))
}

func (api *CustomObjectsAPI) DeleteObject(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_cobj_delete_object(api.commerce.handle, cID))
}

// =============================================================================
// EDI Documents API (6/6 = 100%)
// =============================================================================

type EdiDocument struct {
	ID           string  `json:"id"`
	DocumentType string  `json:"document_type"`
	Direction    string  `json:"direction"`
	Status       string  `json:"status"`
	Partner      *string `json:"partner,omitempty"`
	Reference    *string `json:"reference,omitempty"`
	Payload      *string `json:"payload,omitempty"`
	ErrorMessage *string `json:"error_message,omitempty"`
	CreatedAt    string  `json:"created_at"`
	UpdatedAt    string  `json:"updated_at"`
}

type CreateEdiDocumentInput struct {
	DocumentType string  `json:"document_type"`
	Direction    string  `json:"direction,omitempty"`
	Partner      *string `json:"partner,omitempty"`
	Reference    *string `json:"reference,omitempty"`
	Payload      *string `json:"payload,omitempty"`
}

type EdiDocumentFilter struct {
	DocumentType *string `json:"document_type,omitempty"`
	Direction    *string `json:"direction,omitempty"`
	Status       *string `json:"status,omitempty"`
	Partner      *string `json:"partner,omitempty"`
	Limit        *uint32 `json:"limit,omitempty"`
	Offset       *uint32 `json:"offset,omitempty"`
}

type EdiCount struct {
	Key   string `json:"key"`
	Count uint64 `json:"count"`
}

type EdiAggregateSummary struct {
	Total    uint64     `json:"total"`
	ByStatus []EdiCount `json:"by_status"`
	ByType   []EdiCount `json:"by_type"`
}

type EdiDocumentsAPI struct {
	commerce *Commerce
}

func (api *EdiDocumentsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_edi_is_supported(api.commerce.handle))
}

func (api *EdiDocumentsAPI) Create(input CreateEdiDocumentInput) (*EdiDocument, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[EdiDocument](C.stateset_edi_create(api.commerce.handle, cJSON))
}

func (api *EdiDocumentsAPI) Get(id string) (*EdiDocument, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[EdiDocument](C.stateset_edi_get(api.commerce.handle, cID))
}

func (api *EdiDocumentsAPI) List(filter *EdiDocumentFilter) ([]EdiDocument, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[EdiDocument](C.stateset_edi_list(api.commerce.handle, cJSON))
}

func (api *EdiDocumentsAPI) SetStatus(id, status string, errorMessage *string) (*EdiDocument, error) {
	cID := C.CString(id)
	cStatus := C.CString(status)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cStatus))
	var cErr *C.char
	if errorMessage != nil {
		cErr = C.CString(*errorMessage)
		defer C.free(unsafe.Pointer(cErr))
	}
	return parseStorefrontJSON[EdiDocument](C.stateset_edi_set_status(api.commerce.handle, cID, cStatus, cErr))
}

func (api *EdiDocumentsAPI) Summary() (*EdiAggregateSummary, error) {
	return parseStorefrontJSON[EdiAggregateSummary](C.stateset_edi_summary(api.commerce.handle))
}

// =============================================================================
// Integration Field Mappings API (9/9 = 100%)
// =============================================================================

type IntegrationFieldMapping struct {
	ID                 string  `json:"id"`
	IntegrationAccount string  `json:"integration_account"`
	MappingGroup       string  `json:"mapping_group"`
	SourceField        string  `json:"source_field"`
	DestinationField   string  `json:"destination_field"`
	Template           *string `json:"template,omitempty"`
	Transform          string  `json:"transform"`
	Fallback           *string `json:"fallback,omitempty"`
	IsActive           bool    `json:"is_active"`
	CreatedAt          string  `json:"created_at"`
	UpdatedAt          string  `json:"updated_at"`
}

type CreateIntegrationFieldMappingInput struct {
	IntegrationAccount string  `json:"integration_account"`
	MappingGroup       string  `json:"mapping_group"`
	SourceField        string  `json:"source_field"`
	DestinationField   string  `json:"destination_field"`
	Template           *string `json:"template,omitempty"`
	Transform          string  `json:"transform,omitempty"`
	Fallback           *string `json:"fallback,omitempty"`
}

type UpdateIntegrationFieldMappingInput struct {
	DestinationField *string `json:"destination_field,omitempty"`
	Template         *string `json:"template,omitempty"`
	Transform        *string `json:"transform,omitempty"`
	Fallback         *string `json:"fallback,omitempty"`
	IsActive         *bool   `json:"is_active,omitempty"`
}

type IntegrationFieldMappingFilter struct {
	IntegrationAccount *string `json:"integration_account,omitempty"`
	MappingGroup       *string `json:"mapping_group,omitempty"`
	SourceField        *string `json:"source_field,omitempty"`
	IsActive           *bool   `json:"is_active,omitempty"`
	Limit              *uint32 `json:"limit,omitempty"`
	Offset             *uint32 `json:"offset,omitempty"`
}

type IntegrationFieldMappingsAPI struct {
	commerce *Commerce
}

func (api *IntegrationFieldMappingsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_ifmap_is_supported(api.commerce.handle))
}

func (api *IntegrationFieldMappingsAPI) Create(input CreateIntegrationFieldMappingInput) (*IntegrationFieldMapping, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[IntegrationFieldMapping](C.stateset_ifmap_create(api.commerce.handle, cJSON))
}

func (api *IntegrationFieldMappingsAPI) Get(id string) (*IntegrationFieldMapping, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[IntegrationFieldMapping](C.stateset_ifmap_get(api.commerce.handle, cID))
}

func (api *IntegrationFieldMappingsAPI) Update(id string, input UpdateIntegrationFieldMappingInput) (*IntegrationFieldMapping, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[IntegrationFieldMapping](C.stateset_ifmap_update(api.commerce.handle, cID, cJSON))
}

func (api *IntegrationFieldMappingsAPI) List(filter *IntegrationFieldMappingFilter) ([]IntegrationFieldMapping, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[IntegrationFieldMapping](C.stateset_ifmap_list(api.commerce.handle, cJSON))
}

func (api *IntegrationFieldMappingsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_ifmap_delete(api.commerce.handle, cID))
}

func (api *IntegrationFieldMappingsAPI) BulkCreate(items []CreateIntegrationFieldMappingInput) (uint64, error) {
	payload, err := marshalCoreV2JSON(items)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_ifmap_bulk_create(api.commerce.handle, cJSON))
}

func (api *IntegrationFieldMappingsAPI) BulkDelete(ids []string) (uint64, error) {
	payload, err := marshalCoreV2JSON(ids)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_ifmap_bulk_delete(api.commerce.handle, cJSON))
}

func (api *IntegrationFieldMappingsAPI) DistinctGroups(integrationAccount string) ([]string, error) {
	cAcct := C.CString(integrationAccount)
	defer C.free(unsafe.Pointer(cAcct))
	return parseStorefrontJSONArray[string](C.stateset_ifmap_distinct_groups(api.commerce.handle, cAcct))
}

// =============================================================================
// Integration Mappings API (8/8 = 100%)
// =============================================================================

type IntegrationMapping struct {
	ID            string `json:"id"`
	Integration   string `json:"integration"`
	MappingGroup  string `json:"mapping_group"`
	FieldName     string `json:"field_name"`
	ExternalValue string `json:"external_value"`
	InternalValue string `json:"internal_value"`
	IsActive      bool   `json:"is_active"`
	CreatedAt     string `json:"created_at"`
	UpdatedAt     string `json:"updated_at"`
}

type CreateIntegrationMappingInput struct {
	Integration   string `json:"integration"`
	MappingGroup  string `json:"mapping_group"`
	FieldName     string `json:"field_name"`
	ExternalValue string `json:"external_value"`
	InternalValue string `json:"internal_value"`
}

type UpdateIntegrationMappingInput struct {
	InternalValue *string `json:"internal_value,omitempty"`
	IsActive      *bool   `json:"is_active,omitempty"`
}

type IntegrationMappingFilter struct {
	Integration  *string `json:"integration,omitempty"`
	MappingGroup *string `json:"mapping_group,omitempty"`
	FieldName    *string `json:"field_name,omitempty"`
	IsActive     *bool   `json:"is_active,omitempty"`
	Limit        *uint32 `json:"limit,omitempty"`
	Offset       *uint32 `json:"offset,omitempty"`
}

type MappingLookup struct {
	Integration   string `json:"integration"`
	MappingGroup  string `json:"mapping_group"`
	FieldName     string `json:"field_name"`
	ExternalValue string `json:"external_value"`
}

type IntegrationMappingsAPI struct {
	commerce *Commerce
}

func (api *IntegrationMappingsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_imap_is_supported(api.commerce.handle))
}

func (api *IntegrationMappingsAPI) Create(input CreateIntegrationMappingInput) (*IntegrationMapping, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[IntegrationMapping](C.stateset_imap_create(api.commerce.handle, cJSON))
}

func (api *IntegrationMappingsAPI) Get(id string) (*IntegrationMapping, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[IntegrationMapping](C.stateset_imap_get(api.commerce.handle, cID))
}

func (api *IntegrationMappingsAPI) Update(id string, input UpdateIntegrationMappingInput) (*IntegrationMapping, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[IntegrationMapping](C.stateset_imap_update(api.commerce.handle, cID, cJSON))
}

func (api *IntegrationMappingsAPI) List(filter *IntegrationMappingFilter) ([]IntegrationMapping, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[IntegrationMapping](C.stateset_imap_list(api.commerce.handle, cJSON))
}

func (api *IntegrationMappingsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_imap_delete(api.commerce.handle, cID))
}

func (api *IntegrationMappingsAPI) BulkUpsert(items []CreateIntegrationMappingInput) (uint64, error) {
	payload, err := marshalCoreV2JSON(items)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_imap_bulk_upsert(api.commerce.handle, cJSON))
}

func (api *IntegrationMappingsAPI) Resolve(lookup MappingLookup) (*string, error) {
	payload, err := marshalCoreV2JSON(lookup)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseOptionalStorefrontJSON[string](C.stateset_imap_resolve(api.commerce.handle, cJSON))
}

// =============================================================================
// Maintenance API (10/10 = 100%)
// =============================================================================

type BackupManifest struct {
	ManifestVersion uint32 `json:"manifest_version"`
	SchemaVersion   string `json:"schema_version"`
	MigrationCount  int    `json:"migration_count"`
	EngineVersion   string `json:"engine_version"`
	CreatedAt       string `json:"created_at"`
	SourcePath      string `json:"source_path"`
	SizeBytes       uint64 `json:"size_bytes"`
	Checksum        string `json:"checksum"`
}

type BackupReport struct {
	BackupPath   string         `json:"backup_path"`
	ManifestPath string         `json:"manifest_path"`
	Manifest     BackupManifest `json:"manifest"`
}

type RestoreOptions struct {
	Overwrite        bool `json:"overwrite,omitempty"`
	SkipChecksum     bool `json:"skip_checksum,omitempty"`
	AllowNewerSchema bool `json:"allow_newer_schema,omitempty"`
}

type RestoreReport struct {
	TargetPath       string `json:"target_path"`
	SchemaVersion    string `json:"schema_version"`
	SizeBytes        uint64 `json:"size_bytes"`
	ChecksumVerified bool   `json:"checksum_verified"`
	ReplacedExisting bool   `json:"replaced_existing"`
}

type ExportOptions struct {
	Domains       []string `json:"domains,omitempty"`
	PageSize      *uint32  `json:"page_size,omitempty"`
	Pretty        bool     `json:"pretty,omitempty"`
	SchemaVersion string   `json:"schema_version,omitempty"`
}

type ExportReport struct {
	Counts [][]any `json:"counts"`
	Total  int     `json:"total"`
}

type ExportAllResult struct {
	Data   string  `json:"data"`
	Counts [][]any `json:"counts"`
	Total  int     `json:"total"`
}

type ImportOptions struct {
	Domains    []string `json:"domains,omitempty"`
	OnConflict string   `json:"on_conflict,omitempty"`
	DryRun     bool     `json:"dry_run,omitempty"`
}

type ImportReport struct {
	Created            [][]any  `json:"created"`
	Skipped            [][]any  `json:"skipped"`
	UnsupportedDomains []string `json:"unsupported_domains"`
	TotalCreated       int      `json:"total_created"`
}

type MaintenanceAPI struct {
	commerce *Commerce
}

func (api *MaintenanceAPI) SupportsBackup() (bool, error) {
	return parseCoreV2Bool(C.stateset_maint_supports_backup(api.commerce.handle))
}

func (api *MaintenanceAPI) BackupTo(backupPath string) (*BackupReport, error) {
	cPath := C.CString(backupPath)
	defer C.free(unsafe.Pointer(cPath))
	return parseStorefrontJSON[BackupReport](C.stateset_maint_backup_to(api.commerce.handle, cPath))
}

func (api *MaintenanceAPI) RestoreFrom(backupPath, targetPath string, options *RestoreOptions) (*RestoreReport, error) {
	payload, err := marshalCoreV2OptionalJSON(options)
	if err != nil {
		return nil, err
	}
	cSrc := C.CString(backupPath)
	cDst := C.CString(targetPath)
	cOpts := C.CString(payload)
	defer C.free(unsafe.Pointer(cSrc))
	defer C.free(unsafe.Pointer(cDst))
	defer C.free(unsafe.Pointer(cOpts))
	return parseStorefrontJSON[RestoreReport](C.stateset_maint_restore_from(api.commerce.handle, cSrc, cDst, cOpts))
}

func (api *MaintenanceAPI) ExportAll(options *ExportOptions) (*ExportAllResult, error) {
	payload, err := marshalCoreV2OptionalJSON(options)
	if err != nil {
		return nil, err
	}
	cOpts := C.CString(payload)
	defer C.free(unsafe.Pointer(cOpts))
	return parseStorefrontJSON[ExportAllResult](C.stateset_maint_export_all(api.commerce.handle, cOpts))
}

func (api *MaintenanceAPI) ExportToFile(path string) (*ExportReport, error) {
	cPath := C.CString(path)
	defer C.free(unsafe.Pointer(cPath))
	return parseStorefrontJSON[ExportReport](C.stateset_maint_export_to_file(api.commerce.handle, cPath))
}

func (api *MaintenanceAPI) ExportToFileWith(path string, options *ExportOptions) (*ExportReport, error) {
	payload, err := marshalCoreV2OptionalJSON(options)
	if err != nil {
		return nil, err
	}
	cPath := C.CString(path)
	cOpts := C.CString(payload)
	defer C.free(unsafe.Pointer(cPath))
	defer C.free(unsafe.Pointer(cOpts))
	return parseStorefrontJSON[ExportReport](C.stateset_maint_export_to_file_with(api.commerce.handle, cPath, cOpts))
}

func (api *MaintenanceAPI) ImportAll(dataJSON string, options *ImportOptions) (*ImportReport, error) {
	payload, err := marshalCoreV2OptionalJSON(options)
	if err != nil {
		return nil, err
	}
	cData := C.CString(dataJSON)
	cOpts := C.CString(payload)
	defer C.free(unsafe.Pointer(cData))
	defer C.free(unsafe.Pointer(cOpts))
	return parseStorefrontJSON[ImportReport](C.stateset_maint_import_all(api.commerce.handle, cData, cOpts))
}

func (api *MaintenanceAPI) ImportFromFile(path string, options *ImportOptions) (*ImportReport, error) {
	payload, err := marshalCoreV2OptionalJSON(options)
	if err != nil {
		return nil, err
	}
	cPath := C.CString(path)
	cOpts := C.CString(payload)
	defer C.free(unsafe.Pointer(cPath))
	defer C.free(unsafe.Pointer(cOpts))
	return parseStorefrontJSON[ImportReport](C.stateset_maint_import_from_file(api.commerce.handle, cPath, cOpts))
}

func (api *MaintenanceAPI) ExportableDomains() ([]string, error) {
	return parseStorefrontJSONArray[string](C.stateset_maint_exportable_domains(api.commerce.handle))
}

func (api *MaintenanceAPI) ImportableDomains() ([]string, error) {
	return parseStorefrontJSONArray[string](C.stateset_maint_importable_domains(api.commerce.handle))
}

// =============================================================================
// Price Levels API (9/9 = 100%)
// =============================================================================

type PriceLevel struct {
	ID              string  `json:"id"`
	Name            string  `json:"name"`
	Code            string  `json:"code"`
	Description     *string `json:"description,omitempty"`
	AdjustmentType  string  `json:"adjustment_type"`
	AdjustmentValue string  `json:"adjustment_value"`
	Currency        string  `json:"currency"`
	IsActive        bool    `json:"is_active"`
	CreatedAt       string  `json:"created_at"`
	UpdatedAt       string  `json:"updated_at"`
}

type PriceLevelEntry struct {
	PriceLevelID string `json:"price_level_id"`
	ProductID    string `json:"product_id"`
	Price        string `json:"price"`
	CreatedAt    string `json:"created_at"`
	UpdatedAt    string `json:"updated_at"`
}

type CreatePriceLevelInput struct {
	Name            string  `json:"name"`
	Code            string  `json:"code"`
	Description     *string `json:"description,omitempty"`
	AdjustmentType  string  `json:"adjustment_type,omitempty"`
	AdjustmentValue string  `json:"adjustment_value,omitempty"`
	Currency        *string `json:"currency,omitempty"`
}

type UpdatePriceLevelInput struct {
	Name            *string `json:"name,omitempty"`
	Description     *string `json:"description,omitempty"`
	AdjustmentType  *string `json:"adjustment_type,omitempty"`
	AdjustmentValue *string `json:"adjustment_value,omitempty"`
	IsActive        *bool   `json:"is_active,omitempty"`
}

type PriceLevelFilter struct {
	IsActive *bool   `json:"is_active,omitempty"`
	Limit    *uint32 `json:"limit,omitempty"`
	Offset   *uint32 `json:"offset,omitempty"`
}

type PriceLevelsAPI struct {
	commerce *Commerce
}

func (api *PriceLevelsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_plevel_is_supported(api.commerce.handle))
}

func (api *PriceLevelsAPI) Create(input CreatePriceLevelInput) (*PriceLevel, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PriceLevel](C.stateset_plevel_create(api.commerce.handle, cJSON))
}

func (api *PriceLevelsAPI) Get(id string) (*PriceLevel, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[PriceLevel](C.stateset_plevel_get(api.commerce.handle, cID))
}

func (api *PriceLevelsAPI) Update(id string, input UpdatePriceLevelInput) (*PriceLevel, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PriceLevel](C.stateset_plevel_update(api.commerce.handle, cID, cJSON))
}

func (api *PriceLevelsAPI) List(filter *PriceLevelFilter) ([]PriceLevel, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PriceLevel](C.stateset_plevel_list(api.commerce.handle, cJSON))
}

func (api *PriceLevelsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_plevel_delete(api.commerce.handle, cID))
}

func (api *PriceLevelsAPI) SetEntry(id, productID, price string) (*PriceLevelEntry, error) {
	cID := C.CString(id)
	cProd := C.CString(productID)
	cPrice := C.CString(price)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cProd))
	defer C.free(unsafe.Pointer(cPrice))
	return parseStorefrontJSON[PriceLevelEntry](C.stateset_plevel_set_entry(api.commerce.handle, cID, cProd, cPrice))
}

func (api *PriceLevelsAPI) DeleteEntry(id, productID string) error {
	cID := C.CString(id)
	cProd := C.CString(productID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cProd))
	return parseCoreV2Unit(C.stateset_plevel_delete_entry(api.commerce.handle, cID, cProd))
}

func (api *PriceLevelsAPI) ListEntries(id string) ([]PriceLevelEntry, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[PriceLevelEntry](C.stateset_plevel_list_entries(api.commerce.handle, cID))
}

// =============================================================================
// Price Schedules API (10/10 = 100%)
// =============================================================================

type PriceSchedule struct {
	ID        string  `json:"id"`
	Name      string  `json:"name"`
	Code      *string `json:"code,omitempty"`
	Currency  string  `json:"currency"`
	StartsAt  *string `json:"starts_at,omitempty"`
	EndsAt    *string `json:"ends_at,omitempty"`
	IsActive  bool    `json:"is_active"`
	Priority  int32   `json:"priority"`
	CreatedAt string  `json:"created_at"`
	UpdatedAt string  `json:"updated_at"`
}

type PriceScheduleEntry struct {
	PriceScheduleID string `json:"price_schedule_id"`
	ProductID       string `json:"product_id"`
	Price           string `json:"price"`
	CreatedAt       string `json:"created_at"`
	UpdatedAt       string `json:"updated_at"`
}

type CreatePriceScheduleInput struct {
	Name     string  `json:"name"`
	Code     *string `json:"code,omitempty"`
	Currency *string `json:"currency,omitempty"`
	StartsAt *string `json:"starts_at,omitempty"`
	EndsAt   *string `json:"ends_at,omitempty"`
	Priority int32   `json:"priority,omitempty"`
}

type UpdatePriceScheduleInput struct {
	Name     *string `json:"name,omitempty"`
	Code     *string `json:"code,omitempty"`
	StartsAt *string `json:"starts_at,omitempty"`
	EndsAt   *string `json:"ends_at,omitempty"`
	IsActive *bool   `json:"is_active,omitempty"`
	Priority *int32  `json:"priority,omitempty"`
}

type PriceScheduleFilter struct {
	IsActive *bool   `json:"is_active,omitempty"`
	Limit    *uint32 `json:"limit,omitempty"`
	Offset   *uint32 `json:"offset,omitempty"`
}

type PriceSchedulesAPI struct {
	commerce *Commerce
}

func (api *PriceSchedulesAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_psched_is_supported(api.commerce.handle))
}

func (api *PriceSchedulesAPI) Create(input CreatePriceScheduleInput) (*PriceSchedule, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PriceSchedule](C.stateset_psched_create(api.commerce.handle, cJSON))
}

func (api *PriceSchedulesAPI) Get(id string) (*PriceSchedule, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[PriceSchedule](C.stateset_psched_get(api.commerce.handle, cID))
}

func (api *PriceSchedulesAPI) Update(id string, input UpdatePriceScheduleInput) (*PriceSchedule, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PriceSchedule](C.stateset_psched_update(api.commerce.handle, cID, cJSON))
}

func (api *PriceSchedulesAPI) List(filter *PriceScheduleFilter) ([]PriceSchedule, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PriceSchedule](C.stateset_psched_list(api.commerce.handle, cJSON))
}

func (api *PriceSchedulesAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_psched_delete(api.commerce.handle, cID))
}

func (api *PriceSchedulesAPI) SetEntry(id, productID, price string) (*PriceScheduleEntry, error) {
	cID := C.CString(id)
	cProd := C.CString(productID)
	cPrice := C.CString(price)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cProd))
	defer C.free(unsafe.Pointer(cPrice))
	return parseStorefrontJSON[PriceScheduleEntry](C.stateset_psched_set_entry(api.commerce.handle, cID, cProd, cPrice))
}

func (api *PriceSchedulesAPI) DeleteEntry(id, productID string) error {
	cID := C.CString(id)
	cProd := C.CString(productID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cProd))
	return parseCoreV2Unit(C.stateset_psched_delete_entry(api.commerce.handle, cID, cProd))
}

func (api *PriceSchedulesAPI) ListEntries(id string) ([]PriceScheduleEntry, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[PriceScheduleEntry](C.stateset_psched_list_entries(api.commerce.handle, cID))
}

func (api *PriceSchedulesAPI) ResolvePrice(productID, atRFC3339 string) (*string, error) {
	cProd := C.CString(productID)
	cAt := C.CString(atRFC3339)
	defer C.free(unsafe.Pointer(cProd))
	defer C.free(unsafe.Pointer(cAt))
	return parseOptionalStorefrontJSON[string](C.stateset_psched_resolve_price(api.commerce.handle, cProd, cAt))
}

// =============================================================================
// Print Stations API (9/9 = 100%)
// =============================================================================

type PrintStation struct {
	ID         string   `json:"id"`
	Name       string   `json:"name"`
	Printers   []string `json:"printers"`
	Revoked    bool     `json:"revoked"`
	LastSeenAt *string  `json:"last_seen_at,omitempty"`
	CreatedAt  string   `json:"created_at"`
	UpdatedAt  string   `json:"updated_at"`
}

type PairStationResult struct {
	Station PrintStation `json:"station"`
	Token   string       `json:"token"`
}

type PrintJob struct {
	ID          string  `json:"id"`
	StationID   string  `json:"station_id"`
	PrinterName *string `json:"printer_name,omitempty"`
	PayloadKind string  `json:"payload_kind"`
	Payload     string  `json:"payload"`
	Status      string  `json:"status"`
	CreatedAt   string  `json:"created_at"`
	PickedUpAt  *string `json:"picked_up_at,omitempty"`
}

type CreatePrintStationInput struct {
	Name     string   `json:"name"`
	Printers []string `json:"printers,omitempty"`
}

type EnqueuePrintJobInput struct {
	PrinterName *string `json:"printer_name,omitempty"`
	PayloadKind string  `json:"payload_kind,omitempty"`
	Payload     string  `json:"payload"`
}

type PrintJobFilter struct {
	Status *string `json:"status,omitempty"`
	Limit  *uint32 `json:"limit,omitempty"`
	Offset *uint32 `json:"offset,omitempty"`
}

type PrintStationsAPI struct {
	commerce *Commerce
}

func (api *PrintStationsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_pstat_is_supported(api.commerce.handle))
}

func (api *PrintStationsAPI) Pair(input CreatePrintStationInput) (*PairStationResult, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PairStationResult](C.stateset_pstat_pair(api.commerce.handle, cJSON))
}

func (api *PrintStationsAPI) ListStations() ([]PrintStation, error) {
	return parseStorefrontJSONArray[PrintStation](C.stateset_pstat_list_stations(api.commerce.handle))
}

func (api *PrintStationsAPI) GetStation(id string) (*PrintStation, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[PrintStation](C.stateset_pstat_get_station(api.commerce.handle, cID))
}

func (api *PrintStationsAPI) RevokeStation(id string) (*PrintStation, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PrintStation](C.stateset_pstat_revoke_station(api.commerce.handle, cID))
}

func (api *PrintStationsAPI) EnqueueJob(stationID string, input EnqueuePrintJobInput) (*PrintJob, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cSID := C.CString(stationID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cSID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PrintJob](C.stateset_pstat_enqueue_job(api.commerce.handle, cSID, cJSON))
}

func (api *PrintStationsAPI) NextJob(stationID string) (*PrintJob, error) {
	cSID := C.CString(stationID)
	defer C.free(unsafe.Pointer(cSID))
	return parseOptionalStorefrontJSON[PrintJob](C.stateset_pstat_next_job(api.commerce.handle, cSID))
}

func (api *PrintStationsAPI) CompleteJob(jobID string, success bool) (*PrintJob, error) {
	cJID := C.CString(jobID)
	defer C.free(unsafe.Pointer(cJID))
	flag := C.int(0)
	if success {
		flag = 1
	}
	return parseStorefrontJSON[PrintJob](C.stateset_pstat_complete_job(api.commerce.handle, cJID, flag))
}

func (api *PrintStationsAPI) ListJobs(stationID string, filter *PrintJobFilter) ([]PrintJob, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cSID := C.CString(stationID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cSID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PrintJob](C.stateset_pstat_list_jobs(api.commerce.handle, cSID, cJSON))
}

// =============================================================================
// Purgatory API (7/7 = 100%)
// =============================================================================

type PurgatoryLineItem struct {
	ID               string  `json:"id"`
	PurgatoryOrderID string  `json:"purgatory_order_id"`
	ExternalSKU      string  `json:"external_sku"`
	ProductID        *string `json:"product_id,omitempty"`
	Quantity         string  `json:"quantity"`
	IgnoreItem       bool    `json:"ignore_item"`
	NonPhysical      bool    `json:"non_physical"`
}

type PurgatoryOrder struct {
	ID              string              `json:"id"`
	ChannelID       *string             `json:"channel_id,omitempty"`
	ExternalOrderID string              `json:"external_order_id"`
	ExternalStatus  *string             `json:"external_status,omitempty"`
	IsPosted        bool                `json:"is_posted"`
	HoldReason      *string             `json:"hold_reason,omitempty"`
	Metadata        json.RawMessage     `json:"metadata,omitempty"`
	Items           []PurgatoryLineItem `json:"items"`
	CreatedAt       string              `json:"created_at"`
	UpdatedAt       string              `json:"updated_at"`
}

type IngestLineItemInput struct {
	ExternalSKU string  `json:"external_sku"`
	Quantity    string  `json:"quantity"`
	ProductID   *string `json:"product_id,omitempty"`
}

type IngestOrderInput struct {
	ChannelID       *string               `json:"channel_id,omitempty"`
	ExternalOrderID string                `json:"external_order_id"`
	ExternalStatus  *string               `json:"external_status,omitempty"`
	Metadata        json.RawMessage       `json:"metadata,omitempty"`
	Items           []IngestLineItemInput `json:"items"`
}

type MapPurgatoryLineInput struct {
	ProductID   *string `json:"product_id,omitempty"`
	IgnoreItem  *bool   `json:"ignore_item,omitempty"`
	NonPhysical *bool   `json:"non_physical,omitempty"`
}

type PurgatoryFilter struct {
	ChannelID *string `json:"channel_id,omitempty"`
	IsPosted  *bool   `json:"is_posted,omitempty"`
	Limit     *uint32 `json:"limit,omitempty"`
	Offset    *uint32 `json:"offset,omitempty"`
}

type PurgatoryAPI struct {
	commerce *Commerce
}

func (api *PurgatoryAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_purg_is_supported(api.commerce.handle))
}

func (api *PurgatoryAPI) Ingest(input IngestOrderInput) (*PurgatoryOrder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PurgatoryOrder](C.stateset_purg_ingest(api.commerce.handle, cJSON))
}

func (api *PurgatoryAPI) Get(id string) (*PurgatoryOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[PurgatoryOrder](C.stateset_purg_get(api.commerce.handle, cID))
}

func (api *PurgatoryAPI) List(filter *PurgatoryFilter) ([]PurgatoryOrder, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PurgatoryOrder](C.stateset_purg_list(api.commerce.handle, cJSON))
}

func (api *PurgatoryAPI) MapLine(id, lineID string, input MapPurgatoryLineInput) (*PurgatoryOrder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cLine := C.CString(lineID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cLine))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PurgatoryOrder](C.stateset_purg_map_line(api.commerce.handle, cID, cLine, cJSON))
}

func (api *PurgatoryAPI) Post(id string) (*PurgatoryOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PurgatoryOrder](C.stateset_purg_post(api.commerce.handle, cID))
}

func (api *PurgatoryAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_purg_delete(api.commerce.handle, cID))
}

// =============================================================================
// Search Config API (8/8 = 100%)
// =============================================================================

type SearchField struct {
	FieldName string  `json:"field_name"`
	Weight    float64 `json:"weight"`
	Tokenizer string  `json:"tokenizer"`
	Enabled   bool    `json:"enabled"`
}

type FacetConfig struct {
	FieldName   string  `json:"field_name"`
	FacetType   string  `json:"facet_type"`
	DisplayName string  `json:"display_name"`
	SortOrder   int32   `json:"sort_order"`
	MaxValues   *uint32 `json:"max_values,omitempty"`
}

type SynonymGroup struct {
	Canonical string   `json:"canonical"`
	Synonyms  []string `json:"synonyms"`
}

type BoostRule struct {
	Field       string  `json:"field"`
	ValueMatch  string  `json:"value_match"`
	BoostFactor float64 `json:"boost_factor"`
}

type SearchConfig struct {
	ID               string         `json:"id"`
	Name             string         `json:"name"`
	Description      *string        `json:"description,omitempty"`
	SearchableFields []SearchField  `json:"searchable_fields"`
	Facets           []FacetConfig  `json:"facets"`
	Synonyms         []SynonymGroup `json:"synonyms"`
	BoostRules       []BoostRule    `json:"boost_rules"`
	IsActive         bool           `json:"is_active"`
	CreatedAt        string         `json:"created_at"`
	UpdatedAt        string         `json:"updated_at"`
}

type CreateSearchConfigInput struct {
	Name             string         `json:"name"`
	Description      *string        `json:"description,omitempty"`
	SearchableFields []SearchField  `json:"searchable_fields,omitempty"`
	Facets           []FacetConfig  `json:"facets,omitempty"`
	Synonyms         []SynonymGroup `json:"synonyms,omitempty"`
	BoostRules       []BoostRule    `json:"boost_rules,omitempty"`
}

type UpdateSearchConfigInput struct {
	Name             *string        `json:"name,omitempty"`
	Description      *string        `json:"description,omitempty"`
	ClearDescription *bool          `json:"clear_description,omitempty"`
	SearchableFields []SearchField  `json:"searchable_fields,omitempty"`
	Facets           []FacetConfig  `json:"facets,omitempty"`
	Synonyms         []SynonymGroup `json:"synonyms,omitempty"`
	BoostRules       []BoostRule    `json:"boost_rules,omitempty"`
	IsActive         *bool          `json:"is_active,omitempty"`
}

type SearchConfigFilter struct {
	IsActive *bool   `json:"is_active,omitempty"`
	Name     *string `json:"name,omitempty"`
	Limit    *uint32 `json:"limit,omitempty"`
	Offset   *uint32 `json:"offset,omitempty"`
}

type SearchConfigAPI struct {
	commerce *Commerce
}

func (api *SearchConfigAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_scfg_is_supported(api.commerce.handle))
}

func (api *SearchConfigAPI) Create(input CreateSearchConfigInput) (*SearchConfig, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SearchConfig](C.stateset_scfg_create(api.commerce.handle, cJSON))
}

func (api *SearchConfigAPI) Get(id string) (*SearchConfig, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[SearchConfig](C.stateset_scfg_get(api.commerce.handle, cID))
}

func (api *SearchConfigAPI) Update(id string, input UpdateSearchConfigInput) (*SearchConfig, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SearchConfig](C.stateset_scfg_update(api.commerce.handle, cID, cJSON))
}

func (api *SearchConfigAPI) List(filter *SearchConfigFilter) ([]SearchConfig, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[SearchConfig](C.stateset_scfg_list(api.commerce.handle, cJSON))
}

func (api *SearchConfigAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_scfg_delete(api.commerce.handle, cID))
}

func (api *SearchConfigAPI) GetActive() (*SearchConfig, error) {
	return parseOptionalStorefrontJSON[SearchConfig](C.stateset_scfg_get_active(api.commerce.handle))
}

func (api *SearchConfigAPI) SetActive(id string) (*SearchConfig, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[SearchConfig](C.stateset_scfg_set_active(api.commerce.handle, cID))
}

// =============================================================================
// Stock Snapshots API (7/7 = 100%)
// =============================================================================

type StockSnapshotLine struct {
	ID                string  `json:"id"`
	StockSnapshotID   string  `json:"stock_snapshot_id"`
	ProductID         *string `json:"product_id,omitempty"`
	SKU               string  `json:"sku"`
	QuantityOnHand    string  `json:"quantity_on_hand"`
	QuantityAvailable string  `json:"quantity_available"`
	Location          *string `json:"location,omitempty"`
}

type StockSnapshot struct {
	ID         string              `json:"id"`
	Label      *string             `json:"label,omitempty"`
	TotalSKUs  uint64              `json:"total_skus"`
	TotalUnits string              `json:"total_units"`
	Lines      []StockSnapshotLine `json:"lines"`
	CapturedAt string              `json:"captured_at"`
}

type CaptureStockSnapshotInput struct {
	Label *string `json:"label,omitempty"`
}

type StockSnapshotFilter struct {
	Limit  *uint32 `json:"limit,omitempty"`
	Offset *uint32 `json:"offset,omitempty"`
}

type StockSnapshotsAPI struct {
	commerce *Commerce
}

func (api *StockSnapshotsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_ssnap_is_supported(api.commerce.handle))
}

func (api *StockSnapshotsAPI) InventoryAging(asOfDate string) (json.RawMessage, error) {
	cDate := C.CString(asOfDate)
	defer C.free(unsafe.Pointer(cDate))
	res, err := parseStorefrontJSON[json.RawMessage](C.stateset_ssnap_inventory_aging(api.commerce.handle, cDate))
	if err != nil {
		return nil, err
	}
	return *res, nil
}

func (api *StockSnapshotsAPI) Capture(input *CaptureStockSnapshotInput) (*StockSnapshot, error) {
	payload, err := marshalCoreV2OptionalJSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[StockSnapshot](C.stateset_ssnap_capture(api.commerce.handle, cJSON))
}

func (api *StockSnapshotsAPI) Get(id string) (*StockSnapshot, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[StockSnapshot](C.stateset_ssnap_get(api.commerce.handle, cID))
}

func (api *StockSnapshotsAPI) Latest() (*StockSnapshot, error) {
	return parseOptionalStorefrontJSON[StockSnapshot](C.stateset_ssnap_latest(api.commerce.handle))
}

func (api *StockSnapshotsAPI) List(filter *StockSnapshotFilter) ([]StockSnapshot, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[StockSnapshot](C.stateset_ssnap_list(api.commerce.handle, cJSON))
}

func (api *StockSnapshotsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_ssnap_delete(api.commerce.handle, cID))
}

// =============================================================================
// Supplier SKUs API (7/7 = 100%)
// =============================================================================

type SupplierSku struct {
	ID           string  `json:"id"`
	ProductID    string  `json:"product_id"`
	SupplierID   string  `json:"supplier_id"`
	SKU          string  `json:"sku"`
	UnitCost     *string `json:"unit_cost,omitempty"`
	Currency     string  `json:"currency"`
	MinOrderQty  *string `json:"min_order_qty,omitempty"`
	LeadTimeDays *int32  `json:"lead_time_days,omitempty"`
	IsPreferred  bool    `json:"is_preferred"`
	CreatedAt    string  `json:"created_at"`
	UpdatedAt    string  `json:"updated_at"`
}

type CreateSupplierSkuInput struct {
	ProductID    string  `json:"product_id"`
	SupplierID   string  `json:"supplier_id"`
	SKU          string  `json:"sku"`
	UnitCost     *string `json:"unit_cost,omitempty"`
	Currency     *string `json:"currency,omitempty"`
	MinOrderQty  *string `json:"min_order_qty,omitempty"`
	LeadTimeDays *int32  `json:"lead_time_days,omitempty"`
}

type UpdateSupplierSkuInput struct {
	SKU          *string `json:"sku,omitempty"`
	UnitCost     *string `json:"unit_cost,omitempty"`
	Currency     *string `json:"currency,omitempty"`
	MinOrderQty  *string `json:"min_order_qty,omitempty"`
	LeadTimeDays *int32  `json:"lead_time_days,omitempty"`
	IsPreferred  *bool   `json:"is_preferred,omitempty"`
}

type BulkSupplierSkuItem struct {
	ProductID string  `json:"product_id"`
	SKU       string  `json:"sku"`
	UnitCost  *string `json:"unit_cost,omitempty"`
}

type SupplierSkuFilter struct {
	SupplierID *string `json:"supplier_id,omitempty"`
	ProductID  *string `json:"product_id,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

type SupplierSkusAPI struct {
	commerce *Commerce
}

func (api *SupplierSkusAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_ssku_is_supported(api.commerce.handle))
}

func (api *SupplierSkusAPI) Create(input CreateSupplierSkuInput) (*SupplierSku, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SupplierSku](C.stateset_ssku_create(api.commerce.handle, cJSON))
}

func (api *SupplierSkusAPI) Get(id string) (*SupplierSku, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[SupplierSku](C.stateset_ssku_get(api.commerce.handle, cID))
}

func (api *SupplierSkusAPI) Update(id string, input UpdateSupplierSkuInput) (*SupplierSku, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SupplierSku](C.stateset_ssku_update(api.commerce.handle, cID, cJSON))
}

func (api *SupplierSkusAPI) List(filter *SupplierSkuFilter) ([]SupplierSku, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[SupplierSku](C.stateset_ssku_list(api.commerce.handle, cJSON))
}

func (api *SupplierSkusAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_ssku_delete(api.commerce.handle, cID))
}

func (api *SupplierSkusAPI) BulkUpsert(supplierID string, items []BulkSupplierSkuItem) (uint64, error) {
	payload, err := marshalCoreV2JSON(items)
	if err != nil {
		return 0, err
	}
	cSID := C.CString(supplierID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cSID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_ssku_bulk_upsert(api.commerce.handle, cSID, cJSON))
}

// =============================================================================
// Topology Snapshots API (6/6 = 100%)
// =============================================================================

type TopologySnapshot struct {
	ID              string          `json:"id"`
	ChannelsTotal   uint64          `json:"channels_total"`
	ChannelsActive  uint64          `json:"channels_active"`
	WarehousesTotal uint64          `json:"warehouses_total"`
	ProductsTotal   uint64          `json:"products_total"`
	OpenOrders      uint64          `json:"open_orders"`
	Health          string          `json:"health"`
	Signals         json.RawMessage `json:"signals,omitempty"`
	CapturedAt      string          `json:"captured_at"`
}

type CaptureTopologySnapshotInput struct {
	ChannelsTotal   uint64          `json:"channels_total"`
	ChannelsActive  uint64          `json:"channels_active"`
	WarehousesTotal uint64          `json:"warehouses_total"`
	ProductsTotal   uint64          `json:"products_total"`
	OpenOrders      uint64          `json:"open_orders"`
	Signals         json.RawMessage `json:"signals,omitempty"`
}

type TopologySnapshotFilter struct {
	Health *string `json:"health,omitempty"`
	Limit  *uint32 `json:"limit,omitempty"`
	Offset *uint32 `json:"offset,omitempty"`
}

type TopologySnapshotsAPI struct {
	commerce *Commerce
}

func (api *TopologySnapshotsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_tsnap_is_supported(api.commerce.handle))
}

func (api *TopologySnapshotsAPI) Capture(input CaptureTopologySnapshotInput) (*TopologySnapshot, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[TopologySnapshot](C.stateset_tsnap_capture(api.commerce.handle, cJSON))
}

func (api *TopologySnapshotsAPI) Get(id string) (*TopologySnapshot, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[TopologySnapshot](C.stateset_tsnap_get(api.commerce.handle, cID))
}

func (api *TopologySnapshotsAPI) Latest() (*TopologySnapshot, error) {
	return parseOptionalStorefrontJSON[TopologySnapshot](C.stateset_tsnap_latest(api.commerce.handle))
}

func (api *TopologySnapshotsAPI) List(filter *TopologySnapshotFilter) ([]TopologySnapshot, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[TopologySnapshot](C.stateset_tsnap_list(api.commerce.handle, cJSON))
}

func (api *TopologySnapshotsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_tsnap_delete(api.commerce.handle, cID))
}

// =============================================================================
// Units of Measure API (11/11 = 100%)
// =============================================================================

type UnitClass struct {
	ID          string  `json:"id"`
	Name        string  `json:"name"`
	Description *string `json:"description,omitempty"`
	BaseUomID   *string `json:"base_uom_id,omitempty"`
	CreatedAt   string  `json:"created_at"`
	UpdatedAt   string  `json:"updated_at"`
}

type UnitOfMeasure struct {
	ID           string `json:"id"`
	UnitClassID  string `json:"unit_class_id"`
	Name         string `json:"name"`
	Abbreviation string `json:"abbreviation"`
	Factor       string `json:"factor"`
	IsBase       bool   `json:"is_base"`
	CreatedAt    string `json:"created_at"`
	UpdatedAt    string `json:"updated_at"`
}

type UnitConversionRule struct {
	ID        string  `json:"id"`
	RuleType  string  `json:"rule_type"`
	ProductID *string `json:"product_id,omitempty"`
	FromUomID string  `json:"from_uom_id"`
	ToUomID   string  `json:"to_uom_id"`
	Factor    string  `json:"factor"`
	CreatedAt string  `json:"created_at"`
	UpdatedAt string  `json:"updated_at"`
}

type CreateUnitClassInput struct {
	Name        string  `json:"name"`
	Description *string `json:"description,omitempty"`
}

type CreateUnitOfMeasureInput struct {
	UnitClassID  string `json:"unit_class_id"`
	Name         string `json:"name"`
	Abbreviation string `json:"abbreviation"`
	Factor       string `json:"factor"`
}

type UnitOfMeasureFilter struct {
	ClassID *string `json:"class_id,omitempty"`
	Limit   *uint32 `json:"limit,omitempty"`
	Offset  *uint32 `json:"offset,omitempty"`
}

type CreateUnitConversionRuleInput struct {
	RuleType  string  `json:"rule_type,omitempty"`
	ProductID *string `json:"product_id,omitempty"`
	FromUomID string  `json:"from_uom_id"`
	ToUomID   string  `json:"to_uom_id"`
	Factor    string  `json:"factor"`
}

type UnitsOfMeasureAPI struct {
	commerce *Commerce
}

func (api *UnitsOfMeasureAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_uom_is_supported(api.commerce.handle))
}

func (api *UnitsOfMeasureAPI) CreateClass(input CreateUnitClassInput) (*UnitClass, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[UnitClass](C.stateset_uom_create_class(api.commerce.handle, cJSON))
}

func (api *UnitsOfMeasureAPI) ListClasses() ([]UnitClass, error) {
	return parseStorefrontJSONArray[UnitClass](C.stateset_uom_list_classes(api.commerce.handle))
}

func (api *UnitsOfMeasureAPI) DeleteClass(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_uom_delete_class(api.commerce.handle, cID))
}

func (api *UnitsOfMeasureAPI) CreateUOM(input CreateUnitOfMeasureInput) (*UnitOfMeasure, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[UnitOfMeasure](C.stateset_uom_create_uom(api.commerce.handle, cJSON))
}

func (api *UnitsOfMeasureAPI) ListUOMs(filter *UnitOfMeasureFilter) ([]UnitOfMeasure, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[UnitOfMeasure](C.stateset_uom_list_uoms(api.commerce.handle, cJSON))
}

func (api *UnitsOfMeasureAPI) SetBaseUOM(id string) (*UnitOfMeasure, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[UnitOfMeasure](C.stateset_uom_set_base_uom(api.commerce.handle, cID))
}

func (api *UnitsOfMeasureAPI) DeleteUOM(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_uom_delete_uom(api.commerce.handle, cID))
}

func (api *UnitsOfMeasureAPI) CreateRule(input CreateUnitConversionRuleInput) (*UnitConversionRule, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[UnitConversionRule](C.stateset_uom_create_rule(api.commerce.handle, cJSON))
}

func (api *UnitsOfMeasureAPI) ListRules() ([]UnitConversionRule, error) {
	return parseStorefrontJSONArray[UnitConversionRule](C.stateset_uom_list_rules(api.commerce.handle))
}

func (api *UnitsOfMeasureAPI) DeleteRule(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_uom_delete_rule(api.commerce.handle, cID))
}
