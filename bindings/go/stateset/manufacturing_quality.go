package stateset

/*
#include <stdlib.h>

typedef void* StateSetHandle;

// BOM v2 API
extern char* stateset_bom_v2_create(StateSetHandle handle, const char* input_json);
extern char* stateset_bom_v2_get_by_number(StateSetHandle handle, const char* bom_number);
extern char* stateset_bom_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_bom_v2_list(StateSetHandle handle, const char* filter_json);
extern int stateset_bom_v2_delete(StateSetHandle handle, const char* id);
extern char* stateset_bom_v2_update_component(StateSetHandle handle, const char* component_id, const char* input_json);
extern int stateset_bom_v2_remove_component(StateSetHandle handle, const char* component_id);
extern char* stateset_bom_v2_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_bom_v2_for_product(StateSetHandle handle, const char* product_id);

// Production Batches API
extern int stateset_batch_is_supported(StateSetHandle handle);
extern char* stateset_batch_create(StateSetHandle handle, const char* input_json);
extern char* stateset_batch_get(StateSetHandle handle, const char* id);
extern char* stateset_batch_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_batch_list(StateSetHandle handle, const char* filter_json);
extern int stateset_batch_delete(StateSetHandle handle, const char* id);
extern char* stateset_batch_add_work_orders(StateSetHandle handle, const char* id, const char* work_order_ids_json);
extern char* stateset_batch_remove_work_order(StateSetHandle handle, const char* id, const char* work_order_id);

// Work Orders v2 API
extern char* stateset_wo_v2_create(StateSetHandle handle, const char* input_json);
extern char* stateset_wo_v2_get_by_number(StateSetHandle handle, const char* work_order_number);
extern char* stateset_wo_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_wo_v2_list(StateSetHandle handle, const char* filter_json);
extern int stateset_wo_v2_delete(StateSetHandle handle, const char* id);
extern char* stateset_wo_v2_hold(StateSetHandle handle, const char* id);
extern char* stateset_wo_v2_resume(StateSetHandle handle, const char* id);
extern char* stateset_wo_v2_add_task(StateSetHandle handle, const char* work_order_id, const char* task_json);
extern char* stateset_wo_v2_update_task(StateSetHandle handle, const char* task_id, const char* task_json);
extern int stateset_wo_v2_remove_task(StateSetHandle handle, const char* task_id);
extern char* stateset_wo_v2_get_tasks(StateSetHandle handle, const char* work_order_id);
extern char* stateset_wo_v2_start_task(StateSetHandle handle, const char* task_id);
extern char* stateset_wo_v2_complete_task(StateSetHandle handle, const char* task_id, const char* actual_hours);
extern char* stateset_wo_v2_add_material(StateSetHandle handle, const char* work_order_id, const char* material_json);
extern char* stateset_wo_v2_consume_material(StateSetHandle handle, const char* material_id, const char* quantity);
extern char* stateset_wo_v2_get_materials(StateSetHandle handle, const char* work_order_id);
extern char* stateset_wo_v2_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_wo_v2_for_product(StateSetHandle handle, const char* product_id);
extern char* stateset_wo_v2_for_bom(StateSetHandle handle, const char* bom_id);

// Quality Control API
extern char* stateset_qc_create_inspection(StateSetHandle handle, const char* input_json);
extern char* stateset_qc_get_inspection(StateSetHandle handle, const char* id);
extern char* stateset_qc_get_inspection_by_number(StateSetHandle handle, const char* number);
extern char* stateset_qc_list_inspections(StateSetHandle handle, const char* filter_json);
extern char* stateset_qc_update_inspection(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_qc_start_inspection(StateSetHandle handle, const char* id);
extern char* stateset_qc_record_inspection_result(StateSetHandle handle, const char* input_json);
extern char* stateset_qc_get_inspection_items(StateSetHandle handle, const char* inspection_id);
extern char* stateset_qc_complete_inspection(StateSetHandle handle, const char* id);
extern int stateset_qc_delete_inspection(StateSetHandle handle, const char* id);
extern char* stateset_qc_count_inspections(StateSetHandle handle, const char* filter_json);
extern char* stateset_qc_create_ncr(StateSetHandle handle, const char* input_json);
extern char* stateset_qc_get_ncr(StateSetHandle handle, const char* id);
extern char* stateset_qc_get_ncr_by_number(StateSetHandle handle, const char* number);
extern char* stateset_qc_list_ncrs(StateSetHandle handle, const char* filter_json);
extern char* stateset_qc_update_ncr(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_qc_close_ncr(StateSetHandle handle, const char* id);
extern char* stateset_qc_cancel_ncr(StateSetHandle handle, const char* id);
extern char* stateset_qc_count_ncrs(StateSetHandle handle, const char* filter_json);
extern char* stateset_qc_create_hold(StateSetHandle handle, const char* input_json);
extern char* stateset_qc_get_hold(StateSetHandle handle, const char* id);
extern char* stateset_qc_list_holds(StateSetHandle handle, const char* filter_json);
extern char* stateset_qc_release_hold(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_qc_get_active_holds_for_sku(StateSetHandle handle, const char* sku);
extern char* stateset_qc_get_active_holds_for_lot(StateSetHandle handle, const char* lot_number);
extern char* stateset_qc_count_active_holds(StateSetHandle handle);
extern char* stateset_qc_create_defect_code(StateSetHandle handle, const char* input_json);
extern char* stateset_qc_get_defect_code(StateSetHandle handle, const char* code);
extern char* stateset_qc_list_defect_codes(StateSetHandle handle, const char* category);
extern int stateset_qc_deactivate_defect_code(StateSetHandle handle, const char* id);
extern char* stateset_qc_get_pending_inspections(StateSetHandle handle);
extern char* stateset_qc_get_open_ncrs(StateSetHandle handle);
extern char* stateset_qc_get_active_holds(StateSetHandle handle);

// Backorder Management API
extern char* stateset_bo_create(StateSetHandle handle, const char* input_json);
extern char* stateset_bo_get(StateSetHandle handle, const char* id);
extern char* stateset_bo_get_by_number(StateSetHandle handle, const char* number);
extern char* stateset_bo_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_bo_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_bo_cancel(StateSetHandle handle, const char* id);
extern char* stateset_bo_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_bo_for_customer(StateSetHandle handle, const char* customer_id);
extern char* stateset_bo_for_sku(StateSetHandle handle, const char* sku);
extern char* stateset_bo_fulfill(StateSetHandle handle, const char* input_json);
extern char* stateset_bo_get_fulfillment_history(StateSetHandle handle, const char* backorder_id);
extern char* stateset_bo_allocate(StateSetHandle handle, const char* input_json);
extern char* stateset_bo_get_allocations(StateSetHandle handle, const char* backorder_id);
extern char* stateset_bo_release_allocation(StateSetHandle handle, const char* allocation_id);
extern char* stateset_bo_confirm_allocation(StateSetHandle handle, const char* allocation_id);
extern char* stateset_bo_expire_allocations(StateSetHandle handle);
extern char* stateset_bo_auto_allocate(StateSetHandle handle, const char* sku);
extern char* stateset_bo_get_summary(StateSetHandle handle);
extern char* stateset_bo_get_sku_summary(StateSetHandle handle, const char* sku);
extern char* stateset_bo_get_overdue(StateSetHandle handle);
extern char* stateset_bo_count_pending(StateSetHandle handle);

// Warranties v2 API
extern char* stateset_warranty_v2_create(StateSetHandle handle, const char* input_json);
extern char* stateset_warranty_v2_get_by_number(StateSetHandle handle, const char* warranty_number);
extern char* stateset_warranty_v2_get_by_serial(StateSetHandle handle, const char* serial_number);
extern char* stateset_warranty_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_warranty_v2_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_warranty_v2_for_customer(StateSetHandle handle, const char* customer_id);
extern char* stateset_warranty_v2_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_warranty_v2_expire(StateSetHandle handle, const char* id);
extern char* stateset_warranty_v2_void(StateSetHandle handle, const char* id);
extern char* stateset_warranty_v2_transfer(StateSetHandle handle, const char* id, const char* new_customer_id);
extern int stateset_warranty_v2_is_valid(StateSetHandle handle, const char* id);
extern char* stateset_warranty_v2_create_claim(StateSetHandle handle, const char* input_json);
extern char* stateset_warranty_v2_get_claim(StateSetHandle handle, const char* id);
extern char* stateset_warranty_v2_get_claim_by_number(StateSetHandle handle, const char* claim_number);
extern char* stateset_warranty_v2_update_claim(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_warranty_v2_get_claims(StateSetHandle handle, const char* warranty_id);
extern char* stateset_warranty_v2_list_claims(StateSetHandle handle, const char* filter_json);
extern char* stateset_warranty_v2_cancel_claim(StateSetHandle handle, const char* id);
extern char* stateset_warranty_v2_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_warranty_v2_count_claims(StateSetHandle handle, const char* filter_json);

// Lots & Traceability API
extern char* stateset_lots_create(StateSetHandle handle, const char* input_json);
extern char* stateset_lots_get(StateSetHandle handle, const char* id);
extern char* stateset_lots_get_by_number(StateSetHandle handle, const char* lot_number);
extern char* stateset_lots_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_lots_update(StateSetHandle handle, const char* id, const char* input_json);
extern int stateset_lots_delete(StateSetHandle handle, const char* id);
extern char* stateset_lots_quarantine(StateSetHandle handle, const char* id, const char* reason);
extern char* stateset_lots_release_quarantine(StateSetHandle handle, const char* id);
extern char* stateset_lots_adjust(StateSetHandle handle, const char* input_json);
extern char* stateset_lots_consume(StateSetHandle handle, const char* input_json);
extern char* stateset_lots_reserve(StateSetHandle handle, const char* input_json);
extern int stateset_lots_release_reservation(StateSetHandle handle, const char* reservation_id);
extern char* stateset_lots_confirm_reservation(StateSetHandle handle, const char* reservation_id);
extern char* stateset_lots_transfer(StateSetHandle handle, const char* input_json);
extern char* stateset_lots_split(StateSetHandle handle, const char* input_json);
extern char* stateset_lots_merge(StateSetHandle handle, const char* input_json);
extern char* stateset_lots_add_certificate(StateSetHandle handle, const char* input_json);
extern char* stateset_lots_get_certificates(StateSetHandle handle, const char* lot_id);
extern int stateset_lots_delete_certificate(StateSetHandle handle, const char* certificate_id);
extern char* stateset_lots_get_locations(StateSetHandle handle, const char* lot_id);
extern char* stateset_lots_get_quantity_at_location(StateSetHandle handle, const char* lot_id, int location_id);
extern char* stateset_lots_get_parents(StateSetHandle handle, const char* lot_id);
extern char* stateset_lots_get_children(StateSetHandle handle, const char* lot_id);
extern char* stateset_lots_get_transactions(StateSetHandle handle, const char* lot_id, int limit);
extern char* stateset_lots_trace(StateSetHandle handle, const char* lot_id);
extern char* stateset_lots_get_expiring_lots(StateSetHandle handle, int days);
extern char* stateset_lots_get_expired_lots(StateSetHandle handle);
extern char* stateset_lots_expire_lots(StateSetHandle handle);
extern char* stateset_lots_release_expired_reservations(StateSetHandle handle, const char* now_rfc3339);
extern char* stateset_lots_get_available_lots_for_sku(StateSetHandle handle, const char* sku);
extern char* stateset_lots_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_lots_create_batch(StateSetHandle handle, const char* inputs_json);
extern char* stateset_lots_get_batch(StateSetHandle handle, const char* ids_json);
extern char* stateset_lots_get_active_lots(StateSetHandle handle, const char* sku);
extern char* stateset_lots_get_quarantined(StateSetHandle handle);

// Serial Numbers API
extern char* stateset_serials_create(StateSetHandle handle, const char* input_json);
extern char* stateset_serials_create_bulk(StateSetHandle handle, const char* input_json);
extern char* stateset_serials_get(StateSetHandle handle, const char* id);
extern char* stateset_serials_get_by_serial(StateSetHandle handle, const char* serial);
extern char* stateset_serials_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_serials_update(StateSetHandle handle, const char* id, const char* input_json);
extern int stateset_serials_delete(StateSetHandle handle, const char* id);
extern char* stateset_serials_change_status(StateSetHandle handle, const char* input_json);
extern char* stateset_serials_mark_sold(StateSetHandle handle, const char* id, const char* customer_id, const char* order_id);
extern char* stateset_serials_mark_shipped(StateSetHandle handle, const char* id, const char* shipment_id);
extern char* stateset_serials_mark_returned(StateSetHandle handle, const char* id, const char* return_id);
extern char* stateset_serials_activate(StateSetHandle handle, const char* id);
extern char* stateset_serials_quarantine(StateSetHandle handle, const char* id, const char* reason);
extern char* stateset_serials_release_quarantine(StateSetHandle handle, const char* id);
extern char* stateset_serials_quarantine_for_lot(StateSetHandle handle, const char* lot_id, const char* reason);
extern char* stateset_serials_release_quarantine_for_lot(StateSetHandle handle, const char* lot_id);
extern char* stateset_serials_scrap(StateSetHandle handle, const char* id, const char* reason);
extern char* stateset_serials_reserve(StateSetHandle handle, const char* input_json);
extern int stateset_serials_release_reservation(StateSetHandle handle, const char* reservation_id);
extern int stateset_serials_confirm_reservation(StateSetHandle handle, const char* reservation_id);
extern char* stateset_serials_get_reservation(StateSetHandle handle, const char* reservation_id);
extern char* stateset_serials_release_expired_reservations(StateSetHandle handle, const char* now_rfc3339);
extern char* stateset_serials_move_serial(StateSetHandle handle, const char* input_json);
extern char* stateset_serials_transfer_ownership(StateSetHandle handle, const char* input_json);
extern char* stateset_serials_get_history(StateSetHandle handle, const char* serial_id, const char* filter_json);
extern char* stateset_serials_lookup(StateSetHandle handle, const char* serial);
extern char* stateset_serials_validate(StateSetHandle handle, const char* serial);
extern char* stateset_serials_get_available(StateSetHandle handle, const char* sku, int limit);
extern char* stateset_serials_get_for_lot(StateSetHandle handle, const char* lot_id);
extern char* stateset_serials_get_for_customer(StateSetHandle handle, const char* customer_id);
extern char* stateset_serials_count(StateSetHandle handle, const char* filter_json);
extern char* stateset_serials_create_batch(StateSetHandle handle, const char* inputs_json);
extern char* stateset_serials_get_batch(StateSetHandle handle, const char* ids_json);
extern char* stateset_serials_get_batch_by_serial(StateSetHandle handle, const char* serials_json);
extern int stateset_serials_is_available(StateSetHandle handle, const char* serial);
extern int stateset_serials_can_ship(StateSetHandle handle, const char* serial);

// Cost Accounting API
extern char* stateset_costing_transaction_cogs(StateSetHandle handle, const char* from_date, const char* to_date);
extern char* stateset_costing_close_books_check(StateSetHandle handle);
extern char* stateset_costing_get_item_cost(StateSetHandle handle, const char* sku);
extern char* stateset_costing_set_item_cost(StateSetHandle handle, const char* input_json);
extern char* stateset_costing_list_item_costs(StateSetHandle handle, const char* filter_json);
extern char* stateset_costing_update_average_cost(StateSetHandle handle, const char* sku, const char* quantity, const char* unit_cost);
extern char* stateset_costing_update_last_cost(StateSetHandle handle, const char* sku, const char* unit_cost);
extern char* stateset_costing_create_cost_layer(StateSetHandle handle, const char* input_json);
extern char* stateset_costing_get_cost_layer(StateSetHandle handle, const char* id);
extern char* stateset_costing_list_cost_layers(StateSetHandle handle, const char* filter_json);
extern char* stateset_costing_issue_fifo(StateSetHandle handle, const char* input_json);
extern char* stateset_costing_issue_lifo(StateSetHandle handle, const char* input_json);
extern char* stateset_costing_get_layers_remaining(StateSetHandle handle, const char* sku);
extern char* stateset_costing_record_cost_transaction(StateSetHandle handle, const char* input_json);
extern char* stateset_costing_list_cost_transactions(StateSetHandle handle, const char* filter_json);
extern char* stateset_costing_record_variance(StateSetHandle handle, const char* input_json);
extern char* stateset_costing_list_variances(StateSetHandle handle, const char* filter_json);
extern char* stateset_costing_get_variance_summary(StateSetHandle handle, const char* from_rfc3339, const char* to_rfc3339);
extern char* stateset_costing_create_adjustment(StateSetHandle handle, const char* input_json);
extern char* stateset_costing_get_adjustment(StateSetHandle handle, const char* id);
extern char* stateset_costing_list_adjustments(StateSetHandle handle, const char* filter_json);
extern char* stateset_costing_approve_adjustment(StateSetHandle handle, const char* id, const char* approved_by);
extern char* stateset_costing_apply_adjustment(StateSetHandle handle, const char* id);
extern char* stateset_costing_reject_adjustment(StateSetHandle handle, const char* id);
extern char* stateset_costing_calculate_rollup(StateSetHandle handle, const char* sku, const char* bom_id);
extern char* stateset_costing_get_rollup(StateSetHandle handle, const char* sku);
extern char* stateset_costing_get_inventory_valuation(StateSetHandle handle, const char* cost_method);
extern char* stateset_costing_get_sku_cost_summary(StateSetHandle handle, const char* sku);
extern char* stateset_costing_get_total_inventory_value(StateSetHandle handle);
*/
import "C"

import "unsafe"

// =============================================================================
// BOM v2 Models & Methods
// =============================================================================

// CreateBomComponentInput defines a component line to add to or update on a BOM.
type CreateBomComponentInput struct {
	ComponentProductID *string `json:"component_product_id,omitempty"`
	ComponentSKU       *string `json:"component_sku,omitempty"`
	Name               string  `json:"name"`
	Quantity           string  `json:"quantity"`
	UnitOfMeasure      *string `json:"unit_of_measure,omitempty"`
	Position           *string `json:"position,omitempty"`
	Notes              *string `json:"notes,omitempty"`
}

// CreateBomInput defines exact-decimal inputs for creating a Bill of Materials.
type CreateBomInput struct {
	ProductID   string                    `json:"product_id"`
	Name        string                    `json:"name"`
	Description *string                   `json:"description,omitempty"`
	Revision    *string                   `json:"revision,omitempty"`
	Components  []CreateBomComponentInput `json:"components,omitempty"`
	CreatedBy   *string                   `json:"created_by,omitempty"`
}

// UpdateBomInput defines partial updates for an existing Bill of Materials.
type UpdateBomInput struct {
	Name        *string `json:"name,omitempty"`
	Description *string `json:"description,omitempty"`
	Revision    *string `json:"revision,omitempty"`
	Status      *string `json:"status,omitempty"`
	UpdatedBy   *string `json:"updated_by,omitempty"`
}

// BomFilter filters Bill of Materials listings and counts.
type BomFilter struct {
	ProductID *string `json:"product_id,omitempty"`
	Status    *string `json:"status,omitempty"`
	Search    *string `json:"search,omitempty"`
	Limit     *uint32 `json:"limit,omitempty"`
	Offset    *uint32 `json:"offset,omitempty"`
}

// CreateDetailed creates a BOM with full revision, component, and exact-decimal metadata.
func (api *BOMAPI) CreateDetailed(input CreateBomInput) (*BillOfMaterials, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BillOfMaterials](C.stateset_bom_v2_create(api.commerce.handle, cJSON))
}

// GetByNumber retrieves a BOM by its BOM number.
func (api *BOMAPI) GetByNumber(bomNumber string) (*BillOfMaterials, error) {
	cNum := C.CString(bomNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[BillOfMaterials](C.stateset_bom_v2_get_by_number(api.commerce.handle, cNum))
}

// Update updates a BOM by ID.
func (api *BOMAPI) Update(id string, input UpdateBomInput) (*BillOfMaterials, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BillOfMaterials](C.stateset_bom_v2_update(api.commerce.handle, cID, cJSON))
}

// ListFiltered lists BOMs matching the optional filter.
func (api *BOMAPI) ListFiltered(filter *BomFilter) ([]BillOfMaterials, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[BillOfMaterials](C.stateset_bom_v2_list(api.commerce.handle, cJSON))
}

// Delete marks a BOM as obsolete / deletes it.
func (api *BOMAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_bom_v2_delete(api.commerce.handle, cID))
}

// UpdateComponent updates an existing BOM component by component ID.
func (api *BOMAPI) UpdateComponent(componentID string, component CreateBomComponentInput) (*BOMComponent, error) {
	payload, err := marshalCoreV2JSON(component)
	if err != nil {
		return nil, err
	}
	cCompID := C.CString(componentID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cCompID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BOMComponent](C.stateset_bom_v2_update_component(api.commerce.handle, cCompID, cJSON))
}

// RemoveComponent removes a component from its BOM by component ID.
func (api *BOMAPI) RemoveComponent(componentID string) error {
	cCompID := C.CString(componentID)
	defer C.free(unsafe.Pointer(cCompID))
	return parseCoreV2Unit(C.stateset_bom_v2_remove_component(api.commerce.handle, cCompID))
}

// Count counts BOMs matching the optional filter.
func (api *BOMAPI) Count(filter *BomFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_bom_v2_count(api.commerce.handle, cJSON))
}

// ForProduct lists all BOMs defined for a specific product ID.
func (api *BOMAPI) ForProduct(productID string) ([]BillOfMaterials, error) {
	cProdID := C.CString(productID)
	defer C.free(unsafe.Pointer(cProdID))
	return parseStorefrontJSONArray[BillOfMaterials](C.stateset_bom_v2_for_product(api.commerce.handle, cProdID))
}

// =============================================================================
// Production Batches Models & API
// =============================================================================

// ProductionBatch groups manufacturing work orders for coordinated scheduling.
type ProductionBatch struct {
	ID             string   `json:"id"`
	Name           string   `json:"name"`
	Status         string   `json:"status"`
	VendorID       *string  `json:"vendor_id,omitempty"`
	WorkOrderIDs   []string `json:"work_order_ids"`
	Notes          *string  `json:"notes,omitempty"`
	ScheduledStart *string  `json:"scheduled_start,omitempty"`
	ScheduledEnd   *string  `json:"scheduled_end,omitempty"`
	CreatedAt      string   `json:"created_at"`
	UpdatedAt      string   `json:"updated_at"`
}

// CreateProductionBatchInput defines inputs for creating a production batch.
type CreateProductionBatchInput struct {
	Name           string   `json:"name"`
	VendorID       *string  `json:"vendor_id,omitempty"`
	WorkOrderIDs   []string `json:"work_order_ids,omitempty"`
	Notes          *string  `json:"notes,omitempty"`
	ScheduledStart *string  `json:"scheduled_start,omitempty"`
	ScheduledEnd   *string  `json:"scheduled_end,omitempty"`
}

// UpdateProductionBatchInput defines partial updates for a production batch.
type UpdateProductionBatchInput struct {
	Name           *string `json:"name,omitempty"`
	VendorID       *string `json:"vendor_id,omitempty"`
	Status         *string `json:"status,omitempty"`
	Notes          *string `json:"notes,omitempty"`
	ScheduledStart *string `json:"scheduled_start,omitempty"`
	ScheduledEnd   *string `json:"scheduled_end,omitempty"`
}

// ProductionBatchFilter filters production batch listings.
type ProductionBatchFilter struct {
	Status   *string `json:"status,omitempty"`
	VendorID *string `json:"vendor_id,omitempty"`
	Limit    *uint32 `json:"limit,omitempty"`
	Offset   *uint32 `json:"offset,omitempty"`
}

// ProductionBatchesAPI provides manufacturing production batch operations.
type ProductionBatchesAPI struct {
	commerce *Commerce
}

// IsSupported reports whether the active database backend supports production batches.
func (api *ProductionBatchesAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_batch_is_supported(api.commerce.handle))
}

// Create creates a new production batch.
func (api *ProductionBatchesAPI) Create(input CreateProductionBatchInput) (*ProductionBatch, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ProductionBatch](C.stateset_batch_create(api.commerce.handle, cJSON))
}

// Get retrieves a production batch by ID.
func (api *ProductionBatchesAPI) Get(id string) (*ProductionBatch, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ProductionBatch](C.stateset_batch_get(api.commerce.handle, cID))
}

// Update updates a production batch by ID.
func (api *ProductionBatchesAPI) Update(id string, input UpdateProductionBatchInput) (*ProductionBatch, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ProductionBatch](C.stateset_batch_update(api.commerce.handle, cID, cJSON))
}

// List lists production batches matching the optional filter.
func (api *ProductionBatchesAPI) List(filter *ProductionBatchFilter) ([]ProductionBatch, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[ProductionBatch](C.stateset_batch_list(api.commerce.handle, cJSON))
}

// Delete deletes a production batch by ID.
func (api *ProductionBatchesAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_batch_delete(api.commerce.handle, cID))
}

// AddWorkOrders links one or more work orders to a production batch.
func (api *ProductionBatchesAPI) AddWorkOrders(id string, workOrderIDs []string) (*ProductionBatch, error) {
	payload, err := marshalCoreV2JSON(workOrderIDs)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ProductionBatch](C.stateset_batch_add_work_orders(api.commerce.handle, cID, cJSON))
}

// RemoveWorkOrder unlinks a work order from a production batch.
func (api *ProductionBatchesAPI) RemoveWorkOrder(id, workOrderID string) (*ProductionBatch, error) {
	cID := C.CString(id)
	cWOID := C.CString(workOrderID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cWOID))
	return parseStorefrontJSON[ProductionBatch](C.stateset_batch_remove_work_order(api.commerce.handle, cID, cWOID))
}

// =============================================================================
// Work Orders v2 Models & Methods
// =============================================================================

// WorkOrderStock specifies explicit physical stock locations and output SKU for a work order.
type WorkOrderStock struct {
	SourceLocationID int32  `json:"source_location_id"`
	OutputLocationID int32  `json:"output_location_id"`
	OutputSKU        string `json:"output_sku"`
}

// CreateWorkOrderTaskInput defines a manufacturing task step to create on a work order.
type CreateWorkOrderTaskInput struct {
	Sequence       *int32  `json:"sequence,omitempty"`
	TaskName       string  `json:"task_name"`
	EstimatedHours *string `json:"estimated_hours,omitempty"`
	AssignedTo     *string `json:"assigned_to,omitempty"`
	Notes          *string `json:"notes,omitempty"`
}

// CreateWorkOrderInput defines exact-decimal inputs for creating a manufacturing work order.
type CreateWorkOrderInput struct {
	Stock           *WorkOrderStock            `json:"stock,omitempty"`
	ProductID       string                     `json:"product_id"`
	BOMID           *string                    `json:"bom_id,omitempty"`
	WorkCenterID    *string                    `json:"work_center_id,omitempty"`
	AssignedTo      *string                    `json:"assigned_to,omitempty"`
	Priority        *string                    `json:"priority,omitempty"`
	QuantityToBuild string                     `json:"quantity_to_build"`
	ScheduledStart  *string                    `json:"scheduled_start,omitempty"`
	ScheduledEnd    *string                    `json:"scheduled_end,omitempty"`
	Notes           *string                    `json:"notes,omitempty"`
	Tasks           []CreateWorkOrderTaskInput `json:"tasks,omitempty"`
}

// UpdateWorkOrderInput defines partial updates for an existing work order.
type UpdateWorkOrderInput struct {
	Stock             *WorkOrderStock `json:"stock,omitempty"`
	WorkCenterID      *string         `json:"work_center_id,omitempty"`
	AssignedTo        *string         `json:"assigned_to,omitempty"`
	Status            *string         `json:"status,omitempty"`
	Priority          *string         `json:"priority,omitempty"`
	QuantityToBuild   *string         `json:"quantity_to_build,omitempty"`
	QuantityCompleted *string         `json:"quantity_completed,omitempty"`
	ScheduledStart    *string         `json:"scheduled_start,omitempty"`
	ScheduledEnd      *string         `json:"scheduled_end,omitempty"`
	ActualStart       *string         `json:"actual_start,omitempty"`
	ActualEnd         *string         `json:"actual_end,omitempty"`
	Notes             *string         `json:"notes,omitempty"`
}

// UpdateWorkOrderTaskInput defines partial updates for a work order task.
type UpdateWorkOrderTaskInput struct {
	Sequence       *int32  `json:"sequence,omitempty"`
	TaskName       *string `json:"task_name,omitempty"`
	Status         *string `json:"status,omitempty"`
	EstimatedHours *string `json:"estimated_hours,omitempty"`
	ActualHours    *string `json:"actual_hours,omitempty"`
	AssignedTo     *string `json:"assigned_to,omitempty"`
	StartedAt      *string `json:"started_at,omitempty"`
	CompletedAt    *string `json:"completed_at,omitempty"`
	Notes          *string `json:"notes,omitempty"`
}

// WorkOrderFilter filters work order listings and counts.
type WorkOrderFilter struct {
	ProductID    *string    `json:"product_id,omitempty"`
	BOMID        *string    `json:"bom_id,omitempty"`
	Status       *string    `json:"status,omitempty"`
	Priority     *string    `json:"priority,omitempty"`
	AssignedTo   *string    `json:"assigned_to,omitempty"`
	WorkCenterID *string    `json:"work_center_id,omitempty"`
	OverdueOnly  *bool      `json:"overdue_only,omitempty"`
	Limit        *uint32    `json:"limit,omitempty"`
	Offset       *uint32    `json:"offset,omitempty"`
	AfterCursor  *[2]string `json:"after_cursor,omitempty"`
}

// AddWorkOrderMaterialInput defines material reservation inputs for a work order.
type AddWorkOrderMaterialInput struct {
	ComponentID   *string `json:"component_id,omitempty"`
	ComponentSKU  string  `json:"component_sku"`
	ComponentName string  `json:"component_name"`
	Quantity      string  `json:"quantity"`
}

// CreateDetailed creates a work order with exact-decimal quantity, stock routing, and optional tasks.
func (api *WorkOrdersAPI) CreateDetailed(input CreateWorkOrderInput) (*WorkOrder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WorkOrder](C.stateset_wo_v2_create(api.commerce.handle, cJSON))
}

// GetByNumber retrieves a work order by its work order number.
func (api *WorkOrdersAPI) GetByNumber(workOrderNumber string) (*WorkOrder, error) {
	cNum := C.CString(workOrderNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[WorkOrder](C.stateset_wo_v2_get_by_number(api.commerce.handle, cNum))
}

// Update updates a work order by ID.
func (api *WorkOrdersAPI) Update(id string, input UpdateWorkOrderInput) (*WorkOrder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WorkOrder](C.stateset_wo_v2_update(api.commerce.handle, cID, cJSON))
}

// ListFiltered lists work orders matching the optional filter.
func (api *WorkOrdersAPI) ListFiltered(filter *WorkOrderFilter) ([]WorkOrder, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[WorkOrder](C.stateset_wo_v2_list(api.commerce.handle, cJSON))
}

// Delete deletes (or cancels if not started) a work order by ID.
func (api *WorkOrdersAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_wo_v2_delete(api.commerce.handle, cID))
}

// Hold places an in-progress work order on hold.
func (api *WorkOrdersAPI) Hold(id string) (*WorkOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[WorkOrder](C.stateset_wo_v2_hold(api.commerce.handle, cID))
}

// Resume resumes a held work order.
func (api *WorkOrdersAPI) Resume(id string) (*WorkOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[WorkOrder](C.stateset_wo_v2_resume(api.commerce.handle, cID))
}

// AddTask adds a task step to a work order.
func (api *WorkOrdersAPI) AddTask(workOrderID string, task CreateWorkOrderTaskInput) (*WorkOrderTask, error) {
	payload, err := marshalCoreV2JSON(task)
	if err != nil {
		return nil, err
	}
	cWOID := C.CString(workOrderID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cWOID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WorkOrderTask](C.stateset_wo_v2_add_task(api.commerce.handle, cWOID, cJSON))
}

// UpdateTask updates a work order task by task ID.
func (api *WorkOrdersAPI) UpdateTask(taskID string, task UpdateWorkOrderTaskInput) (*WorkOrderTask, error) {
	payload, err := marshalCoreV2JSON(task)
	if err != nil {
		return nil, err
	}
	cTaskID := C.CString(taskID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cTaskID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WorkOrderTask](C.stateset_wo_v2_update_task(api.commerce.handle, cTaskID, cJSON))
}

// RemoveTask removes a task from a work order by task ID.
func (api *WorkOrdersAPI) RemoveTask(taskID string) error {
	cTaskID := C.CString(taskID)
	defer C.free(unsafe.Pointer(cTaskID))
	return parseCoreV2Unit(C.stateset_wo_v2_remove_task(api.commerce.handle, cTaskID))
}

// GetTasks returns all tasks belonging to a work order.
func (api *WorkOrdersAPI) GetTasks(workOrderID string) ([]WorkOrderTask, error) {
	cWOID := C.CString(workOrderID)
	defer C.free(unsafe.Pointer(cWOID))
	return parseStorefrontJSONArray[WorkOrderTask](C.stateset_wo_v2_get_tasks(api.commerce.handle, cWOID))
}

// StartTask starts a pending work order task.
func (api *WorkOrdersAPI) StartTask(taskID string) (*WorkOrderTask, error) {
	cTaskID := C.CString(taskID)
	defer C.free(unsafe.Pointer(cTaskID))
	return parseStorefrontJSON[WorkOrderTask](C.stateset_wo_v2_start_task(api.commerce.handle, cTaskID))
}

// CompleteTask completes an in-progress work order task with optional exact-decimal actual hours.
func (api *WorkOrdersAPI) CompleteTask(taskID string, actualHours *string) (*WorkOrderTask, error) {
	cTaskID := C.CString(taskID)
	defer C.free(unsafe.Pointer(cTaskID))
	hours := ""
	if actualHours != nil {
		hours = *actualHours
	}
	cHours := C.CString(hours)
	defer C.free(unsafe.Pointer(cHours))
	return parseStorefrontJSON[WorkOrderTask](C.stateset_wo_v2_complete_task(api.commerce.handle, cTaskID, cHours))
}

// AddMaterial adds a material requirement to a work order.
func (api *WorkOrdersAPI) AddMaterial(workOrderID string, material AddWorkOrderMaterialInput) (*WorkOrderMaterial, error) {
	payload, err := marshalCoreV2JSON(material)
	if err != nil {
		return nil, err
	}
	cWOID := C.CString(workOrderID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cWOID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WorkOrderMaterial](C.stateset_wo_v2_add_material(api.commerce.handle, cWOID, cJSON))
}

// ConsumeMaterial records exact-decimal consumption of material for a work order.
func (api *WorkOrdersAPI) ConsumeMaterial(materialID, quantity string) (*WorkOrderMaterial, error) {
	cMatID := C.CString(materialID)
	cQty := C.CString(quantity)
	defer C.free(unsafe.Pointer(cMatID))
	defer C.free(unsafe.Pointer(cQty))
	return parseStorefrontJSON[WorkOrderMaterial](C.stateset_wo_v2_consume_material(api.commerce.handle, cMatID, cQty))
}

// GetMaterials lists all materials tracked on a work order.
func (api *WorkOrdersAPI) GetMaterials(workOrderID string) ([]WorkOrderMaterial, error) {
	cWOID := C.CString(workOrderID)
	defer C.free(unsafe.Pointer(cWOID))
	return parseStorefrontJSONArray[WorkOrderMaterial](C.stateset_wo_v2_get_materials(api.commerce.handle, cWOID))
}

// Count counts work orders matching the optional filter.
func (api *WorkOrdersAPI) Count(filter *WorkOrderFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_wo_v2_count(api.commerce.handle, cJSON))
}

// ForProduct lists all work orders building a specific product ID.
func (api *WorkOrdersAPI) ForProduct(productID string) ([]WorkOrder, error) {
	cProdID := C.CString(productID)
	defer C.free(unsafe.Pointer(cProdID))
	return parseStorefrontJSONArray[WorkOrder](C.stateset_wo_v2_for_product(api.commerce.handle, cProdID))
}

// ForBOM lists all work orders linked to a specific BOM ID.
func (api *WorkOrdersAPI) ForBOM(bomID string) ([]WorkOrder, error) {
	cBOMID := C.CString(bomID)
	defer C.free(unsafe.Pointer(cBOMID))
	return parseStorefrontJSONArray[WorkOrder](C.stateset_wo_v2_for_bom(api.commerce.handle, cBOMID))
}

// =============================================================================
// Quality Control Models & API
// =============================================================================

// Inspection represents a quality inspection record.
type Inspection struct {
	ID               string           `json:"id"`
	InspectionNumber string           `json:"inspection_number"`
	InspectionType   string           `json:"inspection_type"`
	ReferenceType    string           `json:"reference_type"`
	ReferenceID      string           `json:"reference_id"`
	Status           string           `json:"status"`
	InspectorID      *string          `json:"inspector_id,omitempty"`
	ScheduledAt      *string          `json:"scheduled_at,omitempty"`
	StartedAt        *string          `json:"started_at,omitempty"`
	CompletedAt      *string          `json:"completed_at,omitempty"`
	Notes            *string          `json:"notes,omitempty"`
	Items            []InspectionItem `json:"items"`
	CreatedAt        string           `json:"created_at"`
	UpdatedAt        string           `json:"updated_at"`
}

// InspectionItem represents one SKU/lot/serial line item within a quality inspection.
type InspectionItem struct {
	ID                string   `json:"id"`
	InspectionID      string   `json:"inspection_id"`
	SKU               string   `json:"sku"`
	LotNumber         *string  `json:"lot_number,omitempty"`
	SerialNumber      *string  `json:"serial_number,omitempty"`
	QuantityInspected string   `json:"quantity_inspected"`
	QuantityPassed    string   `json:"quantity_passed"`
	QuantityFailed    string   `json:"quantity_failed"`
	DefectCodes       []string `json:"defect_codes"`
	Measurements      any      `json:"measurements,omitempty"`
	Result            string   `json:"result"`
	Notes             *string  `json:"notes,omitempty"`
	CreatedAt         string   `json:"created_at"`
}

// CreateInspectionItemInput defines a line item to inspect.
type CreateInspectionItemInput struct {
	SKU               string  `json:"sku"`
	LotNumber         *string `json:"lot_number,omitempty"`
	SerialNumber      *string `json:"serial_number,omitempty"`
	QuantityToInspect string  `json:"quantity_to_inspect"`
}

// CreateInspectionInput defines inputs for creating a quality inspection.
type CreateInspectionInput struct {
	InspectionType string                      `json:"inspection_type,omitempty"`
	ReferenceType  string                      `json:"reference_type"`
	ReferenceID    string                      `json:"reference_id"`
	InspectorID    *string                     `json:"inspector_id,omitempty"`
	ScheduledAt    *string                     `json:"scheduled_at,omitempty"`
	Notes          *string                     `json:"notes,omitempty"`
	Items          []CreateInspectionItemInput `json:"items,omitempty"`
}

// UpdateInspectionInput defines partial updates for an inspection.
type UpdateInspectionInput struct {
	Status      *string `json:"status,omitempty"`
	InspectorID *string `json:"inspector_id,omitempty"`
	ScheduledAt *string `json:"scheduled_at,omitempty"`
	Notes       *string `json:"notes,omitempty"`
}

// RecordInspectionResultInput records pass/fail quantities and defect codes for an inspection item.
type RecordInspectionResultInput struct {
	ItemID         string   `json:"item_id"`
	QuantityPassed string   `json:"quantity_passed"`
	QuantityFailed string   `json:"quantity_failed"`
	Result         string   `json:"result,omitempty"`
	DefectCodes    []string `json:"defect_codes,omitempty"`
	Measurements   any      `json:"measurements,omitempty"`
	Notes          *string  `json:"notes,omitempty"`
}

// InspectionFilter filters inspection listings and counts.
type InspectionFilter struct {
	InspectionType *string    `json:"inspection_type,omitempty"`
	Status         *string    `json:"status,omitempty"`
	ReferenceType  *string    `json:"reference_type,omitempty"`
	ReferenceID    *string    `json:"reference_id,omitempty"`
	InspectorID    *string    `json:"inspector_id,omitempty"`
	FromDate       *string    `json:"from_date,omitempty"`
	ToDate         *string    `json:"to_date,omitempty"`
	Limit          *uint32    `json:"limit,omitempty"`
	Offset         *uint32    `json:"offset,omitempty"`
	AfterCursor    *[2]string `json:"after_cursor,omitempty"`
}

// NonConformance represents a Non-Conformance Report (NCR).
type NonConformance struct {
	ID                  string  `json:"id"`
	NCRNumber           string  `json:"ncr_number"`
	InspectionID        *string `json:"inspection_id,omitempty"`
	Source              string  `json:"source"`
	Severity            string  `json:"severity"`
	Status              string  `json:"status"`
	SKU                 string  `json:"sku"`
	LotNumber           *string `json:"lot_number,omitempty"`
	SerialNumber        *string `json:"serial_number,omitempty"`
	QuantityAffected    string  `json:"quantity_affected"`
	Description         string  `json:"description"`
	RootCause           *string `json:"root_cause,omitempty"`
	CorrectiveAction    *string `json:"corrective_action,omitempty"`
	PreventiveAction    *string `json:"preventive_action,omitempty"`
	Disposition         *string `json:"disposition,omitempty"`
	DispositionQuantity *string `json:"disposition_quantity,omitempty"`
	AssignedTo          *string `json:"assigned_to,omitempty"`
	CreatedAt           string  `json:"created_at"`
	UpdatedAt           string  `json:"updated_at"`
	ClosedAt            *string `json:"closed_at,omitempty"`
}

// CreateNonConformanceInput defines inputs for creating an NCR.
type CreateNonConformanceInput struct {
	InspectionID     *string `json:"inspection_id,omitempty"`
	Source           string  `json:"source,omitempty"`
	Severity         string  `json:"severity,omitempty"`
	SKU              string  `json:"sku"`
	LotNumber        *string `json:"lot_number,omitempty"`
	SerialNumber     *string `json:"serial_number,omitempty"`
	QuantityAffected string  `json:"quantity_affected"`
	Description      string  `json:"description"`
	AssignedTo       *string `json:"assigned_to,omitempty"`
}

// UpdateNonConformanceInput defines partial updates for an open NCR.
type UpdateNonConformanceInput struct {
	Status              *string `json:"status,omitempty"`
	Severity            *string `json:"severity,omitempty"`
	RootCause           *string `json:"root_cause,omitempty"`
	CorrectiveAction    *string `json:"corrective_action,omitempty"`
	PreventiveAction    *string `json:"preventive_action,omitempty"`
	Disposition         *string `json:"disposition,omitempty"`
	DispositionQuantity *string `json:"disposition_quantity,omitempty"`
	AssignedTo          *string `json:"assigned_to,omitempty"`
}

// NonConformanceFilter filters NCR listings and counts.
type NonConformanceFilter struct {
	Source      *string    `json:"source,omitempty"`
	Severity    *string    `json:"severity,omitempty"`
	Status      *string    `json:"status,omitempty"`
	SKU         *string    `json:"sku,omitempty"`
	LotNumber   *string    `json:"lot_number,omitempty"`
	AssignedTo  *string    `json:"assigned_to,omitempty"`
	FromDate    *string    `json:"from_date,omitempty"`
	ToDate      *string    `json:"to_date,omitempty"`
	Limit       *uint32    `json:"limit,omitempty"`
	Offset      *uint32    `json:"offset,omitempty"`
	AfterCursor *[2]string `json:"after_cursor,omitempty"`
}

// QualityHold represents a quality hold blocking inventory movement.
type QualityHold struct {
	ID           string  `json:"id"`
	SKU          string  `json:"sku"`
	LotNumber    *string `json:"lot_number,omitempty"`
	SerialNumber *string `json:"serial_number,omitempty"`
	LocationID   *int32  `json:"location_id,omitempty"`
	QuantityHeld string  `json:"quantity_held"`
	Reason       string  `json:"reason"`
	HoldType     string  `json:"hold_type"`
	NCRID        *string `json:"ncr_id,omitempty"`
	InspectionID *string `json:"inspection_id,omitempty"`
	PlacedBy     string  `json:"placed_by"`
	ReleasedBy   *string `json:"released_by,omitempty"`
	ReleaseNotes *string `json:"release_notes,omitempty"`
	PlacedAt     string  `json:"placed_at"`
	ReleasedAt   *string `json:"released_at,omitempty"`
	ExpiresAt    *string `json:"expires_at,omitempty"`
}

// CreateQualityHoldInput defines inputs for placing a quality hold.
type CreateQualityHoldInput struct {
	SKU          string  `json:"sku"`
	LotNumber    *string `json:"lot_number,omitempty"`
	SerialNumber *string `json:"serial_number,omitempty"`
	LocationID   *int32  `json:"location_id,omitempty"`
	Quantity     string  `json:"quantity"`
	Reason       string  `json:"reason"`
	HoldType     string  `json:"hold_type,omitempty"`
	NCRID        *string `json:"ncr_id,omitempty"`
	InspectionID *string `json:"inspection_id,omitempty"`
	PlacedBy     string  `json:"placed_by"`
	ExpiresAt    *string `json:"expires_at,omitempty"`
}

// ReleaseQualityHoldInput defines inputs for releasing a quality hold.
type ReleaseQualityHoldInput struct {
	ReleasedBy   string  `json:"released_by"`
	ReleaseNotes *string `json:"release_notes,omitempty"`
}

// QualityHoldFilter filters quality hold listings.
type QualityHoldFilter struct {
	SKU        *string `json:"sku,omitempty"`
	LotNumber  *string `json:"lot_number,omitempty"`
	HoldType   *string `json:"hold_type,omitempty"`
	LocationID *int32  `json:"location_id,omitempty"`
	ActiveOnly *bool   `json:"active_only,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// DefectCode represents a standardized quality defect classification.
type DefectCode struct {
	ID          string  `json:"id"`
	Code        string  `json:"code"`
	Name        string  `json:"name"`
	Description *string `json:"description,omitempty"`
	Category    string  `json:"category"`
	Severity    string  `json:"severity"`
	IsActive    bool    `json:"is_active"`
	CreatedAt   string  `json:"created_at"`
}

// CreateDefectCodeInput defines inputs for registering a defect code.
type CreateDefectCodeInput struct {
	Code        string  `json:"code"`
	Name        string  `json:"name"`
	Description *string `json:"description,omitempty"`
	Category    string  `json:"category"`
	Severity    string  `json:"severity,omitempty"`
}

// QualityAPI provides inspections, NCRs, quality holds, and defect code operations.
type QualityAPI struct {
	commerce *Commerce
}

// CreateInspection creates a new quality inspection.
func (api *QualityAPI) CreateInspection(input CreateInspectionInput) (*Inspection, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Inspection](C.stateset_qc_create_inspection(api.commerce.handle, cJSON))
}

// GetInspection retrieves an inspection by ID.
func (api *QualityAPI) GetInspection(id string) (*Inspection, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Inspection](C.stateset_qc_get_inspection(api.commerce.handle, cID))
}

// GetInspectionByNumber retrieves an inspection by inspection number.
func (api *QualityAPI) GetInspectionByNumber(number string) (*Inspection, error) {
	cNum := C.CString(number)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Inspection](C.stateset_qc_get_inspection_by_number(api.commerce.handle, cNum))
}

// ListInspections lists quality inspections matching the optional filter.
func (api *QualityAPI) ListInspections(filter *InspectionFilter) ([]Inspection, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Inspection](C.stateset_qc_list_inspections(api.commerce.handle, cJSON))
}

// UpdateInspection updates a quality inspection by ID.
func (api *QualityAPI) UpdateInspection(id string, input UpdateInspectionInput) (*Inspection, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Inspection](C.stateset_qc_update_inspection(api.commerce.handle, cID, cJSON))
}

// StartInspection starts a pending/scheduled inspection.
func (api *QualityAPI) StartInspection(id string) (*Inspection, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Inspection](C.stateset_qc_start_inspection(api.commerce.handle, cID))
}

// RecordInspectionResult records pass/fail results for an inspection item.
func (api *QualityAPI) RecordInspectionResult(input RecordInspectionResultInput) (*InspectionItem, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[InspectionItem](C.stateset_qc_record_inspection_result(api.commerce.handle, cJSON))
}

// GetInspectionItems returns all line items for an inspection.
func (api *QualityAPI) GetInspectionItems(inspectionID string) ([]InspectionItem, error) {
	cID := C.CString(inspectionID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[InspectionItem](C.stateset_qc_get_inspection_items(api.commerce.handle, cID))
}

// CompleteInspection completes an inspection and calculates its overall result.
func (api *QualityAPI) CompleteInspection(id string) (*Inspection, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Inspection](C.stateset_qc_complete_inspection(api.commerce.handle, cID))
}

// DeleteInspection deletes a pending inspection by ID.
func (api *QualityAPI) DeleteInspection(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_qc_delete_inspection(api.commerce.handle, cID))
}

// CountInspections counts inspections matching the optional filter.
func (api *QualityAPI) CountInspections(filter *InspectionFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_qc_count_inspections(api.commerce.handle, cJSON))
}

// CreateNCR creates a Non-Conformance Report.
func (api *QualityAPI) CreateNCR(input CreateNonConformanceInput) (*NonConformance, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[NonConformance](C.stateset_qc_create_ncr(api.commerce.handle, cJSON))
}

// GetNCR retrieves an NCR by ID.
func (api *QualityAPI) GetNCR(id string) (*NonConformance, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[NonConformance](C.stateset_qc_get_ncr(api.commerce.handle, cID))
}

// GetNCRByNumber retrieves an NCR by NCR number.
func (api *QualityAPI) GetNCRByNumber(number string) (*NonConformance, error) {
	cNum := C.CString(number)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[NonConformance](C.stateset_qc_get_ncr_by_number(api.commerce.handle, cNum))
}

// ListNCRs lists NCRs matching the optional filter.
func (api *QualityAPI) ListNCRs(filter *NonConformanceFilter) ([]NonConformance, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[NonConformance](C.stateset_qc_list_ncrs(api.commerce.handle, cJSON))
}

// UpdateNCR updates an open NCR (root cause, corrective action, disposition, etc.).
func (api *QualityAPI) UpdateNCR(id string, input UpdateNonConformanceInput) (*NonConformance, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[NonConformance](C.stateset_qc_update_ncr(api.commerce.handle, cID, cJSON))
}

// CloseNCR closes an NCR that has a recorded disposition.
func (api *QualityAPI) CloseNCR(id string) (*NonConformance, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[NonConformance](C.stateset_qc_close_ncr(api.commerce.handle, cID))
}

// CancelNCR cancels an NCR opened in error.
func (api *QualityAPI) CancelNCR(id string) (*NonConformance, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[NonConformance](C.stateset_qc_cancel_ncr(api.commerce.handle, cID))
}

// CountNCRs counts NCRs matching the optional filter.
func (api *QualityAPI) CountNCRs(filter *NonConformanceFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_qc_count_ncrs(api.commerce.handle, cJSON))
}

// CreateHold places a quality hold on inventory.
func (api *QualityAPI) CreateHold(input CreateQualityHoldInput) (*QualityHold, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[QualityHold](C.stateset_qc_create_hold(api.commerce.handle, cJSON))
}

// GetHold retrieves a quality hold by ID.
func (api *QualityAPI) GetHold(id string) (*QualityHold, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[QualityHold](C.stateset_qc_get_hold(api.commerce.handle, cID))
}

// ListHolds lists quality holds matching the optional filter.
func (api *QualityAPI) ListHolds(filter *QualityHoldFilter) ([]QualityHold, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[QualityHold](C.stateset_qc_list_holds(api.commerce.handle, cJSON))
}

// ReleaseHold releases an active quality hold.
func (api *QualityAPI) ReleaseHold(id string, input ReleaseQualityHoldInput) (*QualityHold, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[QualityHold](C.stateset_qc_release_hold(api.commerce.handle, cID, cJSON))
}

// GetActiveHoldsForSKU returns all active quality holds for a SKU.
func (api *QualityAPI) GetActiveHoldsForSKU(sku string) ([]QualityHold, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSONArray[QualityHold](C.stateset_qc_get_active_holds_for_sku(api.commerce.handle, cSKU))
}

// GetActiveHoldsForLot returns all active quality holds for a lot number.
func (api *QualityAPI) GetActiveHoldsForLot(lotNumber string) ([]QualityHold, error) {
	cLot := C.CString(lotNumber)
	defer C.free(unsafe.Pointer(cLot))
	return parseStorefrontJSONArray[QualityHold](C.stateset_qc_get_active_holds_for_lot(api.commerce.handle, cLot))
}

// CountActiveHolds returns the number of currently active quality holds.
func (api *QualityAPI) CountActiveHolds() (uint64, error) {
	return parseCoreV2Uint64(C.stateset_qc_count_active_holds(api.commerce.handle))
}

// CreateDefectCode creates a standardized defect code.
func (api *QualityAPI) CreateDefectCode(input CreateDefectCodeInput) (*DefectCode, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[DefectCode](C.stateset_qc_create_defect_code(api.commerce.handle, cJSON))
}

// GetDefectCode retrieves a defect code by code string.
func (api *QualityAPI) GetDefectCode(code string) (*DefectCode, error) {
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[DefectCode](C.stateset_qc_get_defect_code(api.commerce.handle, cCode))
}

// ListDefectCodes lists defect codes, optionally filtered by category (empty string for all).
func (api *QualityAPI) ListDefectCodes(category string) ([]DefectCode, error) {
	cCat := C.CString(category)
	defer C.free(unsafe.Pointer(cCat))
	return parseStorefrontJSONArray[DefectCode](C.stateset_qc_list_defect_codes(api.commerce.handle, cCat))
}

// DeactivateDefectCode deactivates a defect code by ID.
func (api *QualityAPI) DeactivateDefectCode(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_qc_deactivate_defect_code(api.commerce.handle, cID))
}

// GetPendingInspections returns all inspections currently in pending status.
func (api *QualityAPI) GetPendingInspections() ([]Inspection, error) {
	return parseStorefrontJSONArray[Inspection](C.stateset_qc_get_pending_inspections(api.commerce.handle))
}

// GetOpenNCRs returns all NCRs currently in open status.
func (api *QualityAPI) GetOpenNCRs() ([]NonConformance, error) {
	return parseStorefrontJSONArray[NonConformance](C.stateset_qc_get_open_ncrs(api.commerce.handle))
}

// GetActiveHolds returns all currently active quality holds.
func (api *QualityAPI) GetActiveHolds() ([]QualityHold, error) {
	return parseStorefrontJSONArray[QualityHold](C.stateset_qc_get_active_holds(api.commerce.handle))
}

// =============================================================================
// Backorder Management Models & API
// =============================================================================

// Backorder represents an open or fulfilled backorder record.
type Backorder struct {
	ID                string  `json:"id"`
	BackorderNumber   string  `json:"backorder_number"`
	OrderID           string  `json:"order_id"`
	OrderLineID       *string `json:"order_line_id,omitempty"`
	CustomerID        string  `json:"customer_id"`
	SKU               string  `json:"sku"`
	QuantityOrdered   string  `json:"quantity_ordered"`
	QuantityFulfilled string  `json:"quantity_fulfilled"`
	QuantityRemaining string  `json:"quantity_remaining"`
	Status            string  `json:"status"`
	Priority          string  `json:"priority"`
	ExpectedDate      *string `json:"expected_date,omitempty"`
	PromisedDate      *string `json:"promised_date,omitempty"`
	SourceLocationID  *int32  `json:"source_location_id,omitempty"`
	Notes             *string `json:"notes,omitempty"`
	CreatedAt         string  `json:"created_at"`
	UpdatedAt         string  `json:"updated_at"`
}

// BackorderFulfillment represents a partial or complete backorder fulfillment event.
type BackorderFulfillment struct {
	ID          string  `json:"id"`
	BackorderID string  `json:"backorder_id"`
	Quantity    string  `json:"quantity"`
	SourceType  string  `json:"source_type"`
	SourceID    *string `json:"source_id,omitempty"`
	Notes       *string `json:"notes,omitempty"`
	FulfilledAt string  `json:"fulfilled_at"`
	FulfilledBy *string `json:"fulfilled_by,omitempty"`
}

// BackorderAllocation represents reserved stock allocated to a backorder.
type BackorderAllocation struct {
	ID            string  `json:"id"`
	BackorderID   string  `json:"backorder_id"`
	SKU           string  `json:"sku"`
	Quantity      string  `json:"quantity"`
	LocationID    *int32  `json:"location_id,omitempty"`
	LotID         *string `json:"lot_id,omitempty"`
	Status        string  `json:"status"`
	AllocatedAt   string  `json:"allocated_at"`
	ExpiresAt     *string `json:"expires_at,omitempty"`
	ReservationID *string `json:"reservation_id,omitempty"`
}

// CreateBackorderInput defines inputs for creating a backorder.
type CreateBackorderInput struct {
	OrderID          string  `json:"order_id"`
	OrderLineID      *string `json:"order_line_id,omitempty"`
	CustomerID       string  `json:"customer_id"`
	SKU              string  `json:"sku"`
	Quantity         string  `json:"quantity"`
	Priority         *string `json:"priority,omitempty"`
	ExpectedDate     *string `json:"expected_date,omitempty"`
	PromisedDate     *string `json:"promised_date,omitempty"`
	SourceLocationID *int32  `json:"source_location_id,omitempty"`
	Notes            *string `json:"notes,omitempty"`
}

// UpdateBackorderInput defines partial updates for a backorder.
type UpdateBackorderInput struct {
	Priority         *string `json:"priority,omitempty"`
	ExpectedDate     *string `json:"expected_date,omitempty"`
	PromisedDate     *string `json:"promised_date,omitempty"`
	SourceLocationID *int32  `json:"source_location_id,omitempty"`
	Notes            *string `json:"notes,omitempty"`
}

// FulfillBackorderInput defines inputs for fulfilling a backorder.
type FulfillBackorderInput struct {
	BackorderID string  `json:"backorder_id"`
	Quantity    string  `json:"quantity"`
	SourceType  string  `json:"source_type,omitempty"`
	SourceID    *string `json:"source_id,omitempty"`
	Notes       *string `json:"notes,omitempty"`
	FulfilledBy *string `json:"fulfilled_by,omitempty"`
}

// AllocateBackorderInput defines inputs for reserving inventory for a backorder.
type AllocateBackorderInput struct {
	BackorderID string  `json:"backorder_id"`
	Quantity    string  `json:"quantity"`
	LocationID  *int32  `json:"location_id,omitempty"`
	LotID       *string `json:"lot_id,omitempty"`
	ExpiresAt   *string `json:"expires_at,omitempty"`
}

// BackorderFilter filters backorder listings.
type BackorderFilter struct {
	OrderID        *string `json:"order_id,omitempty"`
	CustomerID     *string `json:"customer_id,omitempty"`
	SKU            *string `json:"sku,omitempty"`
	Status         *string `json:"status,omitempty"`
	Priority       *string `json:"priority,omitempty"`
	ExpectedBefore *string `json:"expected_before,omitempty"`
	Limit          *uint32 `json:"limit,omitempty"`
	Offset         *uint32 `json:"offset,omitempty"`
}

// BackorderSummary aggregates store-wide backorder metrics.
type BackorderSummary struct {
	TotalBackorders int32  `json:"total_backorders"`
	TotalQuantity   string `json:"total_quantity"`
	PendingCount    int32  `json:"pending_count"`
	AllocatedCount  int32  `json:"allocated_count"`
	CriticalCount   int32  `json:"critical_count"`
	OverdueCount    int32  `json:"overdue_count"`
}

// SkuBackorderSummary aggregates open backorder metrics for a single SKU.
type SkuBackorderSummary struct {
	SKU              string  `json:"sku"`
	TotalQuantity    string  `json:"total_quantity"`
	BackorderCount   int32   `json:"backorder_count"`
	OldestDate       *string `json:"oldest_date,omitempty"`
	EarliestExpected *string `json:"earliest_expected,omitempty"`
}

// BackorderAPI provides backorder tracking, inventory allocation, and fulfillment operations.
type BackorderAPI struct {
	commerce *Commerce
}

// CreateBackorder creates a new backorder.
func (api *BackorderAPI) CreateBackorder(input CreateBackorderInput) (*Backorder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Backorder](C.stateset_bo_create(api.commerce.handle, cJSON))
}

// GetBackorder retrieves a backorder by ID.
func (api *BackorderAPI) GetBackorder(id string) (*Backorder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Backorder](C.stateset_bo_get(api.commerce.handle, cID))
}

// GetBackorderByNumber retrieves a backorder by backorder number.
func (api *BackorderAPI) GetBackorderByNumber(number string) (*Backorder, error) {
	cNum := C.CString(number)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Backorder](C.stateset_bo_get_by_number(api.commerce.handle, cNum))
}

// UpdateBackorder updates a backorder by ID.
func (api *BackorderAPI) UpdateBackorder(id string, input UpdateBackorderInput) (*Backorder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Backorder](C.stateset_bo_update(api.commerce.handle, cID, cJSON))
}

// ListBackorders lists backorders matching the optional filter.
func (api *BackorderAPI) ListBackorders(filter *BackorderFilter) ([]Backorder, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Backorder](C.stateset_bo_list(api.commerce.handle, cJSON))
}

// CancelBackorder cancels an open backorder.
func (api *BackorderAPI) CancelBackorder(id string) (*Backorder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Backorder](C.stateset_bo_cancel(api.commerce.handle, cID))
}

// GetBackordersForOrder returns all backorders linked to an order ID.
func (api *BackorderAPI) GetBackordersForOrder(orderID string) ([]Backorder, error) {
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Backorder](C.stateset_bo_for_order(api.commerce.handle, cID))
}

// GetBackordersForCustomer returns all backorders for a customer ID.
func (api *BackorderAPI) GetBackordersForCustomer(customerID string) ([]Backorder, error) {
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Backorder](C.stateset_bo_for_customer(api.commerce.handle, cID))
}

// GetBackordersForSKU returns all backorders for a SKU.
func (api *BackorderAPI) GetBackordersForSKU(sku string) ([]Backorder, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSONArray[Backorder](C.stateset_bo_for_sku(api.commerce.handle, cSKU))
}

// FulfillBackorder fulfills part or all of a backorder.
func (api *BackorderAPI) FulfillBackorder(input FulfillBackorderInput) (*Backorder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Backorder](C.stateset_bo_fulfill(api.commerce.handle, cJSON))
}

// GetFulfillmentHistory returns all fulfillment records for a backorder.
func (api *BackorderAPI) GetFulfillmentHistory(backorderID string) ([]BackorderFulfillment, error) {
	cID := C.CString(backorderID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[BackorderFulfillment](C.stateset_bo_get_fulfillment_history(api.commerce.handle, cID))
}

// AllocateBackorder reserves inventory for a backorder.
func (api *BackorderAPI) AllocateBackorder(input AllocateBackorderInput) (*BackorderAllocation, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BackorderAllocation](C.stateset_bo_allocate(api.commerce.handle, cJSON))
}

// GetAllocations returns all allocations for a backorder.
func (api *BackorderAPI) GetAllocations(backorderID string) ([]BackorderAllocation, error) {
	cID := C.CString(backorderID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[BackorderAllocation](C.stateset_bo_get_allocations(api.commerce.handle, cID))
}

// ReleaseAllocation releases an open allocation and frees its inventory reservation.
func (api *BackorderAPI) ReleaseAllocation(allocationID string) (*BackorderAllocation, error) {
	cID := C.CString(allocationID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[BackorderAllocation](C.stateset_bo_release_allocation(api.commerce.handle, cID))
}

// ConfirmAllocation confirms an open allocation.
func (api *BackorderAPI) ConfirmAllocation(allocationID string) (*BackorderAllocation, error) {
	cID := C.CString(allocationID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[BackorderAllocation](C.stateset_bo_confirm_allocation(api.commerce.handle, cID))
}

// ExpireAllocations expires past-due backorder allocations and returns how many were expired.
func (api *BackorderAPI) ExpireAllocations() (uint32, error) {
	count, err := parseCoreV2Uint64(C.stateset_bo_expire_allocations(api.commerce.handle))
	if err != nil {
		return 0, err
	}
	return uint32(count), nil
}

// AutoAllocateInventory allocates available inventory across open backorders for a SKU by priority.
func (api *BackorderAPI) AutoAllocateInventory(sku string) ([]BackorderAllocation, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSONArray[BackorderAllocation](C.stateset_bo_auto_allocate(api.commerce.handle, cSKU))
}

// GetSummary returns overall backorder metrics across the store.
func (api *BackorderAPI) GetSummary() (*BackorderSummary, error) {
	return parseStorefrontJSON[BackorderSummary](C.stateset_bo_get_summary(api.commerce.handle))
}

// GetSKUSummary returns aggregated backorder metrics for a single SKU.
func (api *BackorderAPI) GetSKUSummary(sku string) (*SkuBackorderSummary, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseOptionalStorefrontJSON[SkuBackorderSummary](C.stateset_bo_get_sku_summary(api.commerce.handle, cSKU))
}

// GetOverdueBackorders returns all open backorders whose expected date has passed.
func (api *BackorderAPI) GetOverdueBackorders() ([]Backorder, error) {
	return parseStorefrontJSONArray[Backorder](C.stateset_bo_get_overdue(api.commerce.handle))
}

// CountPending returns the number of pending backorders.
func (api *BackorderAPI) CountPending() (uint64, error) {
	return parseCoreV2Uint64(C.stateset_bo_count_pending(api.commerce.handle))
}

// =============================================================================
// Warranties v2 Models & Methods
// =============================================================================

// CreateWarrantyInput defines full inputs for registering a warranty.
type CreateWarrantyInput struct {
	CustomerID          string  `json:"customer_id"`
	OrderID             *string `json:"order_id,omitempty"`
	OrderItemID         *string `json:"order_item_id,omitempty"`
	ProductID           *string `json:"product_id,omitempty"`
	SKU                 *string `json:"sku,omitempty"`
	SerialNumber        *string `json:"serial_number,omitempty"`
	WarrantyType        *string `json:"warranty_type,omitempty"`
	Provider            *string `json:"provider,omitempty"`
	CoverageDescription *string `json:"coverage_description,omitempty"`
	PurchaseDate        *string `json:"purchase_date,omitempty"`
	StartDate           *string `json:"start_date,omitempty"`
	EndDate             *string `json:"end_date,omitempty"`
	DurationMonths      *int32  `json:"duration_months,omitempty"`
	MaxCoverageAmount   *string `json:"max_coverage_amount,omitempty"`
	Deductible          *string `json:"deductible,omitempty"`
	MaxClaims           *int32  `json:"max_claims,omitempty"`
	Terms               *string `json:"terms,omitempty"`
	Notes               *string `json:"notes,omitempty"`
}

// UpdateWarrantyInput defines partial updates for an existing warranty.
type UpdateWarrantyInput struct {
	Status              *string `json:"status,omitempty"`
	SerialNumber        *string `json:"serial_number,omitempty"`
	EndDate             *string `json:"end_date,omitempty"`
	CoverageDescription *string `json:"coverage_description,omitempty"`
	Terms               *string `json:"terms,omitempty"`
	Notes               *string `json:"notes,omitempty"`
}

// WarrantyFilter filters warranty listings and counts.
type WarrantyFilter struct {
	CustomerID         *string `json:"customer_id,omitempty"`
	OrderID            *string `json:"order_id,omitempty"`
	ProductID          *string `json:"product_id,omitempty"`
	SKU                *string `json:"sku,omitempty"`
	SerialNumber       *string `json:"serial_number,omitempty"`
	Status             *string `json:"status,omitempty"`
	WarrantyType       *string `json:"warranty_type,omitempty"`
	ActiveOnly         *bool   `json:"active_only,omitempty"`
	ExpiringWithinDays *int32  `json:"expiring_within_days,omitempty"`
	Limit              *uint32 `json:"limit,omitempty"`
	Offset             *uint32 `json:"offset,omitempty"`
}

// CreateWarrantyClaimInput defines full inputs for filing a warranty claim.
type CreateWarrantyClaimInput struct {
	WarrantyID       string  `json:"warranty_id"`
	IssueDescription string  `json:"issue_description"`
	IssueCategory    *string `json:"issue_category,omitempty"`
	IssueDate        *string `json:"issue_date,omitempty"`
	ContactPhone     *string `json:"contact_phone,omitempty"`
	ContactEmail     *string `json:"contact_email,omitempty"`
	ShippingAddress  *string `json:"shipping_address,omitempty"`
	CustomerNotes    *string `json:"customer_notes,omitempty"`
}

// UpdateWarrantyClaimInput defines partial updates for a warranty claim.
type UpdateWarrantyClaimInput struct {
	Status               *string `json:"status,omitempty"`
	Resolution           *string `json:"resolution,omitempty"`
	RepairCost           *string `json:"repair_cost,omitempty"`
	ReplacementProductID *string `json:"replacement_product_id,omitempty"`
	RefundAmount         *string `json:"refund_amount,omitempty"`
	DenialReason         *string `json:"denial_reason,omitempty"`
	InternalNotes        *string `json:"internal_notes,omitempty"`
	CustomerNotes        *string `json:"customer_notes,omitempty"`
}

// WarrantyClaimFilter filters warranty claim listings and counts.
type WarrantyClaimFilter struct {
	WarrantyID *string `json:"warranty_id,omitempty"`
	CustomerID *string `json:"customer_id,omitempty"`
	Status     *string `json:"status,omitempty"`
	Resolution *string `json:"resolution,omitempty"`
	FromDate   *string `json:"from_date,omitempty"`
	ToDate     *string `json:"to_date,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// CreateDetailed creates a warranty with full serial, coverage, deductible, and order metadata.
func (api *WarrantiesAPI) CreateDetailed(input CreateWarrantyInput) (*Warranty, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Warranty](C.stateset_warranty_v2_create(api.commerce.handle, cJSON))
}

// GetByNumber retrieves a warranty by its warranty number.
func (api *WarrantiesAPI) GetByNumber(warrantyNumber string) (*Warranty, error) {
	cNum := C.CString(warrantyNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Warranty](C.stateset_warranty_v2_get_by_number(api.commerce.handle, cNum))
}

// GetBySerial retrieves a warranty by product serial number.
func (api *WarrantiesAPI) GetBySerial(serialNumber string) (*Warranty, error) {
	cSerial := C.CString(serialNumber)
	defer C.free(unsafe.Pointer(cSerial))
	return parseOptionalStorefrontJSON[Warranty](C.stateset_warranty_v2_get_by_serial(api.commerce.handle, cSerial))
}

// Update updates a warranty by ID.
func (api *WarrantiesAPI) Update(id string, input UpdateWarrantyInput) (*Warranty, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Warranty](C.stateset_warranty_v2_update(api.commerce.handle, cID, cJSON))
}

// ListFiltered lists warranties matching the optional filter.
func (api *WarrantiesAPI) ListFiltered(filter *WarrantyFilter) ([]Warranty, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Warranty](C.stateset_warranty_v2_list(api.commerce.handle, cJSON))
}

// ForCustomer returns all warranties owned by a customer ID.
func (api *WarrantiesAPI) ForCustomer(customerID string) ([]Warranty, error) {
	cID := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Warranty](C.stateset_warranty_v2_for_customer(api.commerce.handle, cID))
}

// ForOrder returns all warranties associated with an order ID.
func (api *WarrantiesAPI) ForOrder(orderID string) ([]Warranty, error) {
	cID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[Warranty](C.stateset_warranty_v2_for_order(api.commerce.handle, cID))
}

// Expire marks a warranty as expired.
func (api *WarrantiesAPI) Expire(id string) (*Warranty, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Warranty](C.stateset_warranty_v2_expire(api.commerce.handle, cID))
}

// Void voids a warranty.
func (api *WarrantiesAPI) Void(id string) (*Warranty, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Warranty](C.stateset_warranty_v2_void(api.commerce.handle, cID))
}

// Transfer transfers a warranty to a new customer ID.
func (api *WarrantiesAPI) Transfer(id, newCustomerID string) (*Warranty, error) {
	cID := C.CString(id)
	cCust := C.CString(newCustomerID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cCust))
	return parseStorefrontJSON[Warranty](C.stateset_warranty_v2_transfer(api.commerce.handle, cID, cCust))
}

// IsValid reports whether a warranty is active, within dates, and under max claims.
func (api *WarrantiesAPI) IsValid(id string) (bool, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Bool(C.stateset_warranty_v2_is_valid(api.commerce.handle, cID))
}

// CreateClaimDetailed files a warranty claim with full contact and category metadata.
func (api *WarrantiesAPI) CreateClaimDetailed(input CreateWarrantyClaimInput) (*WarrantyClaim, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WarrantyClaim](C.stateset_warranty_v2_create_claim(api.commerce.handle, cJSON))
}

// GetClaim retrieves a warranty claim by ID.
func (api *WarrantiesAPI) GetClaim(id string) (*WarrantyClaim, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[WarrantyClaim](C.stateset_warranty_v2_get_claim(api.commerce.handle, cID))
}

// GetClaimByNumber retrieves a warranty claim by claim number.
func (api *WarrantiesAPI) GetClaimByNumber(claimNumber string) (*WarrantyClaim, error) {
	cNum := C.CString(claimNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[WarrantyClaim](C.stateset_warranty_v2_get_claim_by_number(api.commerce.handle, cNum))
}

// UpdateClaim updates a warranty claim by ID.
func (api *WarrantiesAPI) UpdateClaim(id string, input UpdateWarrantyClaimInput) (*WarrantyClaim, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WarrantyClaim](C.stateset_warranty_v2_update_claim(api.commerce.handle, cID, cJSON))
}

// GetClaims returns all claims filed against a warranty ID.
func (api *WarrantiesAPI) GetClaims(warrantyID string) ([]WarrantyClaim, error) {
	cID := C.CString(warrantyID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[WarrantyClaim](C.stateset_warranty_v2_get_claims(api.commerce.handle, cID))
}

// ListClaims lists warranty claims matching the optional filter.
func (api *WarrantiesAPI) ListClaims(filter *WarrantyClaimFilter) ([]WarrantyClaim, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[WarrantyClaim](C.stateset_warranty_v2_list_claims(api.commerce.handle, cJSON))
}

// CancelClaim cancels a warranty claim by ID.
func (api *WarrantiesAPI) CancelClaim(id string) (*WarrantyClaim, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[WarrantyClaim](C.stateset_warranty_v2_cancel_claim(api.commerce.handle, cID))
}

// Count counts warranties matching the optional filter.
func (api *WarrantiesAPI) Count(filter *WarrantyFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_warranty_v2_count(api.commerce.handle, cJSON))
}

// CountClaims counts warranty claims matching the optional filter.
func (api *WarrantiesAPI) CountClaims(filter *WarrantyClaimFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_warranty_v2_count_claims(api.commerce.handle, cJSON))
}

// =============================================================================
// Lot & Batch Traceability Models & API
// =============================================================================

// Lot represents a traceable inventory lot/batch.
type Lot struct {
	ID                  string  `json:"id"`
	LotNumber           string  `json:"lot_number"`
	SKU                 string  `json:"sku"`
	Status              string  `json:"status"`
	QuantityProduced    string  `json:"quantity_produced"`
	QuantityRemaining   string  `json:"quantity_remaining"`
	QuantityReserved    string  `json:"quantity_reserved"`
	QuantityQuarantined string  `json:"quantity_quarantined"`
	ProductionDate      string  `json:"production_date"`
	ExpirationDate      *string `json:"expiration_date,omitempty"`
	BestBeforeDate      *string `json:"best_before_date,omitempty"`
	SupplierLot         *string `json:"supplier_lot,omitempty"`
	SupplierID          *string `json:"supplier_id,omitempty"`
	WorkOrderID         *string `json:"work_order_id,omitempty"`
	PurchaseOrderID     *string `json:"purchase_order_id,omitempty"`
	CostPerUnit         *string `json:"cost_per_unit,omitempty"`
	Attributes          any     `json:"attributes,omitempty"`
	Notes               *string `json:"notes,omitempty"`
	CreatedAt           string  `json:"created_at"`
	UpdatedAt           string  `json:"updated_at"`
}

// LotTransaction records a lot quantity or status movement.
type LotTransaction struct {
	ID              string  `json:"id"`
	LotID           string  `json:"lot_id"`
	TransactionType string  `json:"transaction_type"`
	Quantity        string  `json:"quantity"`
	ReferenceType   string  `json:"reference_type"`
	ReferenceID     string  `json:"reference_id"`
	FromLocationID  *int32  `json:"from_location_id,omitempty"`
	ToLocationID    *int32  `json:"to_location_id,omitempty"`
	Reason          *string `json:"reason,omitempty"`
	PerformedBy     *string `json:"performed_by,omitempty"`
	CreatedAt       string  `json:"created_at"`
}

// LotCertificate represents a COA, COC, MSDS, or other compliance certificate attached to a lot.
type LotCertificate struct {
	ID                string  `json:"id"`
	LotID             string  `json:"lot_id"`
	CertificateType   string  `json:"certificate_type"`
	CertificateNumber *string `json:"certificate_number,omitempty"`
	DocumentURL       *string `json:"document_url,omitempty"`
	IssuedBy          *string `json:"issued_by,omitempty"`
	IssuedAt          *string `json:"issued_at,omitempty"`
	ExpiresAt         *string `json:"expires_at,omitempty"`
	Notes             *string `json:"notes,omitempty"`
	CreatedAt         string  `json:"created_at"`
}

// LotLocation represents lot quantity held at a specific warehouse/location.
type LotLocation struct {
	LotID      string `json:"lot_id"`
	LocationID int32  `json:"location_id"`
	Quantity   string `json:"quantity"`
	UpdatedAt  string `json:"updated_at"`
}

// LotGenealogyLink represents one parent->child edge created by split or merge operations.
type LotGenealogyLink struct {
	ChildLotID      string `json:"child_lot_id"`
	ParentLotID     string `json:"parent_lot_id"`
	ParentLotNumber string `json:"parent_lot_number"`
	ChildLotNumber  string `json:"child_lot_number"`
	Relationship    string `json:"relationship"`
	Quantity        string `json:"quantity"`
	CreatedAt       string `json:"created_at"`
}

// TraceNode represents a single upstream or downstream node in a lot traceability graph.
type TraceNode struct {
	NodeType        string  `json:"node_type"`
	NodeID          string  `json:"node_id"`
	ReferenceNumber *string `json:"reference_number,omitempty"`
	LotNumber       *string `json:"lot_number,omitempty"`
	SerialNumber    *string `json:"serial_number,omitempty"`
	Quantity        string  `json:"quantity"`
	Timestamp       string  `json:"timestamp"`
	EntityName      *string `json:"entity_name,omitempty"`
}

// TraceabilityResult contains bidirectional traceability for a lot.
type TraceabilityResult struct {
	Lot        Lot         `json:"lot"`
	Upstream   []TraceNode `json:"upstream"`
	Downstream []TraceNode `json:"downstream"`
}

// CreateLotInput defines inputs for creating a lot.
type CreateLotInput struct {
	LotNumber         *string `json:"lot_number,omitempty"`
	SKU               string  `json:"sku"`
	Quantity          string  `json:"quantity"`
	ProductionDate    *string `json:"production_date,omitempty"`
	ExpirationDate    *string `json:"expiration_date,omitempty"`
	BestBeforeDate    *string `json:"best_before_date,omitempty"`
	SupplierLot       *string `json:"supplier_lot,omitempty"`
	SupplierID        *string `json:"supplier_id,omitempty"`
	WorkOrderID       *string `json:"work_order_id,omitempty"`
	PurchaseOrderID   *string `json:"purchase_order_id,omitempty"`
	CostPerUnit       *string `json:"cost_per_unit,omitempty"`
	Attributes        any     `json:"attributes,omitempty"`
	Notes             *string `json:"notes,omitempty"`
	InitialLocationID *int32  `json:"initial_location_id,omitempty"`
}

// UpdateLotInput defines partial updates for a lot.
type UpdateLotInput struct {
	Status         *string `json:"status,omitempty"`
	ExpirationDate *string `json:"expiration_date,omitempty"`
	BestBeforeDate *string `json:"best_before_date,omitempty"`
	CostPerUnit    *string `json:"cost_per_unit,omitempty"`
	Attributes     any     `json:"attributes,omitempty"`
	Notes          *string `json:"notes,omitempty"`
}

// AdjustLotInput defines inputs for adjusting a lot's quantity.
type AdjustLotInput struct {
	LotID          string  `json:"lot_id"`
	QuantityChange string  `json:"quantity_change"`
	Reason         string  `json:"reason"`
	ReferenceType  *string `json:"reference_type,omitempty"`
	ReferenceID    *string `json:"reference_id,omitempty"`
	LocationID     *int32  `json:"location_id,omitempty"`
	PerformedBy    *string `json:"performed_by,omitempty"`
}

// ConsumeLotInput defines inputs for consuming stock from a lot.
type ConsumeLotInput struct {
	LotID         string  `json:"lot_id"`
	Quantity      string  `json:"quantity"`
	ReferenceType string  `json:"reference_type"`
	ReferenceID   string  `json:"reference_id"`
	LocationID    *int32  `json:"location_id,omitempty"`
	PerformedBy   *string `json:"performed_by,omitempty"`
}

// ReserveLotInput defines inputs for reserving stock from a lot.
type ReserveLotInput struct {
	LotID            string `json:"lot_id"`
	Quantity         string `json:"quantity"`
	ReferenceType    string `json:"reference_type"`
	ReferenceID      string `json:"reference_id"`
	ExpiresInSeconds *int64 `json:"expires_in_seconds,omitempty"`
}

// TransferLotInput defines inputs for transferring lot stock between locations.
type TransferLotInput struct {
	LotID          string  `json:"lot_id"`
	Quantity       string  `json:"quantity"`
	FromLocationID int32   `json:"from_location_id"`
	ToLocationID   int32   `json:"to_location_id"`
	Reason         *string `json:"reason,omitempty"`
	PerformedBy    *string `json:"performed_by,omitempty"`
}

// SplitLotInput defines inputs for splitting a portion of a lot into a new lot.
type SplitLotInput struct {
	LotID        string  `json:"lot_id"`
	Quantity     string  `json:"quantity"`
	NewLotNumber *string `json:"new_lot_number,omitempty"`
	Reason       *string `json:"reason,omitempty"`
}

// MergeLotsInput defines inputs for merging multiple source lots into one target lot.
type MergeLotsInput struct {
	SourceLotIDs    []string `json:"source_lot_ids"`
	TargetLotNumber *string  `json:"target_lot_number,omitempty"`
	Reason          *string  `json:"reason,omitempty"`
}

// AddLotCertificateInput defines inputs for attaching a compliance certificate to a lot.
type AddLotCertificateInput struct {
	LotID             string  `json:"lot_id"`
	CertificateType   string  `json:"certificate_type,omitempty"`
	CertificateNumber *string `json:"certificate_number,omitempty"`
	DocumentURL       *string `json:"document_url,omitempty"`
	IssuedBy          *string `json:"issued_by,omitempty"`
	IssuedAt          *string `json:"issued_at,omitempty"`
	ExpiresAt         *string `json:"expires_at,omitempty"`
	Notes             *string `json:"notes,omitempty"`
}

// LotFilter filters lot listings and counts.
type LotFilter struct {
	SKU             *string `json:"sku,omitempty"`
	LotNumber       *string `json:"lot_number,omitempty"`
	Status          *string `json:"status,omitempty"`
	SupplierID      *string `json:"supplier_id,omitempty"`
	WorkOrderID     *string `json:"work_order_id,omitempty"`
	PurchaseOrderID *string `json:"purchase_order_id,omitempty"`
	ExpiringBefore  *string `json:"expiring_before,omitempty"`
	ExpiringAfter   *string `json:"expiring_after,omitempty"`
	HasQuantity     *bool   `json:"has_quantity,omitempty"`
	LocationID      *int32  `json:"location_id,omitempty"`
	Limit           *uint32 `json:"limit,omitempty"`
	Offset          *uint32 `json:"offset,omitempty"`
}

// LotsAPI provides lot/batch tracking, FEFO availability, genealogy, certificates, and traceability.
type LotsAPI struct {
	commerce *Commerce
}

// Create creates a new inventory lot.
func (api *LotsAPI) Create(input CreateLotInput) (*Lot, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Lot](C.stateset_lots_create(api.commerce.handle, cJSON))
}

// Get retrieves a lot by ID.
func (api *LotsAPI) Get(id string) (*Lot, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Lot](C.stateset_lots_get(api.commerce.handle, cID))
}

// GetByNumber retrieves a lot by its lot number.
func (api *LotsAPI) GetByNumber(lotNumber string) (*Lot, error) {
	cNum := C.CString(lotNumber)
	defer C.free(unsafe.Pointer(cNum))
	return parseOptionalStorefrontJSON[Lot](C.stateset_lots_get_by_number(api.commerce.handle, cNum))
}

// List lists lots matching the optional filter.
func (api *LotsAPI) List(filter *LotFilter) ([]Lot, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Lot](C.stateset_lots_list(api.commerce.handle, cJSON))
}

// Update updates a lot by ID.
func (api *LotsAPI) Update(id string, input UpdateLotInput) (*Lot, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Lot](C.stateset_lots_update(api.commerce.handle, cID, cJSON))
}

// Delete deletes an unused lot by ID.
func (api *LotsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_lots_delete(api.commerce.handle, cID))
}

// Quarantine places a lot into quarantine with a reason.
func (api *LotsAPI) Quarantine(id, reason string) (*Lot, error) {
	cID := C.CString(id)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[Lot](C.stateset_lots_quarantine(api.commerce.handle, cID, cReason))
}

// ReleaseQuarantine returns a quarantined lot to active status.
func (api *LotsAPI) ReleaseQuarantine(id string) (*Lot, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Lot](C.stateset_lots_release_quarantine(api.commerce.handle, cID))
}

// Adjust applies a signed exact-decimal quantity adjustment to a lot.
func (api *LotsAPI) Adjust(input AdjustLotInput) (*LotTransaction, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[LotTransaction](C.stateset_lots_adjust(api.commerce.handle, cJSON))
}

// Consume consumes exact-decimal quantity from a lot.
func (api *LotsAPI) Consume(input ConsumeLotInput) (*LotTransaction, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[LotTransaction](C.stateset_lots_consume(api.commerce.handle, cJSON))
}

// Reserve reserves exact-decimal quantity from a lot and returns the reservation UUID.
func (api *LotsAPI) Reserve(input ReserveLotInput) (string, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return "", err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2String(C.stateset_lots_reserve(api.commerce.handle, cJSON))
}

// ReleaseReservation releases a lot reservation without consuming stock.
func (api *LotsAPI) ReleaseReservation(reservationID string) error {
	cID := C.CString(reservationID)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_lots_release_reservation(api.commerce.handle, cID))
}

// ConfirmReservation converts a lot reservation into consumption.
func (api *LotsAPI) ConfirmReservation(reservationID string) (*LotTransaction, error) {
	cID := C.CString(reservationID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[LotTransaction](C.stateset_lots_confirm_reservation(api.commerce.handle, cID))
}

// Transfer moves lot quantity between two warehouse locations.
func (api *LotsAPI) Transfer(input TransferLotInput) (*LotTransaction, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[LotTransaction](C.stateset_lots_transfer(api.commerce.handle, cJSON))
}

// Split splits quantity from a source lot into a newly derived child lot.
func (api *LotsAPI) Split(input SplitLotInput) (*Lot, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Lot](C.stateset_lots_split(api.commerce.handle, cJSON))
}

// Merge merges multiple source lots into a single combined lot.
func (api *LotsAPI) Merge(input MergeLotsInput) (*Lot, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Lot](C.stateset_lots_merge(api.commerce.handle, cJSON))
}

// AddCertificate attaches a compliance certificate to a lot.
func (api *LotsAPI) AddCertificate(input AddLotCertificateInput) (*LotCertificate, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[LotCertificate](C.stateset_lots_add_certificate(api.commerce.handle, cJSON))
}

// GetCertificates lists all certificates attached to a lot.
func (api *LotsAPI) GetCertificates(lotID string) ([]LotCertificate, error) {
	cID := C.CString(lotID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[LotCertificate](C.stateset_lots_get_certificates(api.commerce.handle, cID))
}

// DeleteCertificate deletes a lot certificate by certificate ID.
func (api *LotsAPI) DeleteCertificate(certificateID string) error {
	cID := C.CString(certificateID)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_lots_delete_certificate(api.commerce.handle, cID))
}

// GetLocations returns all location balances for a lot.
func (api *LotsAPI) GetLocations(lotID string) ([]LotLocation, error) {
	cID := C.CString(lotID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[LotLocation](C.stateset_lots_get_locations(api.commerce.handle, cID))
}

// GetQuantityAtLocation returns the exact-decimal quantity of a lot at a location (nil if absent).
func (api *LotsAPI) GetQuantityAtLocation(lotID string, locationID int32) (*string, error) {
	cID := C.CString(lotID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[string](C.stateset_lots_get_quantity_at_location(api.commerce.handle, cID, C.int(locationID)))
}

// GetParents returns the parent genealogy links from which this lot was split or merged.
func (api *LotsAPI) GetParents(lotID string) ([]LotGenealogyLink, error) {
	cID := C.CString(lotID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[LotGenealogyLink](C.stateset_lots_get_parents(api.commerce.handle, cID))
}

// GetChildren returns the child genealogy links derived from this lot.
func (api *LotsAPI) GetChildren(lotID string) ([]LotGenealogyLink, error) {
	cID := C.CString(lotID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[LotGenealogyLink](C.stateset_lots_get_children(api.commerce.handle, cID))
}

// GetTransactions returns transaction history for a lot (up to limit records).
func (api *LotsAPI) GetTransactions(lotID string, limit int) ([]LotTransaction, error) {
	cID := C.CString(lotID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[LotTransaction](C.stateset_lots_get_transactions(api.commerce.handle, cID, C.int(limit)))
}

// Trace performs full bidirectional upstream/downstream traceability for a lot.
func (api *LotsAPI) Trace(lotID string) (*TraceabilityResult, error) {
	cID := C.CString(lotID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[TraceabilityResult](C.stateset_lots_trace(api.commerce.handle, cID))
}

// GetExpiringLots returns active lots expiring within the given number of days.
func (api *LotsAPI) GetExpiringLots(days int) ([]Lot, error) {
	return parseStorefrontJSONArray[Lot](C.stateset_lots_get_expiring_lots(api.commerce.handle, C.int(days)))
}

// GetExpiredLots returns lots whose expiration date has passed.
func (api *LotsAPI) GetExpiredLots() ([]Lot, error) {
	return parseStorefrontJSONArray[Lot](C.stateset_lots_get_expired_lots(api.commerce.handle))
}

// ExpireLots sweeps active lots past expiration into expired status and returns the count flipped.
func (api *LotsAPI) ExpireLots() (uint64, error) {
	return parseCoreV2Uint64(C.stateset_lots_expire_lots(api.commerce.handle))
}

// ReleaseExpiredReservations releases lot reservations expired before nowRFC3339 (empty = current UTC time).
func (api *LotsAPI) ReleaseExpiredReservations(nowRFC3339 string) (uint64, error) {
	cNow := C.CString(nowRFC3339)
	defer C.free(unsafe.Pointer(cNow))
	return parseCoreV2Uint64(C.stateset_lots_release_expired_reservations(api.commerce.handle, cNow))
}

// GetAvailableLotsForSKU returns available lots for a SKU in FEFO order.
func (api *LotsAPI) GetAvailableLotsForSKU(sku string) ([]Lot, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSONArray[Lot](C.stateset_lots_get_available_lots_for_sku(api.commerce.handle, cSKU))
}

// Count counts lots matching the optional filter.
func (api *LotsAPI) Count(filter *LotFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_lots_count(api.commerce.handle, cJSON))
}

// CreateBatch creates multiple lots in a single partial-success batch.
func (api *LotsAPI) CreateBatch(inputs []CreateLotInput) (*BatchResult[Lot], error) {
	payload, err := marshalCoreV2JSON(inputs)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BatchResult[Lot]](C.stateset_lots_create_batch(api.commerce.handle, cJSON))
}

// GetBatch retrieves multiple lots by ID list.
func (api *LotsAPI) GetBatch(ids []string) ([]Lot, error) {
	payload, err := marshalCoreV2JSON(ids)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Lot](C.stateset_lots_get_batch(api.commerce.handle, cJSON))
}

// GetActiveLots returns all active lots for a SKU.
func (api *LotsAPI) GetActiveLots(sku string) ([]Lot, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSONArray[Lot](C.stateset_lots_get_active_lots(api.commerce.handle, cSKU))
}

// GetQuarantined returns all lots currently in quarantine.
func (api *LotsAPI) GetQuarantined() ([]Lot, error) {
	return parseStorefrontJSONArray[Lot](C.stateset_lots_get_quarantined(api.commerce.handle))
}

// =============================================================================
// Serial Number Management Models & API
// =============================================================================

// SerialNumber represents a uniquely serialized unit of inventory.
type SerialNumber struct {
	ID                string  `json:"id"`
	Serial            string  `json:"serial"`
	SKU               string  `json:"sku"`
	Status            string  `json:"status"`
	LotID             *string `json:"lot_id,omitempty"`
	LotNumber         *string `json:"lot_number,omitempty"`
	CurrentLocationID *int32  `json:"current_location_id,omitempty"`
	CurrentOwnerID    *string `json:"current_owner_id,omitempty"`
	CurrentOwnerType  *string `json:"current_owner_type,omitempty"`
	WarrantyID        *string `json:"warranty_id,omitempty"`
	ManufacturedAt    *string `json:"manufactured_at,omitempty"`
	ReceivedAt        *string `json:"received_at,omitempty"`
	SoldAt            *string `json:"sold_at,omitempty"`
	ActivatedAt       *string `json:"activated_at,omitempty"`
	LastServiceAt     *string `json:"last_service_at,omitempty"`
	Notes             *string `json:"notes,omitempty"`
	Attributes        any     `json:"attributes,omitempty"`
	CreatedAt         string  `json:"created_at"`
	UpdatedAt         string  `json:"updated_at"`
}

// SerialHistory records a lifecycle event for a serial number.
type SerialHistory struct {
	ID             string  `json:"id"`
	SerialID       string  `json:"serial_id"`
	EventType      string  `json:"event_type"`
	ReferenceType  *string `json:"reference_type,omitempty"`
	ReferenceID    *string `json:"reference_id,omitempty"`
	FromStatus     string  `json:"from_status"`
	ToStatus       string  `json:"to_status"`
	FromLocationID *int32  `json:"from_location_id,omitempty"`
	ToLocationID   *int32  `json:"to_location_id,omitempty"`
	FromOwnerID    *string `json:"from_owner_id,omitempty"`
	ToOwnerID      *string `json:"to_owner_id,omitempty"`
	PerformedBy    *string `json:"performed_by,omitempty"`
	Notes          *string `json:"notes,omitempty"`
	CreatedAt      string  `json:"created_at"`
}

// SerialReservation represents a reservation hold on a specific serial number.
type SerialReservation struct {
	ID            string  `json:"id"`
	SerialID      string  `json:"serial_id"`
	ReferenceType string  `json:"reference_type"`
	ReferenceID   string  `json:"reference_id"`
	ReservedBy    *string `json:"reserved_by,omitempty"`
	ReservedAt    string  `json:"reserved_at"`
	ExpiresAt     *string `json:"expires_at,omitempty"`
	ConfirmedAt   *string `json:"confirmed_at,omitempty"`
	ReleasedAt    *string `json:"released_at,omitempty"`
}

// WarrantyLookupStatus summarizes warranty status during a serial lookup.
type WarrantyLookupStatus struct {
	WarrantyID   string  `json:"warranty_id"`
	IsActive     bool    `json:"is_active"`
	ExpiresAt    *string `json:"expires_at,omitempty"`
	CoverageType *string `json:"coverage_type,omitempty"`
}

// SerialLookupResult aggregates full serial, lot, warranty, and recent history context.
type SerialLookupResult struct {
	Serial         SerialNumber          `json:"serial"`
	ProductName    *string               `json:"product_name,omitempty"`
	Lot            *Lot                  `json:"lot,omitempty"`
	WarrantyStatus *WarrantyLookupStatus `json:"warranty_status,omitempty"`
	RecentHistory  []SerialHistory       `json:"recent_history"`
}

// SerialValidation reports lightweight validation details for a serial string.
type SerialValidation struct {
	IsValid      bool    `json:"is_valid"`
	SerialID     *string `json:"serial_id,omitempty"`
	Status       *string `json:"status,omitempty"`
	SKU          *string `json:"sku,omitempty"`
	ErrorMessage *string `json:"error_message,omitempty"`
}

// CreateSerialNumberInput defines inputs for creating a single serial number.
type CreateSerialNumberInput struct {
	Serial         *string `json:"serial,omitempty"`
	SKU            string  `json:"sku"`
	LotID          *string `json:"lot_id,omitempty"`
	LotNumber      *string `json:"lot_number,omitempty"`
	LocationID     *int32  `json:"location_id,omitempty"`
	ManufacturedAt *string `json:"manufactured_at,omitempty"`
	Notes          *string `json:"notes,omitempty"`
	Attributes     any     `json:"attributes,omitempty"`
}

// CreateSerialNumbersBulkInput defines inputs for bulk serial generation.
type CreateSerialNumbersBulkInput struct {
	SKU            string  `json:"sku"`
	Quantity       int32   `json:"quantity"`
	Prefix         *string `json:"prefix,omitempty"`
	LotID          *string `json:"lot_id,omitempty"`
	LotNumber      *string `json:"lot_number,omitempty"`
	LocationID     *int32  `json:"location_id,omitempty"`
	ManufacturedAt *string `json:"manufactured_at,omitempty"`
}

// UpdateSerialNumberInput defines partial updates for a serial number.
type UpdateSerialNumberInput struct {
	Status     *string `json:"status,omitempty"`
	LocationID *int32  `json:"location_id,omitempty"`
	LotID      *string `json:"lot_id,omitempty"`
	WarrantyID *string `json:"warranty_id,omitempty"`
	Notes      *string `json:"notes,omitempty"`
	Attributes any     `json:"attributes,omitempty"`
}

// ChangeSerialStatusInput transitions a serial number status with audit context.
type ChangeSerialStatusInput struct {
	SerialID      string  `json:"serial_id"`
	NewStatus     string  `json:"new_status"`
	ReferenceType *string `json:"reference_type,omitempty"`
	ReferenceID   *string `json:"reference_id,omitempty"`
	LocationID    *int32  `json:"location_id,omitempty"`
	OwnerID       *string `json:"owner_id,omitempty"`
	OwnerType     *string `json:"owner_type,omitempty"`
	PerformedBy   *string `json:"performed_by,omitempty"`
	Notes         *string `json:"notes,omitempty"`
}

// ReserveSerialNumberInput defines inputs for reserving a specific serial number.
type ReserveSerialNumberInput struct {
	SerialID         string  `json:"serial_id"`
	ReferenceType    string  `json:"reference_type"`
	ReferenceID      string  `json:"reference_id"`
	ReservedBy       *string `json:"reserved_by,omitempty"`
	ExpiresInSeconds *int64  `json:"expires_in_seconds,omitempty"`
}

// TransferSerialOwnershipInput defines inputs for transferring serial ownership.
type TransferSerialOwnershipInput struct {
	SerialID      string  `json:"serial_id"`
	NewOwnerID    string  `json:"new_owner_id"`
	NewOwnerType  string  `json:"new_owner_type"`
	ReferenceType *string `json:"reference_type,omitempty"`
	ReferenceID   *string `json:"reference_id,omitempty"`
	Notes         *string `json:"notes,omitempty"`
}

// MoveSerialInput defines inputs for moving a serial number to a new location.
type MoveSerialInput struct {
	SerialID     string  `json:"serial_id"`
	ToLocationID int32   `json:"to_location_id"`
	PerformedBy  *string `json:"performed_by,omitempty"`
	Notes        *string `json:"notes,omitempty"`
}

// SerialFilter filters serial number listings and counts.
type SerialFilter struct {
	Serial             *string  `json:"serial,omitempty"`
	SerialPrefix       *string  `json:"serial_prefix,omitempty"`
	SKU                *string  `json:"sku,omitempty"`
	Status             *string  `json:"status,omitempty"`
	Statuses           []string `json:"statuses,omitempty"`
	LotID              *string  `json:"lot_id,omitempty"`
	LotNumber          *string  `json:"lot_number,omitempty"`
	LocationID         *int32   `json:"location_id,omitempty"`
	OwnerID            *string  `json:"owner_id,omitempty"`
	OwnerType          *string  `json:"owner_type,omitempty"`
	WarrantyID         *string  `json:"warranty_id,omitempty"`
	HasWarranty        *bool    `json:"has_warranty,omitempty"`
	ManufacturedAfter  *string  `json:"manufactured_after,omitempty"`
	ManufacturedBefore *string  `json:"manufactured_before,omitempty"`
	SoldAfter          *string  `json:"sold_after,omitempty"`
	SoldBefore         *string  `json:"sold_before,omitempty"`
	Limit              *uint32  `json:"limit,omitempty"`
	Offset             *uint32  `json:"offset,omitempty"`
}

// SerialHistoryFilter filters serial lifecycle event history queries.
type SerialHistoryFilter struct {
	SerialID      *string `json:"serial_id,omitempty"`
	EventType     *string `json:"event_type,omitempty"`
	ReferenceType *string `json:"reference_type,omitempty"`
	FromDate      *string `json:"from_date,omitempty"`
	ToDate        *string `json:"to_date,omitempty"`
	Limit         *uint32 `json:"limit,omitempty"`
	Offset        *uint32 `json:"offset,omitempty"`
}

// SerialsAPI provides individual unit serial number lifecycle and traceability operations.
type SerialsAPI struct {
	commerce *Commerce
}

// Create creates a single serial number.
func (api *SerialsAPI) Create(input CreateSerialNumberInput) (*SerialNumber, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_create(api.commerce.handle, cJSON))
}

// CreateBulk generates multiple serial numbers in bulk.
func (api *SerialsAPI) CreateBulk(input CreateSerialNumbersBulkInput) ([]SerialNumber, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[SerialNumber](C.stateset_serials_create_bulk(api.commerce.handle, cJSON))
}

// Get retrieves a serial number by ID.
func (api *SerialsAPI) Get(id string) (*SerialNumber, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[SerialNumber](C.stateset_serials_get(api.commerce.handle, cID))
}

// GetBySerial retrieves a serial number record by its serial string.
func (api *SerialsAPI) GetBySerial(serial string) (*SerialNumber, error) {
	cSerial := C.CString(serial)
	defer C.free(unsafe.Pointer(cSerial))
	return parseOptionalStorefrontJSON[SerialNumber](C.stateset_serials_get_by_serial(api.commerce.handle, cSerial))
}

// List lists serial numbers matching the optional filter.
func (api *SerialsAPI) List(filter *SerialFilter) ([]SerialNumber, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[SerialNumber](C.stateset_serials_list(api.commerce.handle, cJSON))
}

// Update updates a serial number by ID.
func (api *SerialsAPI) Update(id string, input UpdateSerialNumberInput) (*SerialNumber, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_update(api.commerce.handle, cID, cJSON))
}

// Delete deletes an unused serial number by ID.
func (api *SerialsAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_serials_delete(api.commerce.handle, cID))
}

// ChangeStatus transitions a serial number to a new status with full tracking.
func (api *SerialsAPI) ChangeStatus(input ChangeSerialStatusInput) (*SerialNumber, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_change_status(api.commerce.handle, cJSON))
}

// MarkSold marks a serial number as sold to a customer (optional orderID).
func (api *SerialsAPI) MarkSold(id, customerID string, orderID *string) (*SerialNumber, error) {
	cID := C.CString(id)
	cCust := C.CString(customerID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cCust))
	order := ""
	if orderID != nil {
		order = *orderID
	}
	cOrder := C.CString(order)
	defer C.free(unsafe.Pointer(cOrder))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_mark_sold(api.commerce.handle, cID, cCust, cOrder))
}

// MarkShipped marks a serial number as shipped under a shipment ID.
func (api *SerialsAPI) MarkShipped(id, shipmentID string) (*SerialNumber, error) {
	cID := C.CString(id)
	cShip := C.CString(shipmentID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cShip))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_mark_shipped(api.commerce.handle, cID, cShip))
}

// MarkReturned marks a serial number as returned under a return ID.
func (api *SerialsAPI) MarkReturned(id, returnID string) (*SerialNumber, error) {
	cID := C.CString(id)
	cRet := C.CString(returnID)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cRet))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_mark_returned(api.commerce.handle, cID, cRet))
}

// Activate records activation on a serial number.
func (api *SerialsAPI) Activate(id string) (*SerialNumber, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_activate(api.commerce.handle, cID))
}

// Quarantine places a serial number into quarantine.
func (api *SerialsAPI) Quarantine(id, reason string) (*SerialNumber, error) {
	cID := C.CString(id)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_quarantine(api.commerce.handle, cID, cReason))
}

// ReleaseQuarantine returns a quarantined serial number to available status.
func (api *SerialsAPI) ReleaseQuarantine(id string) (*SerialNumber, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_release_quarantine(api.commerce.handle, cID))
}

// QuarantineForLot quarantines all available/reserved serials belonging to a lot.
func (api *SerialsAPI) QuarantineForLot(lotID, reason string) (uint64, error) {
	cLot := C.CString(lotID)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cLot))
	defer C.free(unsafe.Pointer(cReason))
	return parseCoreV2Uint64(C.stateset_serials_quarantine_for_lot(api.commerce.handle, cLot, cReason))
}

// ReleaseQuarantineForLot releases all quarantined serials belonging to a lot back to available.
func (api *SerialsAPI) ReleaseQuarantineForLot(lotID string) (uint64, error) {
	cLot := C.CString(lotID)
	defer C.free(unsafe.Pointer(cLot))
	return parseCoreV2Uint64(C.stateset_serials_release_quarantine_for_lot(api.commerce.handle, cLot))
}

// Scrap permanently scraps a serial number with a reason.
func (api *SerialsAPI) Scrap(id, reason string) (*SerialNumber, error) {
	cID := C.CString(id)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_scrap(api.commerce.handle, cID, cReason))
}

// Reserve reserves a serial number for an order or reference.
func (api *SerialsAPI) Reserve(input ReserveSerialNumberInput) (*SerialReservation, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SerialReservation](C.stateset_serials_reserve(api.commerce.handle, cJSON))
}

// ReleaseReservation releases a serial reservation.
func (api *SerialsAPI) ReleaseReservation(reservationID string) error {
	cID := C.CString(reservationID)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_serials_release_reservation(api.commerce.handle, cID))
}

// ConfirmReservation confirms an open serial reservation.
func (api *SerialsAPI) ConfirmReservation(reservationID string) error {
	cID := C.CString(reservationID)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_serials_confirm_reservation(api.commerce.handle, cID))
}

// GetReservation retrieves a serial reservation by ID.
func (api *SerialsAPI) GetReservation(reservationID string) (*SerialReservation, error) {
	cID := C.CString(reservationID)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[SerialReservation](C.stateset_serials_get_reservation(api.commerce.handle, cID))
}

// ReleaseExpiredReservations sweeps serial reservations expired before nowRFC3339 (empty = current UTC time).
func (api *SerialsAPI) ReleaseExpiredReservations(nowRFC3339 string) (uint64, error) {
	cNow := C.CString(nowRFC3339)
	defer C.free(unsafe.Pointer(cNow))
	return parseCoreV2Uint64(C.stateset_serials_release_expired_reservations(api.commerce.handle, cNow))
}

// MoveSerial moves a serial number to a new location.
func (api *SerialsAPI) MoveSerial(input MoveSerialInput) (*SerialNumber, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_move_serial(api.commerce.handle, cJSON))
}

// TransferOwnership transfers ownership of a serial number.
func (api *SerialsAPI) TransferOwnership(input TransferSerialOwnershipInput) (*SerialNumber, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[SerialNumber](C.stateset_serials_transfer_ownership(api.commerce.handle, cJSON))
}

// GetHistory returns lifecycle history events for a serial number.
func (api *SerialsAPI) GetHistory(serialID string, filter *SerialHistoryFilter) ([]SerialHistory, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cID := C.CString(serialID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[SerialHistory](C.stateset_serials_get_history(api.commerce.handle, cID, cJSON))
}

// Lookup performs a rich lookup of a serial number including lot, warranty, and recent history.
func (api *SerialsAPI) Lookup(serial string) (*SerialLookupResult, error) {
	cSerial := C.CString(serial)
	defer C.free(unsafe.Pointer(cSerial))
	return parseOptionalStorefrontJSON[SerialLookupResult](C.stateset_serials_lookup(api.commerce.handle, cSerial))
}

// Validate validates a serial number string.
func (api *SerialsAPI) Validate(serial string) (*SerialValidation, error) {
	cSerial := C.CString(serial)
	defer C.free(unsafe.Pointer(cSerial))
	return parseStorefrontJSON[SerialValidation](C.stateset_serials_validate(api.commerce.handle, cSerial))
}

// GetAvailable returns available serial numbers for a SKU up to limit.
func (api *SerialsAPI) GetAvailable(sku string, limit int) ([]SerialNumber, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSONArray[SerialNumber](C.stateset_serials_get_available(api.commerce.handle, cSKU, C.int(limit)))
}

// GetForLot returns all serial numbers linked to a lot ID.
func (api *SerialsAPI) GetForLot(lotID string) ([]SerialNumber, error) {
	cLot := C.CString(lotID)
	defer C.free(unsafe.Pointer(cLot))
	return parseStorefrontJSONArray[SerialNumber](C.stateset_serials_get_for_lot(api.commerce.handle, cLot))
}

// GetForCustomer returns all serial numbers owned by a customer ID.
func (api *SerialsAPI) GetForCustomer(customerID string) ([]SerialNumber, error) {
	cCust := C.CString(customerID)
	defer C.free(unsafe.Pointer(cCust))
	return parseStorefrontJSONArray[SerialNumber](C.stateset_serials_get_for_customer(api.commerce.handle, cCust))
}

// Count counts serial numbers matching the optional filter.
func (api *SerialsAPI) Count(filter *SerialFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_serials_count(api.commerce.handle, cJSON))
}

// CreateBatch creates multiple serial numbers in a single partial-success batch.
func (api *SerialsAPI) CreateBatch(inputs []CreateSerialNumberInput) (*BatchResult[SerialNumber], error) {
	payload, err := marshalCoreV2JSON(inputs)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BatchResult[SerialNumber]](C.stateset_serials_create_batch(api.commerce.handle, cJSON))
}

// GetBatch retrieves multiple serial numbers by ID list.
func (api *SerialsAPI) GetBatch(ids []string) ([]SerialNumber, error) {
	payload, err := marshalCoreV2JSON(ids)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[SerialNumber](C.stateset_serials_get_batch(api.commerce.handle, cJSON))
}

// GetBatchBySerial retrieves multiple serial numbers by serial string list.
func (api *SerialsAPI) GetBatchBySerial(serials []string) ([]SerialNumber, error) {
	payload, err := marshalCoreV2JSON(serials)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[SerialNumber](C.stateset_serials_get_batch_by_serial(api.commerce.handle, cJSON))
}

// IsAvailable reports whether a serial number exists and is currently available for sale.
func (api *SerialsAPI) IsAvailable(serial string) (bool, error) {
	cSerial := C.CString(serial)
	defer C.free(unsafe.Pointer(cSerial))
	return parseCoreV2Bool(C.stateset_serials_is_available(api.commerce.handle, cSerial))
}

// CanShip reports whether a serial number exists and may transition to shipped.
func (api *SerialsAPI) CanShip(serial string) (bool, error) {
	cSerial := C.CString(serial)
	defer C.free(unsafe.Pointer(cSerial))
	return parseCoreV2Bool(C.stateset_serials_can_ship(api.commerce.handle, cSerial))
}

// =============================================================================
// Cost Accounting Models & API (Exact-Decimal Money & Quantities)
// =============================================================================

// CogsRow represents per-SKU revenue, COGS, and gross margin in a TransactionCogsReport.
type CogsRow struct {
	SKU         string `json:"sku"`
	Quantity    string `json:"quantity"`
	Revenue     string `json:"revenue"`
	COGS        string `json:"cogs"`
	GrossMargin string `json:"gross_margin"`
}

// TransactionCogsReport summarizes recognized revenue, COGS, and margin over an inclusive date window.
type TransactionCogsReport struct {
	From           string    `json:"from"`
	To             string    `json:"to"`
	Rows           []CogsRow `json:"rows"`
	TotalRevenue   string    `json:"total_revenue"`
	TotalCOGS      string    `json:"total_cogs"`
	GrossMargin    string    `json:"gross_margin"`
	GrossMarginPct string    `json:"gross_margin_pct"`
}

// ZeroCostLine flags a sold SKU recorded at zero cost.
type ZeroCostLine struct {
	SKU string `json:"sku"`
}

// ZeroValuationItem flags on-hand inventory carrying zero valuation.
type ZeroValuationItem struct {
	SKU      string `json:"sku"`
	Quantity string `json:"quantity"`
}

// CloseBooksReport summarizes period-close costing readiness checks.
type CloseBooksReport struct {
	ZeroCostLines      []ZeroCostLine      `json:"zero_cost_lines"`
	ZeroValuationItems []ZeroValuationItem `json:"zero_valuation_items"`
	ZeroCostCount      uint64              `json:"zero_cost_count"`
	ZeroValuationCount uint64              `json:"zero_valuation_count"`
	IsReady            bool                `json:"is_ready"`
}

// ItemCost represents the standard/average/last cost master record for a SKU.
type ItemCost struct {
	ID            string `json:"id"`
	SKU           string `json:"sku"`
	CostMethod    string `json:"cost_method"`
	StandardCost  string `json:"standard_cost"`
	AverageCost   string `json:"average_cost"`
	LastCost      string `json:"last_cost"`
	MaterialCost  string `json:"material_cost"`
	LaborCost     string `json:"labor_cost"`
	OverheadCost  string `json:"overhead_cost"`
	Currency      string `json:"currency"`
	EffectiveDate string `json:"effective_date"`
	CreatedAt     string `json:"created_at"`
	UpdatedAt     string `json:"updated_at"`
}

// SetItemCostInput defines exact-decimal inputs for setting or updating an item's cost master.
type SetItemCostInput struct {
	SKU          string  `json:"sku"`
	CostMethod   *string `json:"cost_method,omitempty"`
	StandardCost *string `json:"standard_cost,omitempty"`
	MaterialCost *string `json:"material_cost,omitempty"`
	LaborCost    *string `json:"labor_cost,omitempty"`
	OverheadCost *string `json:"overhead_cost,omitempty"`
	Currency     *string `json:"currency,omitempty"`
}

// ItemCostFilter filters item cost listings.
type ItemCostFilter struct {
	SKU        *string `json:"sku,omitempty"`
	CostMethod *string `json:"cost_method,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// CostLayer represents a FIFO/LIFO inventory cost layer.
type CostLayer struct {
	ID                string  `json:"id"`
	SKU               string  `json:"sku"`
	LayerDate         string  `json:"layer_date"`
	Quantity          string  `json:"quantity"`
	RemainingQuantity string  `json:"remaining_quantity"`
	UnitCost          string  `json:"unit_cost"`
	TotalCost         string  `json:"total_cost"`
	SourceType        string  `json:"source_type"`
	SourceID          *string `json:"source_id,omitempty"`
	LotID             *string `json:"lot_id,omitempty"`
	LocationID        *int32  `json:"location_id,omitempty"`
	CreatedAt         string  `json:"created_at"`
}

// CreateCostLayerInput defines exact-decimal inputs for creating a FIFO/LIFO cost layer.
type CreateCostLayerInput struct {
	SKU        string  `json:"sku"`
	Quantity   string  `json:"quantity"`
	UnitCost   string  `json:"unit_cost"`
	SourceType string  `json:"source_type,omitempty"`
	SourceID   *string `json:"source_id,omitempty"`
	LotID      *string `json:"lot_id,omitempty"`
	LocationID *int32  `json:"location_id,omitempty"`
}

// CostLayerFilter filters cost layer listings.
type CostLayerFilter struct {
	SKU          *string `json:"sku,omitempty"`
	SourceType   *string `json:"source_type,omitempty"`
	HasRemaining *bool   `json:"has_remaining,omitempty"`
	FromDate     *string `json:"from_date,omitempty"`
	ToDate       *string `json:"to_date,omitempty"`
	Limit        *uint32 `json:"limit,omitempty"`
	Offset       *uint32 `json:"offset,omitempty"`
}

// IssueCostLayersInput defines inputs for FIFO or LIFO cost layer relief.
type IssueCostLayersInput struct {
	SKU           string  `json:"sku"`
	Quantity      string  `json:"quantity"`
	ReferenceType *string `json:"reference_type,omitempty"`
	ReferenceID   *string `json:"reference_id,omitempty"`
	Notes         *string `json:"notes,omitempty"`
}

// CostTransaction records a cost movement against inventory or cost layers.
type CostTransaction struct {
	ID              string  `json:"id"`
	SKU             string  `json:"sku"`
	TransactionType string  `json:"transaction_type"`
	Quantity        string  `json:"quantity"`
	UnitCost        string  `json:"unit_cost"`
	TotalCost       string  `json:"total_cost"`
	LayerID         *string `json:"layer_id,omitempty"`
	ReferenceType   *string `json:"reference_type,omitempty"`
	ReferenceID     *string `json:"reference_id,omitempty"`
	Notes           *string `json:"notes,omitempty"`
	CreatedAt       string  `json:"created_at"`
}

// RecordCostTransactionInput defines exact-decimal inputs for recording a cost transaction.
type RecordCostTransactionInput struct {
	SKU             string  `json:"sku"`
	TransactionType string  `json:"transaction_type,omitempty"`
	Quantity        string  `json:"quantity"`
	UnitCost        string  `json:"unit_cost"`
	LayerID         *string `json:"layer_id,omitempty"`
	ReferenceType   *string `json:"reference_type,omitempty"`
	ReferenceID     *string `json:"reference_id,omitempty"`
	Notes           *string `json:"notes,omitempty"`
}

// CostTransactionFilter filters cost transaction listings.
type CostTransactionFilter struct {
	SKU             *string `json:"sku,omitempty"`
	TransactionType *string `json:"transaction_type,omitempty"`
	FromDate        *string `json:"from_date,omitempty"`
	ToDate          *string `json:"to_date,omitempty"`
	Limit           *uint32 `json:"limit,omitempty"`
	Offset          *uint32 `json:"offset,omitempty"`
}

// CostVariance records a variance between standard and actual cost.
type CostVariance struct {
	ID              string  `json:"id"`
	SKU             string  `json:"sku"`
	VarianceType    string  `json:"variance_type"`
	VarianceDate    string  `json:"variance_date"`
	StandardCost    string  `json:"standard_cost"`
	ActualCost      string  `json:"actual_cost"`
	VarianceAmount  string  `json:"variance_amount"`
	VariancePercent string  `json:"variance_percent"`
	Quantity        string  `json:"quantity"`
	TotalVariance   string  `json:"total_variance"`
	ReferenceType   *string `json:"reference_type,omitempty"`
	ReferenceID     *string `json:"reference_id,omitempty"`
	Notes           *string `json:"notes,omitempty"`
	CreatedAt       string  `json:"created_at"`
}

// RecordCostVarianceInput defines exact-decimal inputs for recording a cost variance.
type RecordCostVarianceInput struct {
	SKU           string  `json:"sku"`
	VarianceType  string  `json:"variance_type,omitempty"`
	StandardCost  string  `json:"standard_cost"`
	ActualCost    string  `json:"actual_cost"`
	Quantity      string  `json:"quantity"`
	ReferenceType *string `json:"reference_type,omitempty"`
	ReferenceID   *string `json:"reference_id,omitempty"`
	Notes         *string `json:"notes,omitempty"`
}

// CostVarianceFilter filters cost variance listings.
type CostVarianceFilter struct {
	SKU          *string `json:"sku,omitempty"`
	VarianceType *string `json:"variance_type,omitempty"`
	FromDate     *string `json:"from_date,omitempty"`
	ToDate       *string `json:"to_date,omitempty"`
	Limit        *uint32 `json:"limit,omitempty"`
	Offset       *uint32 `json:"offset,omitempty"`
}

// CostAdjustment represents a standard-cost or revaluation adjustment workflow record.
type CostAdjustment struct {
	ID               string  `json:"id"`
	AdjustmentNumber string  `json:"adjustment_number"`
	SKU              string  `json:"sku"`
	AdjustmentType   string  `json:"adjustment_type"`
	PreviousCost     string  `json:"previous_cost"`
	NewCost          string  `json:"new_cost"`
	AdjustmentAmount string  `json:"adjustment_amount"`
	Reason           string  `json:"reason"`
	ApprovedBy       *string `json:"approved_by,omitempty"`
	ApprovedAt       *string `json:"approved_at,omitempty"`
	Status           string  `json:"status"`
	CreatedBy        *string `json:"created_by,omitempty"`
	CreatedAt        string  `json:"created_at"`
}

// CreateCostAdjustmentInput defines inputs for creating a cost adjustment request.
type CreateCostAdjustmentInput struct {
	SKU            string  `json:"sku"`
	AdjustmentType string  `json:"adjustment_type,omitempty"`
	NewCost        string  `json:"new_cost"`
	Reason         string  `json:"reason"`
	CreatedBy      *string `json:"created_by,omitempty"`
}

// CostAdjustmentFilter filters cost adjustment listings.
type CostAdjustmentFilter struct {
	SKU            *string `json:"sku,omitempty"`
	Status         *string `json:"status,omitempty"`
	AdjustmentType *string `json:"adjustment_type,omitempty"`
	FromDate       *string `json:"from_date,omitempty"`
	ToDate         *string `json:"to_date,omitempty"`
	Limit          *uint32 `json:"limit,omitempty"`
	Offset         *uint32 `json:"offset,omitempty"`
}

// CostRollup represents a BOM-based manufactured cost rollup calculation.
type CostRollup struct {
	ID           string  `json:"id"`
	SKU          string  `json:"sku"`
	BOMID        *string `json:"bom_id,omitempty"`
	RollupDate   string  `json:"rollup_date"`
	MaterialCost string  `json:"material_cost"`
	LaborCost    string  `json:"labor_cost"`
	OverheadCost string  `json:"overhead_cost"`
	TotalCost    string  `json:"total_cost"`
	PreviousCost string  `json:"previous_cost"`
	CostChange   string  `json:"cost_change"`
	CreatedAt    string  `json:"created_at"`
}

// InventoryValuation summarizes total store inventory value under a costing method.
type InventoryValuation struct {
	TotalQuantity   string `json:"total_quantity"`
	TotalValue      string `json:"total_value"`
	AverageUnitCost string `json:"average_unit_cost"`
	ValuationMethod string `json:"valuation_method"`
	AsOfDate        string `json:"as_of_date"`
}

// SkuCostSummary summarizes on-hand quantity, costs, value, and YTD variance for a SKU.
type SkuCostSummary struct {
	SKU            string `json:"sku"`
	QuantityOnHand string `json:"quantity_on_hand"`
	StandardCost   string `json:"standard_cost"`
	AverageCost    string `json:"average_cost"`
	TotalValue     string `json:"total_value"`
	VarianceYTD    string `json:"variance_ytd"`
}

// CostAccountingAPI provides exact-decimal inventory costing, FIFO/LIFO layers, variances, rollups, and valuation.
type CostAccountingAPI struct {
	commerce *Commerce
}

// TransactionCOGS computes recognized revenue, COGS, and margin over an inclusive YYYY-MM-DD date window.
func (api *CostAccountingAPI) TransactionCOGS(fromDate, toDate string) (*TransactionCogsReport, error) {
	cFrom := C.CString(fromDate)
	cTo := C.CString(toDate)
	defer C.free(unsafe.Pointer(cFrom))
	defer C.free(unsafe.Pointer(cTo))
	return parseStorefrontJSON[TransactionCogsReport](C.stateset_costing_transaction_cogs(api.commerce.handle, cFrom, cTo))
}

// CloseBooksCheck inspects stored sales and inventory for zero-cost or zero-valuation anomalies.
func (api *CostAccountingAPI) CloseBooksCheck() (*CloseBooksReport, error) {
	return parseStorefrontJSON[CloseBooksReport](C.stateset_costing_close_books_check(api.commerce.handle))
}

// GetItemCost retrieves the cost master record for a SKU.
func (api *CostAccountingAPI) GetItemCost(sku string) (*ItemCost, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseOptionalStorefrontJSON[ItemCost](C.stateset_costing_get_item_cost(api.commerce.handle, cSKU))
}

// SetItemCost creates or updates the cost master record for a SKU.
func (api *CostAccountingAPI) SetItemCost(input SetItemCostInput) (*ItemCost, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ItemCost](C.stateset_costing_set_item_cost(api.commerce.handle, cJSON))
}

// ListItemCosts lists item cost master records matching the optional filter.
func (api *CostAccountingAPI) ListItemCosts(filter *ItemCostFilter) ([]ItemCost, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[ItemCost](C.stateset_costing_list_item_costs(api.commerce.handle, cJSON))
}

// UpdateAverageCost recalculates weighted average cost after receiving exact-decimal quantity at unitCost.
func (api *CostAccountingAPI) UpdateAverageCost(sku, quantity, unitCost string) (*ItemCost, error) {
	cSKU := C.CString(sku)
	cQty := C.CString(quantity)
	cCost := C.CString(unitCost)
	defer C.free(unsafe.Pointer(cSKU))
	defer C.free(unsafe.Pointer(cQty))
	defer C.free(unsafe.Pointer(cCost))
	return parseStorefrontJSON[ItemCost](C.stateset_costing_update_average_cost(api.commerce.handle, cSKU, cQty, cCost))
}

// UpdateLastCost updates the last purchase unit cost for a SKU.
func (api *CostAccountingAPI) UpdateLastCost(sku, unitCost string) (*ItemCost, error) {
	cSKU := C.CString(sku)
	cCost := C.CString(unitCost)
	defer C.free(unsafe.Pointer(cSKU))
	defer C.free(unsafe.Pointer(cCost))
	return parseStorefrontJSON[ItemCost](C.stateset_costing_update_last_cost(api.commerce.handle, cSKU, cCost))
}

// CreateCostLayer creates a FIFO/LIFO inventory cost layer.
func (api *CostAccountingAPI) CreateCostLayer(input CreateCostLayerInput) (*CostLayer, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CostLayer](C.stateset_costing_create_cost_layer(api.commerce.handle, cJSON))
}

// GetCostLayer retrieves a cost layer by ID.
func (api *CostAccountingAPI) GetCostLayer(id string) (*CostLayer, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CostLayer](C.stateset_costing_get_cost_layer(api.commerce.handle, cID))
}

// ListCostLayers lists cost layers matching the optional filter.
func (api *CostAccountingAPI) ListCostLayers(filter *CostLayerFilter) ([]CostLayer, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CostLayer](C.stateset_costing_list_cost_layers(api.commerce.handle, cJSON))
}

// IssueFIFO relieves inventory cost layers in First-In-First-Out order.
func (api *CostAccountingAPI) IssueFIFO(input IssueCostLayersInput) ([]CostTransaction, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CostTransaction](C.stateset_costing_issue_fifo(api.commerce.handle, cJSON))
}

// IssueLIFO relieves inventory cost layers in Last-In-First-Out order.
func (api *CostAccountingAPI) IssueLIFO(input IssueCostLayersInput) ([]CostTransaction, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CostTransaction](C.stateset_costing_issue_lifo(api.commerce.handle, cJSON))
}

// GetLayersRemaining returns the exact-decimal total remaining quantity across cost layers for a SKU.
func (api *CostAccountingAPI) GetLayersRemaining(sku string) (string, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseCoreV2String(C.stateset_costing_get_layers_remaining(api.commerce.handle, cSKU))
}

// RecordCostTransaction records a manual or system cost movement transaction.
func (api *CostAccountingAPI) RecordCostTransaction(input RecordCostTransactionInput) (*CostTransaction, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CostTransaction](C.stateset_costing_record_cost_transaction(api.commerce.handle, cJSON))
}

// ListCostTransactions lists cost transactions matching the optional filter.
func (api *CostAccountingAPI) ListCostTransactions(filter *CostTransactionFilter) ([]CostTransaction, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CostTransaction](C.stateset_costing_list_cost_transactions(api.commerce.handle, cJSON))
}

// RecordVariance records a standard vs. actual cost variance.
func (api *CostAccountingAPI) RecordVariance(input RecordCostVarianceInput) (*CostVariance, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CostVariance](C.stateset_costing_record_variance(api.commerce.handle, cJSON))
}

// ListVariances lists cost variances matching the optional filter.
func (api *CostAccountingAPI) ListVariances(filter *CostVarianceFilter) ([]CostVariance, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CostVariance](C.stateset_costing_list_variances(api.commerce.handle, cJSON))
}

// GetVarianceSummary returns the exact-decimal total variance across an RFC3339 timestamp range.
func (api *CostAccountingAPI) GetVarianceSummary(fromRFC3339, toRFC3339 string) (string, error) {
	cFrom := C.CString(fromRFC3339)
	cTo := C.CString(toRFC3339)
	defer C.free(unsafe.Pointer(cFrom))
	defer C.free(unsafe.Pointer(cTo))
	return parseCoreV2String(C.stateset_costing_get_variance_summary(api.commerce.handle, cFrom, cTo))
}

// CreateAdjustment creates a pending cost adjustment request.
func (api *CostAccountingAPI) CreateAdjustment(input CreateCostAdjustmentInput) (*CostAdjustment, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CostAdjustment](C.stateset_costing_create_adjustment(api.commerce.handle, cJSON))
}

// GetAdjustment retrieves a cost adjustment by ID.
func (api *CostAccountingAPI) GetAdjustment(id string) (*CostAdjustment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CostAdjustment](C.stateset_costing_get_adjustment(api.commerce.handle, cID))
}

// ListAdjustments lists cost adjustments matching the optional filter.
func (api *CostAccountingAPI) ListAdjustments(filter *CostAdjustmentFilter) ([]CostAdjustment, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CostAdjustment](C.stateset_costing_list_adjustments(api.commerce.handle, cJSON))
}

// ApproveAdjustment approves a pending cost adjustment.
func (api *CostAccountingAPI) ApproveAdjustment(id, approvedBy string) (*CostAdjustment, error) {
	cID := C.CString(id)
	cBy := C.CString(approvedBy)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cBy))
	return parseStorefrontJSON[CostAdjustment](C.stateset_costing_approve_adjustment(api.commerce.handle, cID, cBy))
}

// ApplyAdjustment applies an approved cost adjustment to the item's cost record.
func (api *CostAccountingAPI) ApplyAdjustment(id string) (*CostAdjustment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[CostAdjustment](C.stateset_costing_apply_adjustment(api.commerce.handle, cID))
}

// RejectAdjustment rejects a pending cost adjustment.
func (api *CostAccountingAPI) RejectAdjustment(id string) (*CostAdjustment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[CostAdjustment](C.stateset_costing_reject_adjustment(api.commerce.handle, cID))
}

// CalculateRollup calculates a BOM-based cost rollup for a manufactured SKU (optional bomID).
func (api *CostAccountingAPI) CalculateRollup(sku string, bomID *string) (*CostRollup, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	bom := ""
	if bomID != nil {
		bom = *bomID
	}
	cBOM := C.CString(bom)
	defer C.free(unsafe.Pointer(cBOM))
	return parseStorefrontJSON[CostRollup](C.stateset_costing_calculate_rollup(api.commerce.handle, cSKU, cBOM))
}

// GetRollup retrieves the latest cost rollup for a SKU.
func (api *CostAccountingAPI) GetRollup(sku string) (*CostRollup, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseOptionalStorefrontJSON[CostRollup](C.stateset_costing_get_rollup(api.commerce.handle, cSKU))
}

// GetInventoryValuation calculates inventory valuation using the given cost method ("average", "fifo", "lifo", "standard", "specific").
func (api *CostAccountingAPI) GetInventoryValuation(costMethod string) (*InventoryValuation, error) {
	cMethod := C.CString(costMethod)
	defer C.free(unsafe.Pointer(cMethod))
	return parseStorefrontJSON[InventoryValuation](C.stateset_costing_get_inventory_valuation(api.commerce.handle, cMethod))
}

// GetSKUCostSummary returns on-hand quantity, costs, total value, and YTD variance for a SKU.
func (api *CostAccountingAPI) GetSKUCostSummary(sku string) (*SkuCostSummary, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseOptionalStorefrontJSON[SkuCostSummary](C.stateset_costing_get_sku_cost_summary(api.commerce.handle, cSKU))
}

// GetTotalInventoryValue returns the exact-decimal total inventory valuation across all SKUs.
func (api *CostAccountingAPI) GetTotalInventoryValue() (string, error) {
	return parseCoreV2String(C.stateset_costing_get_total_inventory_value(api.commerce.handle))
}
