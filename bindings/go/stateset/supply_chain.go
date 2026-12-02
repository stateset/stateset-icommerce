package stateset

/*
#include <stdlib.h>

typedef void* StateSetHandle;

// Purchase Orders & Suppliers v2 API
extern char* stateset_po_v2_get_supplier_by_code(StateSetHandle handle, const char* code);
extern char* stateset_po_v2_update_supplier(StateSetHandle handle, const char* id, const char* input_json);
extern int stateset_po_v2_delete_supplier(StateSetHandle handle, const char* id);
extern char* stateset_po_v2_count_suppliers(StateSetHandle handle, const char* filter_json);
extern char* stateset_po_v2_get_by_number(StateSetHandle handle, const char* po_number);
extern char* stateset_po_v2_update(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_po_v2_for_supplier(StateSetHandle handle, const char* supplier_id);
extern char* stateset_po_v2_acknowledge(StateSetHandle handle, const char* id, const char* supplier_reference);
extern char* stateset_po_v2_hold(StateSetHandle handle, const char* id);
extern char* stateset_po_v2_complete(StateSetHandle handle, const char* id);
extern char* stateset_po_v2_add_item(StateSetHandle handle, const char* po_id, const char* item_json);
extern char* stateset_po_v2_update_item(StateSetHandle handle, const char* item_id, const char* input_json);
extern int stateset_po_v2_remove_item(StateSetHandle handle, const char* item_id);
extern char* stateset_po_v2_get_items(StateSetHandle handle, const char* po_id);
extern char* stateset_po_v2_receive(StateSetHandle handle, const char* po_id, const char* input_json);
extern char* stateset_po_v2_count(StateSetHandle handle, const char* filter_json);

// Warehouse, Zones, Locations, Location Inventory, Movements, Cycle Counts & Bins API
extern char* stateset_wh_create_warehouse(StateSetHandle handle, const char* input_json);
extern char* stateset_wh_get_warehouse(StateSetHandle handle, int id);
extern char* stateset_wh_get_warehouse_by_code(StateSetHandle handle, const char* code);
extern char* stateset_wh_update_warehouse(StateSetHandle handle, int id, const char* input_json);
extern char* stateset_wh_list_warehouses(StateSetHandle handle, const char* filter_json);
extern int stateset_wh_delete_warehouse(StateSetHandle handle, int id);
extern char* stateset_wh_count_warehouses(StateSetHandle handle, const char* filter_json);
extern char* stateset_wh_create_zone(StateSetHandle handle, const char* input_json);
extern char* stateset_wh_get_zone(StateSetHandle handle, int id);
extern char* stateset_wh_get_zones(StateSetHandle handle, int warehouse_id);
extern char* stateset_wh_update_zone(StateSetHandle handle, int id, const char* input_json);
extern int stateset_wh_delete_zone(StateSetHandle handle, int id);
extern char* stateset_wh_create_location(StateSetHandle handle, const char* input_json);
extern char* stateset_wh_get_location(StateSetHandle handle, int id);
extern char* stateset_wh_get_location_by_code(StateSetHandle handle, int warehouse_id, const char* code);
extern char* stateset_wh_update_location(StateSetHandle handle, int id, const char* input_json);
extern char* stateset_wh_list_locations(StateSetHandle handle, const char* filter_json);
extern int stateset_wh_delete_location(StateSetHandle handle, int id);
extern char* stateset_wh_count_locations(StateSetHandle handle, const char* filter_json);
extern char* stateset_wh_get_locations_for_warehouse(StateSetHandle handle, int warehouse_id);
extern char* stateset_wh_get_pickable_locations(StateSetHandle handle, int warehouse_id, const char* sku);
extern char* stateset_wh_get_receivable_locations(StateSetHandle handle, int warehouse_id);
extern char* stateset_wh_create_locations_batch(StateSetHandle handle, const char* inputs_json);
extern char* stateset_wh_get_locations_batch(StateSetHandle handle, const char* ids_json);
extern char* stateset_wh_get_location_inventory(StateSetHandle handle, int location_id);
extern char* stateset_wh_get_inventory_for_sku(StateSetHandle handle, int warehouse_id, const char* sku);
extern char* stateset_wh_adjust_inventory(StateSetHandle handle, const char* input_json);
extern char* stateset_wh_move_inventory(StateSetHandle handle, const char* input_json);
extern char* stateset_wh_list_location_inventory(StateSetHandle handle, const char* filter_json);
extern char* stateset_wh_get_total_available(StateSetHandle handle, int warehouse_id, const char* sku);
extern char* stateset_wh_get_total_on_hand(StateSetHandle handle, int warehouse_id, const char* sku);
extern char* stateset_wh_get_movements(StateSetHandle handle, const char* filter_json);
extern char* stateset_wh_count_movements(StateSetHandle handle, const char* filter_json);
extern char* stateset_wh_create_cycle_count(StateSetHandle handle, const char* input_json);
extern char* stateset_wh_get_cycle_count(StateSetHandle handle, const char* id);
extern char* stateset_wh_list_cycle_counts(StateSetHandle handle, const char* filter_json);
extern char* stateset_wh_start_cycle_count(StateSetHandle handle, const char* id);
extern char* stateset_wh_record_cycle_counts(StateSetHandle handle, const char* id, const char* counts_json);
extern char* stateset_wh_complete_cycle_count(StateSetHandle handle, const char* id);
extern char* stateset_wh_cancel_cycle_count(StateSetHandle handle, const char* id);
extern char* stateset_wh_create_bin(StateSetHandle handle, const char* input_json);
extern char* stateset_wh_get_bin(StateSetHandle handle, int id);
extern char* stateset_wh_get_bin_by_code(StateSetHandle handle, int warehouse_id, const char* code);
extern char* stateset_wh_update_bin(StateSetHandle handle, int id, const char* input_json);
extern char* stateset_wh_list_bins(StateSetHandle handle, const char* filter_json);
extern char* stateset_wh_count_bins(StateSetHandle handle, const char* filter_json);
extern int stateset_wh_delete_bin(StateSetHandle handle, int id);
extern char* stateset_wh_get_bin_levels(StateSetHandle handle, int bin_id);
extern char* stateset_wh_get_bin_levels_for_sku(StateSetHandle handle, int warehouse_id, const char* sku);
extern char* stateset_wh_adjust_bin_level(StateSetHandle handle, const char* input_json);
extern char* stateset_wh_move_between_bins(StateSetHandle handle, const char* input_json);
extern char* stateset_wh_reconcile_bins(StateSetHandle handle, int warehouse_id, const char* sku);

// Fulfillment (Waves, Picks, Packs, Cartons, Ships) API
extern char* stateset_fulfill_create_wave(StateSetHandle handle, const char* input_json);
extern char* stateset_fulfill_get_wave(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_get_wave_by_number(StateSetHandle handle, const char* number);
extern char* stateset_fulfill_list_waves(StateSetHandle handle, const char* filter_json);
extern char* stateset_fulfill_release_wave(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_complete_wave(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_cancel_wave(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_get_wave_orders(StateSetHandle handle, const char* wave_id);
extern char* stateset_fulfill_count_waves(StateSetHandle handle, const char* filter_json);
extern char* stateset_fulfill_create_pick(StateSetHandle handle, const char* input_json);
extern char* stateset_fulfill_get_pick(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_list_picks(StateSetHandle handle, const char* filter_json);
extern char* stateset_fulfill_assign_pick(StateSetHandle handle, const char* id, const char* assigned_to);
extern char* stateset_fulfill_start_pick(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_complete_pick(StateSetHandle handle, const char* input_json);
extern char* stateset_fulfill_report_short(StateSetHandle handle, const char* id, const char* short_qty, const char* reason);
extern char* stateset_fulfill_cancel_pick(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_get_picks_for_order(StateSetHandle handle, const char* order_id);
extern char* stateset_fulfill_get_picks_for_wave(StateSetHandle handle, const char* wave_id);
extern char* stateset_fulfill_count_picks(StateSetHandle handle, const char* filter_json);
extern char* stateset_fulfill_create_pack(StateSetHandle handle, const char* input_json);
extern char* stateset_fulfill_get_pack(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_list_packs(StateSetHandle handle, const char* filter_json);
extern char* stateset_fulfill_assign_pack(StateSetHandle handle, const char* id, const char* assigned_to);
extern char* stateset_fulfill_start_pack(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_complete_pack(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_add_carton(StateSetHandle handle, const char* input_json);
extern char* stateset_fulfill_add_carton_item(StateSetHandle handle, const char* input_json);
extern char* stateset_fulfill_get_cartons(StateSetHandle handle, const char* pack_task_id);
extern char* stateset_fulfill_get_carton_items(StateSetHandle handle, const char* carton_id);
extern char* stateset_fulfill_mark_label_printed(StateSetHandle handle, const char* carton_id);
extern char* stateset_fulfill_cancel_pack(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_count_packs(StateSetHandle handle, const char* filter_json);
extern char* stateset_fulfill_create_ship(StateSetHandle handle, const char* input_json);
extern char* stateset_fulfill_get_ship(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_list_ships(StateSetHandle handle, const char* filter_json);
extern char* stateset_fulfill_assign_ship(StateSetHandle handle, const char* id, const char* assigned_to);
extern char* stateset_fulfill_print_label(StateSetHandle handle, const char* id, const char* label_url);
extern char* stateset_fulfill_complete_ship(StateSetHandle handle, const char* input_json);
extern char* stateset_fulfill_cancel_ship(StateSetHandle handle, const char* id);
extern char* stateset_fulfill_count_ships(StateSetHandle handle, const char* filter_json);
extern char* stateset_fulfill_create_picks_for_order(StateSetHandle handle, const char* order_id, int warehouse_id);
extern int stateset_fulfill_is_order_ready_to_pack(StateSetHandle handle, const char* order_id);
extern int stateset_fulfill_is_order_ready_to_ship(StateSetHandle handle, const char* order_id);
extern char* stateset_fulfill_create_waves_batch(StateSetHandle handle, const char* inputs_json);
extern char* stateset_fulfill_get_picks_batch(StateSetHandle handle, const char* ids_json);

// Receiving & Put-Away API
extern char* stateset_recv_create_receipt(StateSetHandle handle, const char* input_json);
extern char* stateset_recv_get_receipt(StateSetHandle handle, const char* id);
extern char* stateset_recv_get_receipt_by_number(StateSetHandle handle, const char* number);
extern char* stateset_recv_update_receipt(StateSetHandle handle, const char* id, const char* input_json);
extern char* stateset_recv_list_receipts(StateSetHandle handle, const char* filter_json);
extern int stateset_recv_delete_receipt(StateSetHandle handle, const char* id);
extern char* stateset_recv_start_receiving(StateSetHandle handle, const char* id);
extern char* stateset_recv_receive_items(StateSetHandle handle, const char* input_json);
extern char* stateset_recv_complete_receiving(StateSetHandle handle, const char* id);
extern char* stateset_recv_cancel_receipt(StateSetHandle handle, const char* id);
extern char* stateset_recv_get_receipt_items(StateSetHandle handle, const char* receipt_id);
extern char* stateset_recv_count_receipts(StateSetHandle handle, const char* filter_json);
extern char* stateset_recv_create_put_away(StateSetHandle handle, const char* input_json);
extern char* stateset_recv_get_put_away(StateSetHandle handle, const char* id);
extern char* stateset_recv_list_put_aways(StateSetHandle handle, const char* filter_json);
extern char* stateset_recv_assign_put_away(StateSetHandle handle, const char* id, const char* assigned_to);
extern char* stateset_recv_start_put_away(StateSetHandle handle, const char* id);
extern char* stateset_recv_complete_put_away(StateSetHandle handle, const char* input_json);
extern char* stateset_recv_cancel_put_away(StateSetHandle handle, const char* id);
extern char* stateset_recv_get_pending_put_aways(StateSetHandle handle, const char* receipt_id);
extern char* stateset_recv_count_put_aways(StateSetHandle handle, const char* filter_json);
extern char* stateset_recv_create_receipt_from_po(StateSetHandle handle, const char* po_id, int warehouse_id);
extern char* stateset_recv_create_receipts_batch(StateSetHandle handle, const char* inputs_json);
extern char* stateset_recv_get_receipts_batch(StateSetHandle handle, const char* ids_json);

// Inbound Shipments API
extern int stateset_inbound_is_supported(StateSetHandle handle);
extern char* stateset_inbound_create(StateSetHandle handle, const char* input_json);
extern char* stateset_inbound_get(StateSetHandle handle, const char* id);
extern char* stateset_inbound_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_inbound_mark_in_transit(StateSetHandle handle, const char* id);
extern char* stateset_inbound_mark_arrived(StateSetHandle handle, const char* id);
extern char* stateset_inbound_receive_line(StateSetHandle handle, const char* id, const char* item_id, const char* quantity);
extern char* stateset_inbound_cancel(StateSetHandle handle, const char* id);

// Transfer Orders API
extern int stateset_transfer_is_supported(StateSetHandle handle);
extern char* stateset_transfer_create(StateSetHandle handle, const char* input_json);
extern char* stateset_transfer_get(StateSetHandle handle, const char* id);
extern char* stateset_transfer_list(StateSetHandle handle, const char* filter_json);
extern char* stateset_transfer_ship(StateSetHandle handle, const char* id);
extern char* stateset_transfer_receive_line(StateSetHandle handle, const char* id, const char* item_id, const char* quantity);
extern char* stateset_transfer_complete_receiving(StateSetHandle handle, const char* id);
extern char* stateset_transfer_cancel(StateSetHandle handle, const char* id);
*/
import "C"

import "unsafe"

// =============================================================================
// Shared Batch Result Models
// =============================================================================

// BatchError describes a single failed item in a batch operation.
type BatchError struct {
	Index int     `json:"index"`
	ID    *string `json:"id,omitempty"`
	Error string  `json:"error"`
	Code  string  `json:"code"`
}

// BatchResult captures partial-success results for batch operations.
type BatchResult[T any] struct {
	Succeeded      []T          `json:"succeeded"`
	Failed         []BatchError `json:"failed"`
	TotalAttempted int          `json:"total_attempted"`
	SuccessCount   int          `json:"success_count"`
	FailureCount   int          `json:"failure_count"`
}

// =============================================================================
// Purchase Orders & Suppliers v2 Models & Methods
// =============================================================================

// UpdateSupplierInput defines fields that can be updated on a supplier.
type UpdateSupplierInput struct {
	Name         *string `json:"name,omitempty"`
	ContactName  *string `json:"contact_name,omitempty"`
	Email        *string `json:"email,omitempty"`
	Phone        *string `json:"phone,omitempty"`
	Website      *string `json:"website,omitempty"`
	Address      *string `json:"address,omitempty"`
	City         *string `json:"city,omitempty"`
	State        *string `json:"state,omitempty"`
	PostalCode   *string `json:"postal_code,omitempty"`
	Country      *string `json:"country,omitempty"`
	TaxID        *string `json:"tax_id,omitempty"`
	PaymentTerms *string `json:"payment_terms,omitempty"`
	Currency     *string `json:"currency,omitempty"`
	LeadTimeDays *int32  `json:"lead_time_days,omitempty"`
	MinimumOrder *string `json:"minimum_order,omitempty"`
	IsActive     *bool   `json:"is_active,omitempty"`
	Notes        *string `json:"notes,omitempty"`
}

// SupplierFilter filters supplier listings and counts.
type SupplierFilter struct {
	Name       *string `json:"name,omitempty"`
	Country    *string `json:"country,omitempty"`
	ActiveOnly *bool   `json:"active_only,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// PurchaseOrderLineItem represents a full purchase order line item with exact decimal quantities/costs.
type PurchaseOrderLineItem struct {
	ID               string  `json:"id"`
	PurchaseOrderID  string  `json:"purchase_order_id"`
	ProductID        *string `json:"product_id,omitempty"`
	SKU              string  `json:"sku"`
	Name             string  `json:"name"`
	SupplierSKU      *string `json:"supplier_sku,omitempty"`
	QuantityOrdered  string  `json:"quantity_ordered"`
	QuantityReceived string  `json:"quantity_received"`
	UnitOfMeasure    *string `json:"unit_of_measure,omitempty"`
	UnitCost         string  `json:"unit_cost"`
	LineTotal        string  `json:"line_total"`
	TaxAmount        string  `json:"tax_amount"`
	DiscountAmount   string  `json:"discount_amount"`
	ExpectedDate     *string `json:"expected_date,omitempty"`
	Notes            *string `json:"notes,omitempty"`
	CreatedAt        string  `json:"created_at"`
	UpdatedAt        string  `json:"updated_at"`
}

// CreatePurchaseOrderItemInput configures adding or updating a purchase order line item.
type CreatePurchaseOrderItemInput struct {
	ProductID      *string `json:"product_id,omitempty"`
	SKU            string  `json:"sku"`
	Name           string  `json:"name"`
	SupplierSKU    *string `json:"supplier_sku,omitempty"`
	Quantity       string  `json:"quantity"`
	UnitOfMeasure  *string `json:"unit_of_measure,omitempty"`
	UnitCost       string  `json:"unit_cost"`
	TaxAmount      *string `json:"tax_amount,omitempty"`
	DiscountAmount *string `json:"discount_amount,omitempty"`
	ExpectedDate   *string `json:"expected_date,omitempty"`
	Notes          *string `json:"notes,omitempty"`
}

// UpdatePurchaseOrderInput configures updating a purchase order.
type UpdatePurchaseOrderInput struct {
	ExpectedDate      *string `json:"expected_date,omitempty"`
	ShipToAddress     *string `json:"ship_to_address,omitempty"`
	ShipToCity        *string `json:"ship_to_city,omitempty"`
	ShipToState       *string `json:"ship_to_state,omitempty"`
	ShipToPostalCode  *string `json:"ship_to_postal_code,omitempty"`
	ShipToCountry     *string `json:"ship_to_country,omitempty"`
	PaymentTerms      *string `json:"payment_terms,omitempty"`
	TaxAmount         *string `json:"tax_amount,omitempty"`
	ShippingCost      *string `json:"shipping_cost,omitempty"`
	DiscountAmount    *string `json:"discount_amount,omitempty"`
	Notes             *string `json:"notes,omitempty"`
	SupplierNotes     *string `json:"supplier_notes,omitempty"`
	SupplierReference *string `json:"supplier_reference,omitempty"`
}

// ReceivePurchaseOrderItemInput specifies received quantity for one PO line item.
type ReceivePurchaseOrderItemInput struct {
	ItemID           string  `json:"item_id"`
	QuantityReceived string  `json:"quantity_received"`
	Notes            *string `json:"notes,omitempty"`
}

// ReceivePurchaseOrderItemsInput specifies receiving goods against a PO into a location.
type ReceivePurchaseOrderItemsInput struct {
	WarehouseID         int32                           `json:"warehouse_id"`
	ReceivingLocationID int32                           `json:"receiving_location_id"`
	Items               []ReceivePurchaseOrderItemInput `json:"items"`
	Notes               *string                         `json:"notes,omitempty"`
}

// PurchaseOrderFilter filters purchase order queries and counts.
type PurchaseOrderFilter struct {
	SupplierID *string `json:"supplier_id,omitempty"`
	Status     *string `json:"status,omitempty"`
	FromDate   *string `json:"from_date,omitempty"`
	ToDate     *string `json:"to_date,omitempty"`
	MinTotal   *string `json:"min_total,omitempty"`
	MaxTotal   *string `json:"max_total,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// GetByCode retrieves a supplier by its supplier code.
func (api *SuppliersAPI) GetByCode(code string) (*Supplier, error) {
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[Supplier](C.stateset_po_v2_get_supplier_by_code(api.commerce.handle, cCode))
}

// Update updates a supplier by ID.
func (api *SuppliersAPI) Update(id string, input UpdateSupplierInput) (*Supplier, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Supplier](C.stateset_po_v2_update_supplier(api.commerce.handle, cID, cJSON))
}

// Delete deactivates/deletes a supplier by ID.
func (api *SuppliersAPI) Delete(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_po_v2_delete_supplier(api.commerce.handle, cID))
}

// Count returns the number of suppliers matching the optional filter.
func (api *SuppliersAPI) Count(filter *SupplierFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_po_v2_count_suppliers(api.commerce.handle, cJSON))
}

// GetByNumber retrieves a purchase order by its PO number.
func (api *PurchaseOrdersAPI) GetByNumber(poNumber string) (*PurchaseOrder, error) {
	cNumber := C.CString(poNumber)
	defer C.free(unsafe.Pointer(cNumber))
	return parseOptionalStorefrontJSON[PurchaseOrder](C.stateset_po_v2_get_by_number(api.commerce.handle, cNumber))
}

// Update updates a purchase order by ID.
func (api *PurchaseOrdersAPI) Update(id string, input UpdatePurchaseOrderInput) (*PurchaseOrder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PurchaseOrder](C.stateset_po_v2_update(api.commerce.handle, cID, cJSON))
}

// ForSupplier lists all purchase orders for a supplier.
func (api *PurchaseOrdersAPI) ForSupplier(supplierID string) ([]PurchaseOrder, error) {
	cSupplierID := C.CString(supplierID)
	defer C.free(unsafe.Pointer(cSupplierID))
	return parseStorefrontJSONArray[PurchaseOrder](C.stateset_po_v2_for_supplier(api.commerce.handle, cSupplierID))
}

// Acknowledge records supplier acknowledgement of a sent purchase order.
func (api *PurchaseOrdersAPI) Acknowledge(id, supplierReference string) (*PurchaseOrder, error) {
	cID := C.CString(id)
	cRef := C.CString(supplierReference)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cRef))
	return parseStorefrontJSON[PurchaseOrder](C.stateset_po_v2_acknowledge(api.commerce.handle, cID, cRef))
}

// Hold places a purchase order on hold.
func (api *PurchaseOrdersAPI) Hold(id string) (*PurchaseOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PurchaseOrder](C.stateset_po_v2_hold(api.commerce.handle, cID))
}

// Complete marks a received purchase order as completed.
func (api *PurchaseOrdersAPI) Complete(id string) (*PurchaseOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PurchaseOrder](C.stateset_po_v2_complete(api.commerce.handle, cID))
}

// AddItem appends a line item to a purchase order.
func (api *PurchaseOrdersAPI) AddItem(poID string, item CreatePurchaseOrderItemInput) (*PurchaseOrderLineItem, error) {
	payload, err := marshalCoreV2JSON(item)
	if err != nil {
		return nil, err
	}
	cPOID := C.CString(poID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cPOID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PurchaseOrderLineItem](C.stateset_po_v2_add_item(api.commerce.handle, cPOID, cJSON))
}

// UpdateItem updates a purchase order line item by item ID.
func (api *PurchaseOrdersAPI) UpdateItem(itemID string, input CreatePurchaseOrderItemInput) (*PurchaseOrderLineItem, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cItemID := C.CString(itemID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cItemID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PurchaseOrderLineItem](C.stateset_po_v2_update_item(api.commerce.handle, cItemID, cJSON))
}

// RemoveItem removes a line item from a purchase order.
func (api *PurchaseOrdersAPI) RemoveItem(itemID string) error {
	cItemID := C.CString(itemID)
	defer C.free(unsafe.Pointer(cItemID))
	return parseCoreV2Unit(C.stateset_po_v2_remove_item(api.commerce.handle, cItemID))
}

// GetItems retrieves all line items for a purchase order.
func (api *PurchaseOrdersAPI) GetItems(poID string) ([]PurchaseOrderLineItem, error) {
	cPOID := C.CString(poID)
	defer C.free(unsafe.Pointer(cPOID))
	return parseStorefrontJSONArray[PurchaseOrderLineItem](C.stateset_po_v2_get_items(api.commerce.handle, cPOID))
}

// Receive receives goods against a purchase order into a warehouse location.
func (api *PurchaseOrdersAPI) Receive(poID string, input ReceivePurchaseOrderItemsInput) (*PurchaseOrder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cPOID := C.CString(poID)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cPOID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PurchaseOrder](C.stateset_po_v2_receive(api.commerce.handle, cPOID, cJSON))
}

// Count returns the number of purchase orders matching the optional filter.
func (api *PurchaseOrdersAPI) Count(filter *PurchaseOrderFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_po_v2_count(api.commerce.handle, cJSON))
}

// =============================================================================
// Warehouse, Zones, Locations, Inventory, Movements, Cycle Counts & Bins API
// =============================================================================

// WarehouseAddress represents the physical address of a warehouse.
type WarehouseAddress struct {
	Street1    string  `json:"street1"`
	Street2    *string `json:"street2,omitempty"`
	City       string  `json:"city"`
	State      string  `json:"state"`
	PostalCode string  `json:"postal_code"`
	Country    string  `json:"country"`
	Phone      *string `json:"phone,omitempty"`
}

// Warehouse represents a warehouse or distribution center.
type Warehouse struct {
	ID            int32            `json:"id"`
	Code          string           `json:"code"`
	Name          string           `json:"name"`
	WarehouseType string           `json:"warehouse_type"`
	Address       WarehouseAddress `json:"address"`
	Timezone      *string          `json:"timezone,omitempty"`
	IsActive      bool             `json:"is_active"`
	CreatedAt     string           `json:"created_at"`
	UpdatedAt     string           `json:"updated_at"`
}

// CreateWarehouseInput configures creating a warehouse.
type CreateWarehouseInput struct {
	Code          string            `json:"code"`
	Name          string            `json:"name"`
	WarehouseType string            `json:"warehouse_type,omitempty"`
	Address       *WarehouseAddress `json:"address,omitempty"`
	Timezone      *string           `json:"timezone,omitempty"`
}

// UpdateWarehouseInput configures updating a warehouse.
type UpdateWarehouseInput struct {
	Name          *string           `json:"name,omitempty"`
	WarehouseType *string           `json:"warehouse_type,omitempty"`
	Address       *WarehouseAddress `json:"address,omitempty"`
	Timezone      *string           `json:"timezone,omitempty"`
	IsActive      *bool             `json:"is_active,omitempty"`
}

// WarehouseFilter filters warehouse listings and counts.
type WarehouseFilter struct {
	WarehouseType *string `json:"warehouse_type,omitempty"`
	IsActive      *bool   `json:"is_active,omitempty"`
	Limit         *uint32 `json:"limit,omitempty"`
	Offset        *uint32 `json:"offset,omitempty"`
}

// WarehouseZone represents a logical zone within a warehouse.
type WarehouseZone struct {
	ID          int32   `json:"id"`
	WarehouseID int32   `json:"warehouse_id"`
	Code        string  `json:"code"`
	Name        string  `json:"name"`
	Description *string `json:"description,omitempty"`
	IsActive    bool    `json:"is_active"`
	CreatedAt   string  `json:"created_at"`
}

// CreateZoneInput configures creating a warehouse zone.
type CreateZoneInput struct {
	WarehouseID int32   `json:"warehouse_id"`
	Code        string  `json:"code"`
	Name        string  `json:"name"`
	Description *string `json:"description,omitempty"`
}

// UpdateZoneInput configures updating a warehouse zone.
type UpdateZoneInput struct {
	Name        *string `json:"name,omitempty"`
	Description *string `json:"description,omitempty"`
	IsActive    *bool   `json:"is_active,omitempty"`
}

// WarehouseLocation represents a storage location within a warehouse.
type WarehouseLocation struct {
	ID              int32   `json:"id"`
	WarehouseID     int32   `json:"warehouse_id"`
	Code            string  `json:"code"`
	LocationType    string  `json:"location_type"`
	Zone            *string `json:"zone,omitempty"`
	Aisle           *string `json:"aisle,omitempty"`
	Rack            *string `json:"rack,omitempty"`
	Level           *string `json:"level,omitempty"`
	Bin             *string `json:"bin,omitempty"`
	MaxWeightKg     *string `json:"max_weight_kg,omitempty"`
	MaxVolumeM3     *string `json:"max_volume_m3,omitempty"`
	CurrentWeightKg *string `json:"current_weight_kg,omitempty"`
	CurrentVolumeM3 *string `json:"current_volume_m3,omitempty"`
	IsPickable      bool    `json:"is_pickable"`
	IsReceivable    bool    `json:"is_receivable"`
	IsActive        bool    `json:"is_active"`
	CreatedAt       string  `json:"created_at"`
	UpdatedAt       string  `json:"updated_at"`
}

// CreateLocationInput configures creating a warehouse location.
type CreateLocationInput struct {
	WarehouseID  int32   `json:"warehouse_id"`
	Code         *string `json:"code,omitempty"`
	LocationType string  `json:"location_type,omitempty"`
	Zone         *string `json:"zone,omitempty"`
	Aisle        *string `json:"aisle,omitempty"`
	Rack         *string `json:"rack,omitempty"`
	Level        *string `json:"level,omitempty"`
	Bin          *string `json:"bin,omitempty"`
	MaxWeightKg  *string `json:"max_weight_kg,omitempty"`
	MaxVolumeM3  *string `json:"max_volume_m3,omitempty"`
	IsPickable   *bool   `json:"is_pickable,omitempty"`
	IsReceivable *bool   `json:"is_receivable,omitempty"`
}

// UpdateLocationInput configures updating a warehouse location.
type UpdateLocationInput struct {
	LocationType *string `json:"location_type,omitempty"`
	Zone         *string `json:"zone,omitempty"`
	Aisle        *string `json:"aisle,omitempty"`
	Rack         *string `json:"rack,omitempty"`
	Level        *string `json:"level,omitempty"`
	Bin          *string `json:"bin,omitempty"`
	MaxWeightKg  *string `json:"max_weight_kg,omitempty"`
	MaxVolumeM3  *string `json:"max_volume_m3,omitempty"`
	IsPickable   *bool   `json:"is_pickable,omitempty"`
	IsReceivable *bool   `json:"is_receivable,omitempty"`
	IsActive     *bool   `json:"is_active,omitempty"`
}

// LocationFilter filters location listings and counts.
type LocationFilter struct {
	WarehouseID  *int32  `json:"warehouse_id,omitempty"`
	LocationType *string `json:"location_type,omitempty"`
	Zone         *string `json:"zone,omitempty"`
	Aisle        *string `json:"aisle,omitempty"`
	IsPickable   *bool   `json:"is_pickable,omitempty"`
	IsReceivable *bool   `json:"is_receivable,omitempty"`
	IsActive     *bool   `json:"is_active,omitempty"`
	HasCapacity  *bool   `json:"has_capacity,omitempty"`
	Limit        *uint32 `json:"limit,omitempty"`
	Offset       *uint32 `json:"offset,omitempty"`
}

// LocationInventory represents exact-decimal stock held at a specific location.
type LocationInventory struct {
	LocationID        int32   `json:"location_id"`
	SKU               string  `json:"sku"`
	LotID             *string `json:"lot_id,omitempty"`
	QuantityOnHand    string  `json:"quantity_on_hand"`
	QuantityReserved  string  `json:"quantity_reserved"`
	QuantityAvailable string  `json:"quantity_available"`
	UpdatedAt         string  `json:"updated_at"`
}

// AdjustLocationInventoryInput configures an exact-decimal location inventory adjustment.
type AdjustLocationInventoryInput struct {
	LocationID    int32   `json:"location_id"`
	SKU           string  `json:"sku"`
	LotID         *string `json:"lot_id,omitempty"`
	Quantity      string  `json:"quantity"`
	Reason        string  `json:"reason"`
	ReferenceType *string `json:"reference_type,omitempty"`
	ReferenceID   *string `json:"reference_id,omitempty"`
	PerformedBy   *string `json:"performed_by,omitempty"`
}

// MoveInventoryInput configures moving stock between two warehouse locations.
type MoveInventoryInput struct {
	FromLocationID int32   `json:"from_location_id"`
	ToLocationID   int32   `json:"to_location_id"`
	SKU            string  `json:"sku"`
	LotID          *string `json:"lot_id,omitempty"`
	Quantity       string  `json:"quantity"`
	Reason         *string `json:"reason,omitempty"`
	PerformedBy    *string `json:"performed_by,omitempty"`
}

// LocationInventoryFilter filters location inventory queries.
type LocationInventoryFilter struct {
	LocationID  *int32  `json:"location_id,omitempty"`
	WarehouseID *int32  `json:"warehouse_id,omitempty"`
	SKU         *string `json:"sku,omitempty"`
	LotID       *string `json:"lot_id,omitempty"`
	HasQuantity *bool   `json:"has_quantity,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// LocationMovement records an audit movement of stock between locations.
type LocationMovement struct {
	ID             string  `json:"id"`
	MovementType   string  `json:"movement_type"`
	FromLocationID *int32  `json:"from_location_id,omitempty"`
	ToLocationID   *int32  `json:"to_location_id,omitempty"`
	SKU            string  `json:"sku"`
	LotID          *string `json:"lot_id,omitempty"`
	Quantity       string  `json:"quantity"`
	ReferenceType  *string `json:"reference_type,omitempty"`
	ReferenceID    *string `json:"reference_id,omitempty"`
	Reason         *string `json:"reason,omitempty"`
	PerformedBy    *string `json:"performed_by,omitempty"`
	CreatedAt      string  `json:"created_at"`
}

// MovementFilter filters location movement listings and counts.
type MovementFilter struct {
	WarehouseID  *int32  `json:"warehouse_id,omitempty"`
	LocationID   *int32  `json:"location_id,omitempty"`
	SKU          *string `json:"sku,omitempty"`
	LotID        *string `json:"lot_id,omitempty"`
	MovementType *string `json:"movement_type,omitempty"`
	FromDate     *string `json:"from_date,omitempty"`
	ToDate       *string `json:"to_date,omitempty"`
	Limit        *uint32 `json:"limit,omitempty"`
	Offset       *uint32 `json:"offset,omitempty"`
}

// CycleCountLine represents a single SKU line on a cycle count.
type CycleCountLine struct {
	ID               string  `json:"id"`
	CycleCountID     string  `json:"cycle_count_id"`
	SKU              string  `json:"sku"`
	LotID            *string `json:"lot_id,omitempty"`
	ExpectedQuantity string  `json:"expected_quantity"`
	CountedQuantity  *string `json:"counted_quantity,omitempty"`
	Variance         *string `json:"variance,omitempty"`
}

// CycleCount represents a scheduled physical inventory count.
type CycleCount struct {
	ID            string           `json:"id"`
	WarehouseID   int32            `json:"warehouse_id"`
	LocationID    *int32           `json:"location_id,omitempty"`
	Status        string           `json:"status"`
	ScheduledDate *string          `json:"scheduled_date,omitempty"`
	CountedBy     *string          `json:"counted_by,omitempty"`
	Lines         []CycleCountLine `json:"lines"`
	CreatedAt     string           `json:"created_at"`
	UpdatedAt     string           `json:"updated_at"`
	CompletedAt   *string          `json:"completed_at,omitempty"`
}

// CreateCycleCountLineInput specifies one SKU line for a cycle count.
type CreateCycleCountLineInput struct {
	SKU              string  `json:"sku"`
	LotID            *string `json:"lot_id,omitempty"`
	ExpectedQuantity *string `json:"expected_quantity,omitempty"`
}

// CreateCycleCountInput configures creating a cycle count.
type CreateCycleCountInput struct {
	WarehouseID   int32                       `json:"warehouse_id"`
	LocationID    *int32                      `json:"location_id,omitempty"`
	ScheduledDate *string                     `json:"scheduled_date,omitempty"`
	CountedBy     *string                     `json:"counted_by,omitempty"`
	Lines         []CreateCycleCountLineInput `json:"lines"`
}

// RecordCycleCountLineInput records a physically counted exact decimal quantity.
type RecordCycleCountLineInput struct {
	SKU             string  `json:"sku"`
	LotID           *string `json:"lot_id,omitempty"`
	CountedQuantity string  `json:"counted_quantity"`
}

// CycleCountFilter filters cycle count queries.
type CycleCountFilter struct {
	WarehouseID *int32  `json:"warehouse_id,omitempty"`
	LocationID  *int32  `json:"location_id,omitempty"`
	Status      *string `json:"status,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// WarehouseBin represents a bin-level slot inside a warehouse.
type WarehouseBin struct {
	ID          int32   `json:"id"`
	WarehouseID int32   `json:"warehouse_id"`
	Code        string  `json:"code"`
	Zone        *string `json:"zone,omitempty"`
	Aisle       *string `json:"aisle,omitempty"`
	Rack        *string `json:"rack,omitempty"`
	Shelf       *string `json:"shelf,omitempty"`
	Position    *string `json:"position,omitempty"`
	BinType     string  `json:"bin_type"`
	IsActive    bool    `json:"is_active"`
	Capacity    *string `json:"capacity,omitempty"`
	CreatedAt   string  `json:"created_at"`
	UpdatedAt   string  `json:"updated_at"`
}

// CreateWarehouseBinInput configures creating a bin inside a warehouse.
type CreateWarehouseBinInput struct {
	WarehouseID int32   `json:"warehouse_id"`
	Code        string  `json:"code"`
	Zone        *string `json:"zone,omitempty"`
	Aisle       *string `json:"aisle,omitempty"`
	Rack        *string `json:"rack,omitempty"`
	Shelf       *string `json:"shelf,omitempty"`
	Position    *string `json:"position,omitempty"`
	BinType     string  `json:"bin_type,omitempty"`
	Capacity    *string `json:"capacity,omitempty"`
}

// UpdateWarehouseBinInput configures updating a warehouse bin.
type UpdateWarehouseBinInput struct {
	Zone     *string `json:"zone,omitempty"`
	Aisle    *string `json:"aisle,omitempty"`
	Rack     *string `json:"rack,omitempty"`
	Shelf    *string `json:"shelf,omitempty"`
	Position *string `json:"position,omitempty"`
	BinType  *string `json:"bin_type,omitempty"`
	IsActive *bool   `json:"is_active,omitempty"`
	Capacity *string `json:"capacity,omitempty"`
}

// WarehouseBinFilter filters warehouse bin listings and counts.
type WarehouseBinFilter struct {
	WarehouseID *int32  `json:"warehouse_id,omitempty"`
	BinType     *string `json:"bin_type,omitempty"`
	Zone        *string `json:"zone,omitempty"`
	IsActive    *bool   `json:"is_active,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// BinLevel represents exact-decimal stock of one SKU in one bin.
type BinLevel struct {
	BinID             int32  `json:"bin_id"`
	WarehouseID       int32  `json:"warehouse_id"`
	SKU               string `json:"sku"`
	QuantityOnHand    string `json:"quantity_on_hand"`
	QuantityAllocated string `json:"quantity_allocated"`
	QuantityAvailable string `json:"quantity_available"`
	UpdatedAt         string `json:"updated_at"`
}

// AdjustBinLevelInput configures a signed adjustment to a bin's stock level.
type AdjustBinLevelInput struct {
	BinID         int32   `json:"bin_id"`
	SKU           string  `json:"sku"`
	Quantity      string  `json:"quantity"`
	Reason        string  `json:"reason"`
	ReferenceType *string `json:"reference_type,omitempty"`
	ReferenceID   *string `json:"reference_id,omitempty"`
	PerformedBy   *string `json:"performed_by,omitempty"`
}

// MoveBetweenBinsInput configures moving stock between two bins in the same warehouse.
type MoveBetweenBinsInput struct {
	FromBinID   int32   `json:"from_bin_id"`
	ToBinID     int32   `json:"to_bin_id"`
	SKU         string  `json:"sku"`
	Quantity    string  `json:"quantity"`
	Reason      *string `json:"reason,omitempty"`
	PerformedBy *string `json:"performed_by,omitempty"`
}

// BinMovement records an audit entry for a bin-level stock movement.
type BinMovement struct {
	ID            string  `json:"id"`
	MovementType  string  `json:"movement_type"`
	FromBinID     *int32  `json:"from_bin_id,omitempty"`
	ToBinID       *int32  `json:"to_bin_id,omitempty"`
	SKU           string  `json:"sku"`
	Quantity      string  `json:"quantity"`
	Reason        *string `json:"reason,omitempty"`
	ReferenceType *string `json:"reference_type,omitempty"`
	ReferenceID   *string `json:"reference_id,omitempty"`
	PerformedBy   *string `json:"performed_by,omitempty"`
	CreatedAt     string  `json:"created_at"`
}

// BinReconciliation compares summed bin stock with warehouse-level on-hand stock.
type BinReconciliation struct {
	WarehouseID     int32  `json:"warehouse_id"`
	SKU             string `json:"sku"`
	BinOnHand       string `json:"bin_on_hand"`
	WarehouseOnHand string `json:"warehouse_on_hand"`
	Variance        string `json:"variance"`
}

// WarehouseAPI provides warehouse, zone, location, movement, cycle-count, and bin operations.
type WarehouseAPI struct {
	commerce *Commerce
}

// CreateWarehouse creates a new warehouse.
func (api *WarehouseAPI) CreateWarehouse(input CreateWarehouseInput) (*Warehouse, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Warehouse](C.stateset_wh_create_warehouse(api.commerce.handle, cJSON))
}

// GetWarehouse retrieves a warehouse by ID.
func (api *WarehouseAPI) GetWarehouse(id int32) (*Warehouse, error) {
	return parseOptionalStorefrontJSON[Warehouse](C.stateset_wh_get_warehouse(api.commerce.handle, C.int(id)))
}

// GetWarehouseByCode retrieves a warehouse by code.
func (api *WarehouseAPI) GetWarehouseByCode(code string) (*Warehouse, error) {
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[Warehouse](C.stateset_wh_get_warehouse_by_code(api.commerce.handle, cCode))
}

// UpdateWarehouse updates a warehouse by ID.
func (api *WarehouseAPI) UpdateWarehouse(id int32, input UpdateWarehouseInput) (*Warehouse, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Warehouse](C.stateset_wh_update_warehouse(api.commerce.handle, C.int(id), cJSON))
}

// ListWarehouses lists warehouses matching the optional filter.
func (api *WarehouseAPI) ListWarehouses(filter *WarehouseFilter) ([]Warehouse, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Warehouse](C.stateset_wh_list_warehouses(api.commerce.handle, cJSON))
}

// DeleteWarehouse deletes a warehouse with no locations.
func (api *WarehouseAPI) DeleteWarehouse(id int32) error {
	return parseCoreV2Unit(C.stateset_wh_delete_warehouse(api.commerce.handle, C.int(id)))
}

// CountWarehouses counts warehouses matching the optional filter.
func (api *WarehouseAPI) CountWarehouses(filter *WarehouseFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_wh_count_warehouses(api.commerce.handle, cJSON))
}

// CreateZone creates a logical zone inside a warehouse.
func (api *WarehouseAPI) CreateZone(input CreateZoneInput) (*WarehouseZone, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WarehouseZone](C.stateset_wh_create_zone(api.commerce.handle, cJSON))
}

// GetZone retrieves a zone by ID.
func (api *WarehouseAPI) GetZone(id int32) (*WarehouseZone, error) {
	return parseOptionalStorefrontJSON[WarehouseZone](C.stateset_wh_get_zone(api.commerce.handle, C.int(id)))
}

// GetZones retrieves all zones in a warehouse.
func (api *WarehouseAPI) GetZones(warehouseID int32) ([]WarehouseZone, error) {
	return parseStorefrontJSONArray[WarehouseZone](C.stateset_wh_get_zones(api.commerce.handle, C.int(warehouseID)))
}

// UpdateZone updates a zone by ID.
func (api *WarehouseAPI) UpdateZone(id int32, input UpdateZoneInput) (*WarehouseZone, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WarehouseZone](C.stateset_wh_update_zone(api.commerce.handle, C.int(id), cJSON))
}

// DeleteZone deletes a zone by ID.
func (api *WarehouseAPI) DeleteZone(id int32) error {
	return parseCoreV2Unit(C.stateset_wh_delete_zone(api.commerce.handle, C.int(id)))
}

// CreateLocation creates a storage location within a warehouse.
func (api *WarehouseAPI) CreateLocation(input CreateLocationInput) (*WarehouseLocation, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WarehouseLocation](C.stateset_wh_create_location(api.commerce.handle, cJSON))
}

// GetLocation retrieves a location by ID.
func (api *WarehouseAPI) GetLocation(id int32) (*WarehouseLocation, error) {
	return parseOptionalStorefrontJSON[WarehouseLocation](C.stateset_wh_get_location(api.commerce.handle, C.int(id)))
}

// GetLocationByCode retrieves a location by warehouse ID and code.
func (api *WarehouseAPI) GetLocationByCode(warehouseID int32, code string) (*WarehouseLocation, error) {
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[WarehouseLocation](C.stateset_wh_get_location_by_code(api.commerce.handle, C.int(warehouseID), cCode))
}

// UpdateLocation updates a storage location by ID.
func (api *WarehouseAPI) UpdateLocation(id int32, input UpdateLocationInput) (*WarehouseLocation, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WarehouseLocation](C.stateset_wh_update_location(api.commerce.handle, C.int(id), cJSON))
}

// ListLocations lists locations matching the optional filter.
func (api *WarehouseAPI) ListLocations(filter *LocationFilter) ([]WarehouseLocation, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[WarehouseLocation](C.stateset_wh_list_locations(api.commerce.handle, cJSON))
}

// DeleteLocation deletes a location without inventory.
func (api *WarehouseAPI) DeleteLocation(id int32) error {
	return parseCoreV2Unit(C.stateset_wh_delete_location(api.commerce.handle, C.int(id)))
}

// CountLocations counts locations matching the optional filter.
func (api *WarehouseAPI) CountLocations(filter *LocationFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_wh_count_locations(api.commerce.handle, cJSON))
}

// GetLocationsForWarehouse returns all active locations in a warehouse.
func (api *WarehouseAPI) GetLocationsForWarehouse(warehouseID int32) ([]WarehouseLocation, error) {
	return parseStorefrontJSONArray[WarehouseLocation](C.stateset_wh_get_locations_for_warehouse(api.commerce.handle, C.int(warehouseID)))
}

// GetPickableLocations returns pickable locations with available inventory for a SKU.
func (api *WarehouseAPI) GetPickableLocations(warehouseID int32, sku string) ([]WarehouseLocation, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSONArray[WarehouseLocation](C.stateset_wh_get_pickable_locations(api.commerce.handle, C.int(warehouseID), cSKU))
}

// GetReceivableLocations returns receivable locations for a warehouse.
func (api *WarehouseAPI) GetReceivableLocations(warehouseID int32) ([]WarehouseLocation, error) {
	return parseStorefrontJSONArray[WarehouseLocation](C.stateset_wh_get_receivable_locations(api.commerce.handle, C.int(warehouseID)))
}

// CreateLocationsBatch creates multiple locations in a single batch call.
func (api *WarehouseAPI) CreateLocationsBatch(inputs []CreateLocationInput) (*BatchResult[WarehouseLocation], error) {
	payload, err := marshalCoreV2JSON(inputs)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BatchResult[WarehouseLocation]](C.stateset_wh_create_locations_batch(api.commerce.handle, cJSON))
}

// GetLocationsBatch retrieves multiple locations by ID.
func (api *WarehouseAPI) GetLocationsBatch(ids []int32) ([]WarehouseLocation, error) {
	payload, err := marshalCoreV2JSON(ids)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[WarehouseLocation](C.stateset_wh_get_locations_batch(api.commerce.handle, cJSON))
}

// GetLocationInventory retrieves all stock records at a location.
func (api *WarehouseAPI) GetLocationInventory(locationID int32) ([]LocationInventory, error) {
	return parseStorefrontJSONArray[LocationInventory](C.stateset_wh_get_location_inventory(api.commerce.handle, C.int(locationID)))
}

// GetInventoryForSKU retrieves all location inventory records for a SKU in a warehouse.
func (api *WarehouseAPI) GetInventoryForSKU(warehouseID int32, sku string) ([]LocationInventory, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSONArray[LocationInventory](C.stateset_wh_get_inventory_for_sku(api.commerce.handle, C.int(warehouseID), cSKU))
}

// AdjustInventory applies a signed exact-decimal inventory adjustment at a location.
func (api *WarehouseAPI) AdjustInventory(input AdjustLocationInventoryInput) (*LocationInventory, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[LocationInventory](C.stateset_wh_adjust_inventory(api.commerce.handle, cJSON))
}

// MoveInventory transfers stock between two locations.
func (api *WarehouseAPI) MoveInventory(input MoveInventoryInput) (*LocationMovement, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[LocationMovement](C.stateset_wh_move_inventory(api.commerce.handle, cJSON))
}

// ListLocationInventory lists location inventory records matching the optional filter.
func (api *WarehouseAPI) ListLocationInventory(filter *LocationInventoryFilter) ([]LocationInventory, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[LocationInventory](C.stateset_wh_list_location_inventory(api.commerce.handle, cJSON))
}

// GetTotalAvailable returns the exact-decimal total available quantity for a SKU across a warehouse.
func (api *WarehouseAPI) GetTotalAvailable(warehouseID int32, sku string) (string, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseCoreV2String(C.stateset_wh_get_total_available(api.commerce.handle, C.int(warehouseID), cSKU))
}

// GetTotalOnHand returns the exact-decimal total on-hand quantity for a SKU across a warehouse.
func (api *WarehouseAPI) GetTotalOnHand(warehouseID int32, sku string) (string, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseCoreV2String(C.stateset_wh_get_total_on_hand(api.commerce.handle, C.int(warehouseID), cSKU))
}

// GetMovements lists location inventory movements matching the optional filter.
func (api *WarehouseAPI) GetMovements(filter *MovementFilter) ([]LocationMovement, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[LocationMovement](C.stateset_wh_get_movements(api.commerce.handle, cJSON))
}

// CountMovements counts location movements matching the optional filter.
func (api *WarehouseAPI) CountMovements(filter *MovementFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_wh_count_movements(api.commerce.handle, cJSON))
}

// CreateCycleCount creates a draft cycle count.
func (api *WarehouseAPI) CreateCycleCount(input CreateCycleCountInput) (*CycleCount, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CycleCount](C.stateset_wh_create_cycle_count(api.commerce.handle, cJSON))
}

// GetCycleCount retrieves a cycle count with lines by ID.
func (api *WarehouseAPI) GetCycleCount(id string) (*CycleCount, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[CycleCount](C.stateset_wh_get_cycle_count(api.commerce.handle, cID))
}

// ListCycleCounts lists cycle counts matching the optional filter.
func (api *WarehouseAPI) ListCycleCounts(filter *CycleCountFilter) ([]CycleCount, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[CycleCount](C.stateset_wh_list_cycle_counts(api.commerce.handle, cJSON))
}

// StartCycleCount starts a draft cycle count (draft -> in_progress).
func (api *WarehouseAPI) StartCycleCount(id string) (*CycleCount, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[CycleCount](C.stateset_wh_start_cycle_count(api.commerce.handle, cID))
}

// RecordCycleCounts records physical counts against an in-progress cycle count.
func (api *WarehouseAPI) RecordCycleCounts(id string, counts []RecordCycleCountLineInput) (*CycleCount, error) {
	payload, err := marshalCoreV2JSON(counts)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CycleCount](C.stateset_wh_record_cycle_counts(api.commerce.handle, cID, cJSON))
}

// CompleteCycleCount completes an in-progress cycle count and applies variances.
func (api *WarehouseAPI) CompleteCycleCount(id string) (*CycleCount, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[CycleCount](C.stateset_wh_complete_cycle_count(api.commerce.handle, cID))
}

// CancelCycleCount cancels a draft or in-progress cycle count.
func (api *WarehouseAPI) CancelCycleCount(id string) (*CycleCount, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[CycleCount](C.stateset_wh_cancel_cycle_count(api.commerce.handle, cID))
}

// CreateBin creates a bin inside a warehouse.
func (api *WarehouseAPI) CreateBin(input CreateWarehouseBinInput) (*WarehouseBin, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WarehouseBin](C.stateset_wh_create_bin(api.commerce.handle, cJSON))
}

// GetBin retrieves a warehouse bin by ID.
func (api *WarehouseAPI) GetBin(id int32) (*WarehouseBin, error) {
	return parseOptionalStorefrontJSON[WarehouseBin](C.stateset_wh_get_bin(api.commerce.handle, C.int(id)))
}

// GetBinByCode retrieves a bin by warehouse ID and code.
func (api *WarehouseAPI) GetBinByCode(warehouseID int32, code string) (*WarehouseBin, error) {
	cCode := C.CString(code)
	defer C.free(unsafe.Pointer(cCode))
	return parseOptionalStorefrontJSON[WarehouseBin](C.stateset_wh_get_bin_by_code(api.commerce.handle, C.int(warehouseID), cCode))
}

// UpdateBin updates a warehouse bin by ID.
func (api *WarehouseAPI) UpdateBin(id int32, input UpdateWarehouseBinInput) (*WarehouseBin, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[WarehouseBin](C.stateset_wh_update_bin(api.commerce.handle, C.int(id), cJSON))
}

// ListBins lists warehouse bins matching the optional filter.
func (api *WarehouseAPI) ListBins(filter *WarehouseBinFilter) ([]WarehouseBin, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[WarehouseBin](C.stateset_wh_list_bins(api.commerce.handle, cJSON))
}

// CountBins counts warehouse bins matching the optional filter.
func (api *WarehouseAPI) CountBins(filter *WarehouseBinFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_wh_count_bins(api.commerce.handle, cJSON))
}

// DeleteBin deletes an empty bin.
func (api *WarehouseAPI) DeleteBin(id int32) error {
	return parseCoreV2Unit(C.stateset_wh_delete_bin(api.commerce.handle, C.int(id)))
}

// GetBinLevels retrieves all SKU stock lines held in a bin.
func (api *WarehouseAPI) GetBinLevels(binID int32) ([]BinLevel, error) {
	return parseStorefrontJSONArray[BinLevel](C.stateset_wh_get_bin_levels(api.commerce.handle, C.int(binID)))
}

// GetBinLevelsForSKU retrieves bin levels for a SKU across a warehouse.
func (api *WarehouseAPI) GetBinLevelsForSKU(warehouseID int32, sku string) ([]BinLevel, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSONArray[BinLevel](C.stateset_wh_get_bin_levels_for_sku(api.commerce.handle, C.int(warehouseID), cSKU))
}

// AdjustBinLevel applies a signed adjustment to a bin's stock level.
func (api *WarehouseAPI) AdjustBinLevel(input AdjustBinLevelInput) (*BinLevel, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BinLevel](C.stateset_wh_adjust_bin_level(api.commerce.handle, cJSON))
}

// MoveBetweenBins moves stock between two bins of the same warehouse.
func (api *WarehouseAPI) MoveBetweenBins(input MoveBetweenBinsInput) (*BinMovement, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BinMovement](C.stateset_wh_move_between_bins(api.commerce.handle, cJSON))
}

// ReconcileBins compares summed bin stock against warehouse-level stock for a SKU.
func (api *WarehouseAPI) ReconcileBins(warehouseID int32, sku string) (*BinReconciliation, error) {
	cSKU := C.CString(sku)
	defer C.free(unsafe.Pointer(cSKU))
	return parseStorefrontJSON[BinReconciliation](C.stateset_wh_reconcile_bins(api.commerce.handle, C.int(warehouseID), cSKU))
}

// =============================================================================
// Fulfillment (Waves, Picks, Packs, Cartons, Ships) Models & API
// =============================================================================

// Wave represents a fulfillment picking wave.
type Wave struct {
	ID                 string  `json:"id"`
	WaveNumber         string  `json:"wave_number"`
	WarehouseID        int32   `json:"warehouse_id"`
	Status             string  `json:"status"`
	OrderCount         int32   `json:"order_count"`
	PickCount          int32   `json:"pick_count"`
	CompletedPickCount int32   `json:"completed_pick_count"`
	Priority           int32   `json:"priority"`
	StartedAt          *string `json:"started_at,omitempty"`
	CompletedAt        *string `json:"completed_at,omitempty"`
	Notes              *string `json:"notes,omitempty"`
	CreatedBy          *string `json:"created_by,omitempty"`
	CreatedAt          string  `json:"created_at"`
	UpdatedAt          string  `json:"updated_at"`
}

// CreateWaveInput configures creating a wave.
type CreateWaveInput struct {
	WarehouseID int32    `json:"warehouse_id"`
	OrderIDs    []string `json:"order_ids"`
	Priority    *int32   `json:"priority,omitempty"`
	Notes       *string  `json:"notes,omitempty"`
	CreatedBy   *string  `json:"created_by,omitempty"`
}

// WaveFilter filters wave listings and counts.
type WaveFilter struct {
	WarehouseID *int32  `json:"warehouse_id,omitempty"`
	Status      *string `json:"status,omitempty"`
	FromDate    *string `json:"from_date,omitempty"`
	ToDate      *string `json:"to_date,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// PickTask represents a warehouse pick task.
type PickTask struct {
	ID                 string  `json:"id"`
	WaveID             *string `json:"wave_id,omitempty"`
	OrderID            string  `json:"order_id"`
	OrderItemID        string  `json:"order_item_id"`
	WarehouseID        int32   `json:"warehouse_id"`
	Status             string  `json:"status"`
	SKU                string  `json:"sku"`
	ProductName        *string `json:"product_name,omitempty"`
	SourceLocationID   int32   `json:"source_location_id"`
	SourceLocationCode *string `json:"source_location_code,omitempty"`
	QuantityRequested  string  `json:"quantity_requested"`
	QuantityPicked     string  `json:"quantity_picked"`
	QuantityShort      string  `json:"quantity_short"`
	LotID              *string `json:"lot_id,omitempty"`
	SerialNumber       *string `json:"serial_number,omitempty"`
	AssignedTo         *string `json:"assigned_to,omitempty"`
	Priority           int32   `json:"priority"`
	PickSequence       int32   `json:"pick_sequence"`
	StartedAt          *string `json:"started_at,omitempty"`
	CompletedAt        *string `json:"completed_at,omitempty"`
	Notes              *string `json:"notes,omitempty"`
	CreatedAt          string  `json:"created_at"`
	UpdatedAt          string  `json:"updated_at"`
}

// CreatePickTaskInput configures creating a pick task.
type CreatePickTaskInput struct {
	WaveID            *string `json:"wave_id,omitempty"`
	OrderID           string  `json:"order_id"`
	OrderItemID       string  `json:"order_item_id"`
	WarehouseID       int32   `json:"warehouse_id"`
	SKU               string  `json:"sku"`
	ProductName       *string `json:"product_name,omitempty"`
	SourceLocationID  int32   `json:"source_location_id"`
	QuantityRequested string  `json:"quantity_requested"`
	LotID             *string `json:"lot_id,omitempty"`
	SerialNumber      *string `json:"serial_number,omitempty"`
	Priority          *int32  `json:"priority,omitempty"`
	Notes             *string `json:"notes,omitempty"`
}

// CompletePickInput configures completing a pick task.
type CompletePickInput struct {
	PickID         string  `json:"pick_id"`
	QuantityPicked string  `json:"quantity_picked"`
	QuantityShort  *string `json:"quantity_short,omitempty"`
	ShortReason    *string `json:"short_reason,omitempty"`
	LotID          *string `json:"lot_id,omitempty"`
	SerialNumber   *string `json:"serial_number,omitempty"`
	CompletedBy    *string `json:"completed_by,omitempty"`
}

// PickTaskFilter filters pick task listings and counts.
type PickTaskFilter struct {
	WarehouseID *int32  `json:"warehouse_id,omitempty"`
	WaveID      *string `json:"wave_id,omitempty"`
	OrderID     *string `json:"order_id,omitempty"`
	Status      *string `json:"status,omitempty"`
	AssignedTo  *string `json:"assigned_to,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// PackTask represents a packing station task.
type PackTask struct {
	ID             string  `json:"id"`
	OrderID        string  `json:"order_id"`
	ShipmentID     *string `json:"shipment_id,omitempty"`
	Status         string  `json:"status"`
	CartonCount    int32   `json:"carton_count"`
	TotalWeightKg  *string `json:"total_weight_kg,omitempty"`
	AssignedTo     *string `json:"assigned_to,omitempty"`
	PackingStation *string `json:"packing_station,omitempty"`
	StartedAt      *string `json:"started_at,omitempty"`
	CompletedAt    *string `json:"completed_at,omitempty"`
	Notes          *string `json:"notes,omitempty"`
	CreatedAt      string  `json:"created_at"`
	UpdatedAt      string  `json:"updated_at"`
}

// CreatePackTaskInput configures creating a pack task.
type CreatePackTaskInput struct {
	OrderID string  `json:"order_id"`
	Notes   *string `json:"notes,omitempty"`
}

// PackTaskFilter filters pack task listings and counts.
type PackTaskFilter struct {
	OrderID    *string `json:"order_id,omitempty"`
	Status     *string `json:"status,omitempty"`
	AssignedTo *string `json:"assigned_to,omitempty"`
	Limit      *uint32 `json:"limit,omitempty"`
	Offset     *uint32 `json:"offset,omitempty"`
}

// Carton represents a package inside a pack task.
type Carton struct {
	ID             string  `json:"id"`
	PackTaskID     string  `json:"pack_task_id"`
	CartonNumber   string  `json:"carton_number"`
	PackageType    string  `json:"package_type"`
	WeightKg       *string `json:"weight_kg,omitempty"`
	LengthCm       *string `json:"length_cm,omitempty"`
	WidthCm        *string `json:"width_cm,omitempty"`
	HeightCm       *string `json:"height_cm,omitempty"`
	TrackingNumber *string `json:"tracking_number,omitempty"`
	LabelPrinted   bool    `json:"label_printed"`
	CreatedAt      string  `json:"created_at"`
}

// AddCartonInput configures adding a carton to a pack task.
type AddCartonInput struct {
	PackTaskID  string  `json:"pack_task_id"`
	PackageType string  `json:"package_type,omitempty"`
	WeightKg    *string `json:"weight_kg,omitempty"`
	LengthCm    *string `json:"length_cm,omitempty"`
	WidthCm     *string `json:"width_cm,omitempty"`
	HeightCm    *string `json:"height_cm,omitempty"`
}

// CartonItem represents a packed SKU item inside a carton.
type CartonItem struct {
	ID           string  `json:"id"`
	CartonID     string  `json:"carton_id"`
	SKU          string  `json:"sku"`
	Quantity     string  `json:"quantity"`
	LotID        *string `json:"lot_id,omitempty"`
	SerialNumber *string `json:"serial_number,omitempty"`
}

// AddCartonItemInput configures placing an item into a carton.
type AddCartonItemInput struct {
	CartonID     string  `json:"carton_id"`
	SKU          string  `json:"sku"`
	Quantity     string  `json:"quantity"`
	LotID        *string `json:"lot_id,omitempty"`
	SerialNumber *string `json:"serial_number,omitempty"`
}

// ShipTask represents a final carrier shipping handoff task.
type ShipTask struct {
	ID             string  `json:"id"`
	OrderID        string  `json:"order_id"`
	ShipmentID     string  `json:"shipment_id"`
	PackTaskID     string  `json:"pack_task_id"`
	Status         string  `json:"status"`
	Carrier        *string `json:"carrier,omitempty"`
	ServiceLevel   *string `json:"service_level,omitempty"`
	TrackingNumber *string `json:"tracking_number,omitempty"`
	LabelURL       *string `json:"label_url,omitempty"`
	ShippingCost   *string `json:"shipping_cost,omitempty"`
	AssignedTo     *string `json:"assigned_to,omitempty"`
	ShippedAt      *string `json:"shipped_at,omitempty"`
	Notes          *string `json:"notes,omitempty"`
	CreatedAt      string  `json:"created_at"`
	UpdatedAt      string  `json:"updated_at"`
}

// CreateShipTaskInput configures creating a ship task.
type CreateShipTaskInput struct {
	OrderID      string  `json:"order_id"`
	ShipmentID   string  `json:"shipment_id"`
	PackTaskID   string  `json:"pack_task_id"`
	Carrier      *string `json:"carrier,omitempty"`
	ServiceLevel *string `json:"service_level,omitempty"`
	Notes        *string `json:"notes,omitempty"`
}

// CompleteShipInput configures completing a ship task with tracking details.
type CompleteShipInput struct {
	ShipTaskID     string  `json:"ship_task_id"`
	TrackingNumber string  `json:"tracking_number"`
	ShippingCost   *string `json:"shipping_cost,omitempty"`
	ShippedBy      *string `json:"shipped_by,omitempty"`
}

// ShipTaskFilter filters ship task listings and counts.
type ShipTaskFilter struct {
	OrderID *string `json:"order_id,omitempty"`
	Status  *string `json:"status,omitempty"`
	Carrier *string `json:"carrier,omitempty"`
	Limit   *uint32 `json:"limit,omitempty"`
	Offset  *uint32 `json:"offset,omitempty"`
}

// FulfillmentAPI provides wave, pick, pack, carton, and ship operations.
type FulfillmentAPI struct {
	commerce *Commerce
}

// CreateWave creates a new picking wave.
func (api *FulfillmentAPI) CreateWave(input CreateWaveInput) (*Wave, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Wave](C.stateset_fulfill_create_wave(api.commerce.handle, cJSON))
}

// GetWave retrieves a wave by ID.
func (api *FulfillmentAPI) GetWave(id string) (*Wave, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Wave](C.stateset_fulfill_get_wave(api.commerce.handle, cID))
}

// GetWaveByNumber retrieves a wave by wave number.
func (api *FulfillmentAPI) GetWaveByNumber(number string) (*Wave, error) {
	cNumber := C.CString(number)
	defer C.free(unsafe.Pointer(cNumber))
	return parseOptionalStorefrontJSON[Wave](C.stateset_fulfill_get_wave_by_number(api.commerce.handle, cNumber))
}

// ListWaves lists waves matching the optional filter.
func (api *FulfillmentAPI) ListWaves(filter *WaveFilter) ([]Wave, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Wave](C.stateset_fulfill_list_waves(api.commerce.handle, cJSON))
}

// ReleaseWave releases a draft wave for floor picking.
func (api *FulfillmentAPI) ReleaseWave(id string) (*Wave, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Wave](C.stateset_fulfill_release_wave(api.commerce.handle, cID))
}

// CompleteWave marks a wave as completed.
func (api *FulfillmentAPI) CompleteWave(id string) (*Wave, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Wave](C.stateset_fulfill_complete_wave(api.commerce.handle, cID))
}

// CancelWave cancels a wave.
func (api *FulfillmentAPI) CancelWave(id string) (*Wave, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Wave](C.stateset_fulfill_cancel_wave(api.commerce.handle, cID))
}

// GetWaveOrders returns all order IDs assigned to a wave.
func (api *FulfillmentAPI) GetWaveOrders(waveID string) ([]string, error) {
	cWaveID := C.CString(waveID)
	defer C.free(unsafe.Pointer(cWaveID))
	return parseStorefrontJSONArray[string](C.stateset_fulfill_get_wave_orders(api.commerce.handle, cWaveID))
}

// CountWaves counts waves matching the optional filter.
func (api *FulfillmentAPI) CountWaves(filter *WaveFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_fulfill_count_waves(api.commerce.handle, cJSON))
}

// CreatePick creates a pick task.
func (api *FulfillmentAPI) CreatePick(input CreatePickTaskInput) (*PickTask, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PickTask](C.stateset_fulfill_create_pick(api.commerce.handle, cJSON))
}

// GetPick retrieves a pick task by ID.
func (api *FulfillmentAPI) GetPick(id string) (*PickTask, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[PickTask](C.stateset_fulfill_get_pick(api.commerce.handle, cID))
}

// ListPicks lists pick tasks matching the optional filter.
func (api *FulfillmentAPI) ListPicks(filter *PickTaskFilter) ([]PickTask, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PickTask](C.stateset_fulfill_list_picks(api.commerce.handle, cJSON))
}

// AssignPick assigns a pick task to a worker.
func (api *FulfillmentAPI) AssignPick(id, assignedTo string) (*PickTask, error) {
	cID := C.CString(id)
	cAssignee := C.CString(assignedTo)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAssignee))
	return parseStorefrontJSON[PickTask](C.stateset_fulfill_assign_pick(api.commerce.handle, cID, cAssignee))
}

// StartPick starts a pick task.
func (api *FulfillmentAPI) StartPick(id string) (*PickTask, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PickTask](C.stateset_fulfill_start_pick(api.commerce.handle, cID))
}

// CompletePick completes a pick task with exact-decimal picked/short quantities.
func (api *FulfillmentAPI) CompletePick(input CompletePickInput) (*PickTask, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PickTask](C.stateset_fulfill_complete_pick(api.commerce.handle, cJSON))
}

// ReportShort reports a short pick with an exact-decimal short quantity and reason.
func (api *FulfillmentAPI) ReportShort(id, shortQty, reason string) (*PickTask, error) {
	cID := C.CString(id)
	cQty := C.CString(shortQty)
	cReason := C.CString(reason)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cQty))
	defer C.free(unsafe.Pointer(cReason))
	return parseStorefrontJSON[PickTask](C.stateset_fulfill_report_short(api.commerce.handle, cID, cQty, cReason))
}

// CancelPick cancels a pick task.
func (api *FulfillmentAPI) CancelPick(id string) (*PickTask, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PickTask](C.stateset_fulfill_cancel_pick(api.commerce.handle, cID))
}

// GetPicksForOrder retrieves all pick tasks for an order.
func (api *FulfillmentAPI) GetPicksForOrder(orderID string) ([]PickTask, error) {
	cOrderID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cOrderID))
	return parseStorefrontJSONArray[PickTask](C.stateset_fulfill_get_picks_for_order(api.commerce.handle, cOrderID))
}

// GetPicksForWave retrieves all pick tasks in a wave.
func (api *FulfillmentAPI) GetPicksForWave(waveID string) ([]PickTask, error) {
	cWaveID := C.CString(waveID)
	defer C.free(unsafe.Pointer(cWaveID))
	return parseStorefrontJSONArray[PickTask](C.stateset_fulfill_get_picks_for_wave(api.commerce.handle, cWaveID))
}

// CountPicks counts pick tasks matching the optional filter.
func (api *FulfillmentAPI) CountPicks(filter *PickTaskFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_fulfill_count_picks(api.commerce.handle, cJSON))
}

// CreatePack creates a pack task for an order.
func (api *FulfillmentAPI) CreatePack(input CreatePackTaskInput) (*PackTask, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PackTask](C.stateset_fulfill_create_pack(api.commerce.handle, cJSON))
}

// GetPack retrieves a pack task by ID.
func (api *FulfillmentAPI) GetPack(id string) (*PackTask, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[PackTask](C.stateset_fulfill_get_pack(api.commerce.handle, cID))
}

// ListPacks lists pack tasks matching the optional filter.
func (api *FulfillmentAPI) ListPacks(filter *PackTaskFilter) ([]PackTask, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PackTask](C.stateset_fulfill_list_packs(api.commerce.handle, cJSON))
}

// AssignPack assigns a pack task to a worker.
func (api *FulfillmentAPI) AssignPack(id, assignedTo string) (*PackTask, error) {
	cID := C.CString(id)
	cAssignee := C.CString(assignedTo)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAssignee))
	return parseStorefrontJSON[PackTask](C.stateset_fulfill_assign_pack(api.commerce.handle, cID, cAssignee))
}

// StartPack starts packing for a pack task.
func (api *FulfillmentAPI) StartPack(id string) (*PackTask, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PackTask](C.stateset_fulfill_start_pack(api.commerce.handle, cID))
}

// CompletePack completes a pack task.
func (api *FulfillmentAPI) CompletePack(id string) (*PackTask, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PackTask](C.stateset_fulfill_complete_pack(api.commerce.handle, cID))
}

// AddCarton adds a carton to a pack task.
func (api *FulfillmentAPI) AddCarton(input AddCartonInput) (*Carton, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Carton](C.stateset_fulfill_add_carton(api.commerce.handle, cJSON))
}

// AddCartonItem adds an item to a carton.
func (api *FulfillmentAPI) AddCartonItem(input AddCartonItemInput) (*CartonItem, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[CartonItem](C.stateset_fulfill_add_carton_item(api.commerce.handle, cJSON))
}

// GetCartons retrieves all cartons belonging to a pack task.
func (api *FulfillmentAPI) GetCartons(packTaskID string) ([]Carton, error) {
	cPackID := C.CString(packTaskID)
	defer C.free(unsafe.Pointer(cPackID))
	return parseStorefrontJSONArray[Carton](C.stateset_fulfill_get_cartons(api.commerce.handle, cPackID))
}

// GetCartonItems retrieves all items inside a carton.
func (api *FulfillmentAPI) GetCartonItems(cartonID string) ([]CartonItem, error) {
	cCartonID := C.CString(cartonID)
	defer C.free(unsafe.Pointer(cCartonID))
	return parseStorefrontJSONArray[CartonItem](C.stateset_fulfill_get_carton_items(api.commerce.handle, cCartonID))
}

// MarkLabelPrinted marks a carton's shipping label as printed.
func (api *FulfillmentAPI) MarkLabelPrinted(cartonID string) (*Carton, error) {
	cCartonID := C.CString(cartonID)
	defer C.free(unsafe.Pointer(cCartonID))
	return parseStorefrontJSON[Carton](C.stateset_fulfill_mark_label_printed(api.commerce.handle, cCartonID))
}

// CancelPack cancels a pack task.
func (api *FulfillmentAPI) CancelPack(id string) (*PackTask, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PackTask](C.stateset_fulfill_cancel_pack(api.commerce.handle, cID))
}

// CountPacks counts pack tasks matching the optional filter.
func (api *FulfillmentAPI) CountPacks(filter *PackTaskFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_fulfill_count_packs(api.commerce.handle, cJSON))
}

// CreateShip creates a ship task.
func (api *FulfillmentAPI) CreateShip(input CreateShipTaskInput) (*ShipTask, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ShipTask](C.stateset_fulfill_create_ship(api.commerce.handle, cJSON))
}

// GetShip retrieves a ship task by ID.
func (api *FulfillmentAPI) GetShip(id string) (*ShipTask, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[ShipTask](C.stateset_fulfill_get_ship(api.commerce.handle, cID))
}

// ListShips lists ship tasks matching the optional filter.
func (api *FulfillmentAPI) ListShips(filter *ShipTaskFilter) ([]ShipTask, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[ShipTask](C.stateset_fulfill_list_ships(api.commerce.handle, cJSON))
}

// AssignShip assigns a ship task to a worker.
func (api *FulfillmentAPI) AssignShip(id, assignedTo string) (*ShipTask, error) {
	cID := C.CString(id)
	cAssignee := C.CString(assignedTo)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAssignee))
	return parseStorefrontJSON[ShipTask](C.stateset_fulfill_assign_ship(api.commerce.handle, cID, cAssignee))
}

// PrintLabel records shipping label printing on a ship task.
func (api *FulfillmentAPI) PrintLabel(id, labelURL string) (*ShipTask, error) {
	cID := C.CString(id)
	cURL := C.CString(labelURL)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cURL))
	return parseStorefrontJSON[ShipTask](C.stateset_fulfill_print_label(api.commerce.handle, cID, cURL))
}

// CompleteShip completes shipping with tracking number and exact-decimal cost.
func (api *FulfillmentAPI) CompleteShip(input CompleteShipInput) (*ShipTask, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[ShipTask](C.stateset_fulfill_complete_ship(api.commerce.handle, cJSON))
}

// CancelShip cancels a ship task.
func (api *FulfillmentAPI) CancelShip(id string) (*ShipTask, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[ShipTask](C.stateset_fulfill_cancel_ship(api.commerce.handle, cID))
}

// CountShips counts ship tasks matching the optional filter.
func (api *FulfillmentAPI) CountShips(filter *ShipTaskFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_fulfill_count_ships(api.commerce.handle, cJSON))
}

// CreatePicksForOrder creates pick tasks for all items in an order from a warehouse.
func (api *FulfillmentAPI) CreatePicksForOrder(orderID string, warehouseID int32) ([]PickTask, error) {
	cOrderID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cOrderID))
	return parseStorefrontJSONArray[PickTask](C.stateset_fulfill_create_picks_for_order(api.commerce.handle, cOrderID, C.int(warehouseID)))
}

// IsOrderReadyToPack reports whether all picks for an order are complete.
func (api *FulfillmentAPI) IsOrderReadyToPack(orderID string) (bool, error) {
	cOrderID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cOrderID))
	return parseCoreV2Bool(C.stateset_fulfill_is_order_ready_to_pack(api.commerce.handle, cOrderID))
}

// IsOrderReadyToShip reports whether packing is complete for an order.
func (api *FulfillmentAPI) IsOrderReadyToShip(orderID string) (bool, error) {
	cOrderID := C.CString(orderID)
	defer C.free(unsafe.Pointer(cOrderID))
	return parseCoreV2Bool(C.stateset_fulfill_is_order_ready_to_ship(api.commerce.handle, cOrderID))
}

// CreateWavesBatch creates multiple waves in a batch.
func (api *FulfillmentAPI) CreateWavesBatch(inputs []CreateWaveInput) (*BatchResult[Wave], error) {
	payload, err := marshalCoreV2JSON(inputs)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BatchResult[Wave]](C.stateset_fulfill_create_waves_batch(api.commerce.handle, cJSON))
}

// GetPicksBatch retrieves multiple pick tasks by ID.
func (api *FulfillmentAPI) GetPicksBatch(ids []string) ([]PickTask, error) {
	payload, err := marshalCoreV2JSON(ids)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PickTask](C.stateset_fulfill_get_picks_batch(api.commerce.handle, cJSON))
}

// =============================================================================
// Receiving & Put-Away Models & API
// =============================================================================

// Receipt represents a goods receipt document (ASN/receiving report).
type Receipt struct {
	ID                        string  `json:"id"`
	ReceiptNumber             string  `json:"receipt_number"`
	ReceiptType               string  `json:"receipt_type"`
	Status                    string  `json:"status"`
	ReferenceType             *string `json:"reference_type,omitempty"`
	ReferenceID               *string `json:"reference_id,omitempty"`
	SupplierID                *string `json:"supplier_id,omitempty"`
	WarehouseID               int32   `json:"warehouse_id"`
	Carrier                   *string `json:"carrier,omitempty"`
	TrackingNumber            *string `json:"tracking_number,omitempty"`
	ExpectedDate              *string `json:"expected_date,omitempty"`
	ReceivedDate              *string `json:"received_date,omitempty"`
	CompletedDate             *string `json:"completed_date,omitempty"`
	ExpectedQuantity          string  `json:"expected_quantity"`
	ReceivedQuantity          string  `json:"received_quantity"`
	PendingInspectionQuantity string  `json:"pending_inspection_quantity"`
	PutAwayQuantity           string  `json:"put_away_quantity"`
	Notes                     *string `json:"notes,omitempty"`
	CreatedBy                 *string `json:"created_by,omitempty"`
	CreatedAt                 string  `json:"created_at"`
	UpdatedAt                 string  `json:"updated_at"`
}

// ReceiptItem represents a line item on a goods receipt.
type ReceiptItem struct {
	ID               string  `json:"id"`
	ReceiptID        string  `json:"receipt_id"`
	LineNumber       int32   `json:"line_number"`
	SKU              string  `json:"sku"`
	Description      *string `json:"description,omitempty"`
	POLineID         *string `json:"po_line_id,omitempty"`
	ExpectedQuantity string  `json:"expected_quantity"`
	ReceivedQuantity string  `json:"received_quantity"`
	RejectedQuantity string  `json:"rejected_quantity"`
	UnitCost         *string `json:"unit_cost,omitempty"`
	LotNumber        *string `json:"lot_number,omitempty"`
	SerialNumbers    *string `json:"serial_numbers,omitempty"`
	ExpirationDate   *string `json:"expiration_date,omitempty"`
	Status           string  `json:"status"`
	Notes            *string `json:"notes,omitempty"`
	CreatedAt        string  `json:"created_at"`
	UpdatedAt        string  `json:"updated_at"`
}

// CreateReceiptItemInput specifies one expected line when creating a receipt.
type CreateReceiptItemInput struct {
	SKU              string  `json:"sku"`
	Description      *string `json:"description,omitempty"`
	POLineID         *string `json:"po_line_id,omitempty"`
	ExpectedQuantity string  `json:"expected_quantity"`
	UnitCost         *string `json:"unit_cost,omitempty"`
	LotNumber        *string `json:"lot_number,omitempty"`
	ExpirationDate   *string `json:"expiration_date,omitempty"`
	Notes            *string `json:"notes,omitempty"`
}

// CreateReceiptInput configures creating a receipt.
type CreateReceiptInput struct {
	ReceiptNumber  *string                  `json:"receipt_number,omitempty"`
	ReceiptType    string                   `json:"receipt_type,omitempty"`
	ReferenceType  *string                  `json:"reference_type,omitempty"`
	ReferenceID    *string                  `json:"reference_id,omitempty"`
	SupplierID     *string                  `json:"supplier_id,omitempty"`
	WarehouseID    int32                    `json:"warehouse_id"`
	Carrier        *string                  `json:"carrier,omitempty"`
	TrackingNumber *string                  `json:"tracking_number,omitempty"`
	ExpectedDate   *string                  `json:"expected_date,omitempty"`
	Notes          *string                  `json:"notes,omitempty"`
	CreatedBy      *string                  `json:"created_by,omitempty"`
	Items          []CreateReceiptItemInput `json:"items,omitempty"`
}

// UpdateReceiptInput configures updating receipt header details.
type UpdateReceiptInput struct {
	Carrier        *string `json:"carrier,omitempty"`
	TrackingNumber *string `json:"tracking_number,omitempty"`
	ExpectedDate   *string `json:"expected_date,omitempty"`
	Notes          *string `json:"notes,omitempty"`
}

// ReceiveItemLineInput specifies actual received/rejected quantities for a receipt line.
type ReceiveItemLineInput struct {
	ReceiptItemID    string   `json:"receipt_item_id"`
	QuantityReceived string   `json:"quantity_received"`
	QuantityRejected *string  `json:"quantity_rejected,omitempty"`
	RejectionReason  *string  `json:"rejection_reason,omitempty"`
	LotNumber        *string  `json:"lot_number,omitempty"`
	SerialNumbers    []string `json:"serial_numbers,omitempty"`
	ExpirationDate   *string  `json:"expiration_date,omitempty"`
	Notes            *string  `json:"notes,omitempty"`
}

// ReceiveItemsInput configures receiving items against a receipt.
type ReceiveItemsInput struct {
	ReceiptID           string                 `json:"receipt_id"`
	Items               []ReceiveItemLineInput `json:"items"`
	ReceivingLocationID *int32                 `json:"receiving_location_id,omitempty"`
	ReceivedBy          *string                `json:"received_by,omitempty"`
}

// ReceiptFilter filters receipt listings and counts.
type ReceiptFilter struct {
	WarehouseID *int32  `json:"warehouse_id,omitempty"`
	ReceiptType *string `json:"receipt_type,omitempty"`
	Status      *string `json:"status,omitempty"`
	SupplierID  *string `json:"supplier_id,omitempty"`
	ReferenceID *string `json:"reference_id,omitempty"`
	FromDate    *string `json:"from_date,omitempty"`
	ToDate      *string `json:"to_date,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// PutAway represents a put-away task moving received goods into storage.
type PutAway struct {
	ID             string  `json:"id"`
	ReceiptID      string  `json:"receipt_id"`
	ReceiptItemID  string  `json:"receipt_item_id"`
	SKU            string  `json:"sku"`
	FromLocationID *int32  `json:"from_location_id,omitempty"`
	ToLocationID   int32   `json:"to_location_id"`
	Quantity       string  `json:"quantity"`
	LotID          *string `json:"lot_id,omitempty"`
	Status         string  `json:"status"`
	AssignedTo     *string `json:"assigned_to,omitempty"`
	StartedAt      *string `json:"started_at,omitempty"`
	CompletedAt    *string `json:"completed_at,omitempty"`
	Notes          *string `json:"notes,omitempty"`
	CreatedAt      string  `json:"created_at"`
}

// CreatePutAwayInput configures creating a put-away task.
type CreatePutAwayInput struct {
	ReceiptID      string  `json:"receipt_id"`
	ReceiptItemID  string  `json:"receipt_item_id"`
	SKU            string  `json:"sku"`
	FromLocationID *int32  `json:"from_location_id,omitempty"`
	ToLocationID   int32   `json:"to_location_id"`
	Quantity       string  `json:"quantity"`
	LotID          *string `json:"lot_id,omitempty"`
	AssignedTo     *string `json:"assigned_to,omitempty"`
	Notes          *string `json:"notes,omitempty"`
}

// CompletePutAwayInput configures completing a put-away task.
type CompletePutAwayInput struct {
	PutAwayID        string  `json:"put_away_id"`
	ActualLocationID *int32  `json:"actual_location_id,omitempty"`
	CompletedBy      *string `json:"completed_by,omitempty"`
	Notes            *string `json:"notes,omitempty"`
}

// PutAwayFilter filters put-away task listings and counts.
type PutAwayFilter struct {
	ReceiptID   *string `json:"receipt_id,omitempty"`
	WarehouseID *int32  `json:"warehouse_id,omitempty"`
	Status      *string `json:"status,omitempty"`
	AssignedTo  *string `json:"assigned_to,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// ReceivingAPI provides goods receipt and put-away operations.
type ReceivingAPI struct {
	commerce *Commerce
}

// CreateReceipt creates a new receipt.
func (api *ReceivingAPI) CreateReceipt(input CreateReceiptInput) (*Receipt, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Receipt](C.stateset_recv_create_receipt(api.commerce.handle, cJSON))
}

// GetReceipt retrieves a receipt by ID.
func (api *ReceivingAPI) GetReceipt(id string) (*Receipt, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[Receipt](C.stateset_recv_get_receipt(api.commerce.handle, cID))
}

// GetReceiptByNumber retrieves a receipt by receipt number.
func (api *ReceivingAPI) GetReceiptByNumber(number string) (*Receipt, error) {
	cNumber := C.CString(number)
	defer C.free(unsafe.Pointer(cNumber))
	return parseOptionalStorefrontJSON[Receipt](C.stateset_recv_get_receipt_by_number(api.commerce.handle, cNumber))
}

// UpdateReceipt updates receipt header fields.
func (api *ReceivingAPI) UpdateReceipt(id string, input UpdateReceiptInput) (*Receipt, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cID := C.CString(id)
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Receipt](C.stateset_recv_update_receipt(api.commerce.handle, cID, cJSON))
}

// ListReceipts lists receipts matching the optional filter.
func (api *ReceivingAPI) ListReceipts(filter *ReceiptFilter) ([]Receipt, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Receipt](C.stateset_recv_list_receipts(api.commerce.handle, cJSON))
}

// DeleteReceipt deletes a receipt that is still in expected status.
func (api *ReceivingAPI) DeleteReceipt(id string) error {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseCoreV2Unit(C.stateset_recv_delete_receipt(api.commerce.handle, cID))
}

// StartReceiving transitions a receipt from expected to in_progress.
func (api *ReceivingAPI) StartReceiving(id string) (*Receipt, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Receipt](C.stateset_recv_start_receiving(api.commerce.handle, cID))
}

// ReceiveItems records received quantities against a receipt.
func (api *ReceivingAPI) ReceiveItems(input ReceiveItemsInput) (*Receipt, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[Receipt](C.stateset_recv_receive_items(api.commerce.handle, cJSON))
}

// CompleteReceiving completes receiving for a receipt.
func (api *ReceivingAPI) CompleteReceiving(id string) (*Receipt, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Receipt](C.stateset_recv_complete_receiving(api.commerce.handle, cID))
}

// CancelReceipt cancels a receipt before goods are received.
func (api *ReceivingAPI) CancelReceipt(id string) (*Receipt, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[Receipt](C.stateset_recv_cancel_receipt(api.commerce.handle, cID))
}

// GetReceiptItems retrieves all line items for a receipt.
func (api *ReceivingAPI) GetReceiptItems(receiptID string) ([]ReceiptItem, error) {
	cID := C.CString(receiptID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[ReceiptItem](C.stateset_recv_get_receipt_items(api.commerce.handle, cID))
}

// CountReceipts counts receipts matching the optional filter.
func (api *ReceivingAPI) CountReceipts(filter *ReceiptFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_recv_count_receipts(api.commerce.handle, cJSON))
}

// CreatePutAway creates a put-away task for received items.
func (api *ReceivingAPI) CreatePutAway(input CreatePutAwayInput) (*PutAway, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PutAway](C.stateset_recv_create_put_away(api.commerce.handle, cJSON))
}

// GetPutAway retrieves a put-away task by ID.
func (api *ReceivingAPI) GetPutAway(id string) (*PutAway, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[PutAway](C.stateset_recv_get_put_away(api.commerce.handle, cID))
}

// ListPutAways lists put-away tasks matching the optional filter.
func (api *ReceivingAPI) ListPutAways(filter *PutAwayFilter) ([]PutAway, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[PutAway](C.stateset_recv_list_put_aways(api.commerce.handle, cJSON))
}

// AssignPutAway assigns a put-away task to a worker.
func (api *ReceivingAPI) AssignPutAway(id, assignedTo string) (*PutAway, error) {
	cID := C.CString(id)
	cAssignee := C.CString(assignedTo)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cAssignee))
	return parseStorefrontJSON[PutAway](C.stateset_recv_assign_put_away(api.commerce.handle, cID, cAssignee))
}

// StartPutAway starts a put-away task.
func (api *ReceivingAPI) StartPutAway(id string) (*PutAway, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PutAway](C.stateset_recv_start_put_away(api.commerce.handle, cID))
}

// CompletePutAway completes a put-away task.
func (api *ReceivingAPI) CompletePutAway(input CompletePutAwayInput) (*PutAway, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[PutAway](C.stateset_recv_complete_put_away(api.commerce.handle, cJSON))
}

// CancelPutAway cancels a put-away task.
func (api *ReceivingAPI) CancelPutAway(id string) (*PutAway, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[PutAway](C.stateset_recv_cancel_put_away(api.commerce.handle, cID))
}

// GetPendingPutAways returns pending put-away tasks for a receipt.
func (api *ReceivingAPI) GetPendingPutAways(receiptID string) ([]PutAway, error) {
	cID := C.CString(receiptID)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSONArray[PutAway](C.stateset_recv_get_pending_put_aways(api.commerce.handle, cID))
}

// CountPutAways counts put-away tasks matching the optional filter.
func (api *ReceivingAPI) CountPutAways(filter *PutAwayFilter) (uint64, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return 0, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseCoreV2Uint64(C.stateset_recv_count_put_aways(api.commerce.handle, cJSON))
}

// CreateReceiptFromPO creates a goods receipt from an existing purchase order.
func (api *ReceivingAPI) CreateReceiptFromPO(poID string, warehouseID int32) (*Receipt, error) {
	cPOID := C.CString(poID)
	defer C.free(unsafe.Pointer(cPOID))
	return parseStorefrontJSON[Receipt](C.stateset_recv_create_receipt_from_po(api.commerce.handle, cPOID, C.int(warehouseID)))
}

// CreateReceiptsBatch creates multiple receipts in a batch.
func (api *ReceivingAPI) CreateReceiptsBatch(inputs []CreateReceiptInput) (*BatchResult[Receipt], error) {
	payload, err := marshalCoreV2JSON(inputs)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[BatchResult[Receipt]](C.stateset_recv_create_receipts_batch(api.commerce.handle, cJSON))
}

// GetReceiptsBatch retrieves multiple receipts by ID.
func (api *ReceivingAPI) GetReceiptsBatch(ids []string) ([]Receipt, error) {
	payload, err := marshalCoreV2JSON(ids)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[Receipt](C.stateset_recv_get_receipts_batch(api.commerce.handle, cJSON))
}

// =============================================================================
// Inbound Shipments Models & API
// =============================================================================

// InboundShipmentItem represents one expected line on an inbound shipment (ASN).
type InboundShipmentItem struct {
	ID                string `json:"id"`
	InboundShipmentID string `json:"inbound_shipment_id"`
	ProductID         string `json:"product_id"`
	SKU               string `json:"sku"`
	QuantityExpected  string `json:"quantity_expected"`
	QuantityReceived  string `json:"quantity_received"`
}

// InboundShipment represents goods in transit from a supplier to a warehouse.
type InboundShipment struct {
	ID              string                `json:"id"`
	Number          string                `json:"number"`
	SupplierID      string                `json:"supplier_id"`
	PurchaseOrderID *string               `json:"purchase_order_id,omitempty"`
	WarehouseID     *string               `json:"warehouse_id,omitempty"`
	Carrier         *string               `json:"carrier,omitempty"`
	TrackingNumber  *string               `json:"tracking_number,omitempty"`
	Status          string                `json:"status"`
	Items           []InboundShipmentItem `json:"items"`
	ExpectedAt      *string               `json:"expected_at,omitempty"`
	ReceivedAt      *string               `json:"received_at,omitempty"`
	Notes           *string               `json:"notes,omitempty"`
	CreatedAt       string                `json:"created_at"`
	UpdatedAt       string                `json:"updated_at"`
}

// CreateInboundShipmentItemInput configures an expected line on a new inbound shipment.
type CreateInboundShipmentItemInput struct {
	ProductID        string `json:"product_id"`
	SKU              string `json:"sku"`
	QuantityExpected string `json:"quantity_expected"`
}

// CreateInboundShipmentInput configures creating an inbound shipment.
type CreateInboundShipmentInput struct {
	SupplierID      string                           `json:"supplier_id"`
	PurchaseOrderID *string                          `json:"purchase_order_id,omitempty"`
	WarehouseID     *string                          `json:"warehouse_id,omitempty"`
	Carrier         *string                          `json:"carrier,omitempty"`
	TrackingNumber  *string                          `json:"tracking_number,omitempty"`
	ExpectedAt      *string                          `json:"expected_at,omitempty"`
	Items           []CreateInboundShipmentItemInput `json:"items"`
	Notes           *string                          `json:"notes,omitempty"`
}

// InboundShipmentFilter filters inbound shipment listings.
type InboundShipmentFilter struct {
	SupplierID  *string `json:"supplier_id,omitempty"`
	WarehouseID *string `json:"warehouse_id,omitempty"`
	Status      *string `json:"status,omitempty"`
	Limit       *uint32 `json:"limit,omitempty"`
	Offset      *uint32 `json:"offset,omitempty"`
}

// InboundShipmentsAPI provides advance ship notice (ASN) operations.
type InboundShipmentsAPI struct {
	commerce *Commerce
}

// IsSupported reports whether inbound shipments are supported by the active database backend.
func (api *InboundShipmentsAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_inbound_is_supported(api.commerce.handle))
}

// Create creates a new inbound shipment.
func (api *InboundShipmentsAPI) Create(input CreateInboundShipmentInput) (*InboundShipment, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[InboundShipment](C.stateset_inbound_create(api.commerce.handle, cJSON))
}

// Get retrieves an inbound shipment by ID.
func (api *InboundShipmentsAPI) Get(id string) (*InboundShipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[InboundShipment](C.stateset_inbound_get(api.commerce.handle, cID))
}

// List lists inbound shipments matching the optional filter.
func (api *InboundShipmentsAPI) List(filter *InboundShipmentFilter) ([]InboundShipment, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[InboundShipment](C.stateset_inbound_list(api.commerce.handle, cJSON))
}

// MarkInTransit marks an inbound shipment as in transit.
func (api *InboundShipmentsAPI) MarkInTransit(id string) (*InboundShipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[InboundShipment](C.stateset_inbound_mark_in_transit(api.commerce.handle, cID))
}

// MarkArrived marks an inbound shipment as arrived at the destination warehouse.
func (api *InboundShipmentsAPI) MarkArrived(id string) (*InboundShipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[InboundShipment](C.stateset_inbound_mark_arrived(api.commerce.handle, cID))
}

// ReceiveLine records an exact-decimal quantity received against a single shipment line.
func (api *InboundShipmentsAPI) ReceiveLine(id, itemID, quantity string) (*InboundShipment, error) {
	cID := C.CString(id)
	cItemID := C.CString(itemID)
	cQty := C.CString(quantity)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cItemID))
	defer C.free(unsafe.Pointer(cQty))
	return parseStorefrontJSON[InboundShipment](C.stateset_inbound_receive_line(api.commerce.handle, cID, cItemID, cQty))
}

// Cancel cancels an inbound shipment.
func (api *InboundShipmentsAPI) Cancel(id string) (*InboundShipment, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[InboundShipment](C.stateset_inbound_cancel(api.commerce.handle, cID))
}

// =============================================================================
// Transfer Orders Models & API
// =============================================================================

// TransferOrderItem represents one line on a transfer order.
type TransferOrderItem struct {
	ID               string  `json:"id"`
	TransferOrderID  string  `json:"transfer_order_id"`
	ProductID        string  `json:"product_id"`
	SKU              string  `json:"sku"`
	LotID            *string `json:"lot_id,omitempty"`
	QuantityVariance string  `json:"quantity_variance"`
	Quantity         string  `json:"quantity"`
	QuantityShipped  string  `json:"quantity_shipped"`
	QuantityReceived string  `json:"quantity_received"`
}

// TransferOrder represents an inter-warehouse stock transfer document.
type TransferOrder struct {
	ID                     string              `json:"id"`
	Number                 string              `json:"number"`
	SourceWarehouseID      string              `json:"source_warehouse_id"`
	DestinationWarehouseID string              `json:"destination_warehouse_id"`
	SourceLocationID       *int32              `json:"source_location_id,omitempty"`
	DestinationLocationID  *int32              `json:"destination_location_id,omitempty"`
	Status                 string              `json:"status"`
	Items                  []TransferOrderItem `json:"items"`
	ExpectedAt             *string             `json:"expected_at,omitempty"`
	ShippedAt              *string             `json:"shipped_at,omitempty"`
	ReceivedAt             *string             `json:"received_at,omitempty"`
	Notes                  *string             `json:"notes,omitempty"`
	CreatedAt              string              `json:"created_at"`
	UpdatedAt              string              `json:"updated_at"`
}

// CreateTransferOrderItemInput configures one line on a new transfer order.
type CreateTransferOrderItemInput struct {
	SKU       string  `json:"sku"`
	LotID     *string `json:"lot_id,omitempty"`
	ProductID string  `json:"product_id"`
	Quantity  string  `json:"quantity"`
}

// CreateTransferOrderInput configures creating a transfer order.
type CreateTransferOrderInput struct {
	SourceLocationID       int32                          `json:"source_location_id"`
	DestinationLocationID  int32                          `json:"destination_location_id"`
	SourceWarehouseID      string                         `json:"source_warehouse_id"`
	DestinationWarehouseID string                         `json:"destination_warehouse_id"`
	Items                  []CreateTransferOrderItemInput `json:"items"`
	ExpectedAt             *string                        `json:"expected_at,omitempty"`
	Notes                  *string                        `json:"notes,omitempty"`
}

// TransferOrderFilter filters transfer order listings.
type TransferOrderFilter struct {
	Status                 *string `json:"status,omitempty"`
	SourceWarehouseID      *string `json:"source_warehouse_id,omitempty"`
	DestinationWarehouseID *string `json:"destination_warehouse_id,omitempty"`
	Limit                  *uint32 `json:"limit,omitempty"`
	Offset                 *uint32 `json:"offset,omitempty"`
}

// TransferOrdersAPI provides inter-warehouse stock transfer operations.
type TransferOrdersAPI struct {
	commerce *Commerce
}

// IsSupported reports whether transfer orders are supported by the active database backend.
func (api *TransferOrdersAPI) IsSupported() (bool, error) {
	return parseCoreV2Bool(C.stateset_transfer_is_supported(api.commerce.handle))
}

// Create creates a new transfer order.
func (api *TransferOrdersAPI) Create(input CreateTransferOrderInput) (*TransferOrder, error) {
	payload, err := marshalCoreV2JSON(input)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSON[TransferOrder](C.stateset_transfer_create(api.commerce.handle, cJSON))
}

// Get retrieves a transfer order by ID.
func (api *TransferOrdersAPI) Get(id string) (*TransferOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseOptionalStorefrontJSON[TransferOrder](C.stateset_transfer_get(api.commerce.handle, cID))
}

// List lists transfer orders matching the optional filter.
func (api *TransferOrdersAPI) List(filter *TransferOrderFilter) ([]TransferOrder, error) {
	payload, err := marshalCoreV2OptionalJSON(filter)
	if err != nil {
		return nil, err
	}
	cJSON := C.CString(payload)
	defer C.free(unsafe.Pointer(cJSON))
	return parseStorefrontJSONArray[TransferOrder](C.stateset_transfer_list(api.commerce.handle, cJSON))
}

// Ship marks a transfer order as shipped from the source warehouse.
func (api *TransferOrdersAPI) Ship(id string) (*TransferOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[TransferOrder](C.stateset_transfer_ship(api.commerce.handle, cID))
}

// ReceiveLine records an exact-decimal quantity received against a transfer order line.
func (api *TransferOrdersAPI) ReceiveLine(id, itemID, quantity string) (*TransferOrder, error) {
	cID := C.CString(id)
	cItemID := C.CString(itemID)
	cQty := C.CString(quantity)
	defer C.free(unsafe.Pointer(cID))
	defer C.free(unsafe.Pointer(cItemID))
	defer C.free(unsafe.Pointer(cQty))
	return parseStorefrontJSON[TransferOrder](C.stateset_transfer_receive_line(api.commerce.handle, cID, cItemID, cQty))
}

// CompleteReceiving closes receiving on a transfer order, recording any remaining shortage.
func (api *TransferOrdersAPI) CompleteReceiving(id string) (*TransferOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[TransferOrder](C.stateset_transfer_complete_receiving(api.commerce.handle, cID))
}

// Cancel cancels a transfer order.
func (api *TransferOrdersAPI) Cancel(id string) (*TransferOrder, error) {
	cID := C.CString(id)
	defer C.free(unsafe.Pointer(cID))
	return parseStorefrontJSON[TransferOrder](C.stateset_transfer_cancel(api.commerce.handle, cID))
}
