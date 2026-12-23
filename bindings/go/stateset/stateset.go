// Package stateset provides Go bindings for StateSet Embedded Commerce.
//
// StateSet is the SQLite of commerce - a zero-dependency, local-first
// commerce engine that runs anywhere.
//
// Example usage:
//
//	commerce, err := stateset.New("store.db")
//	if err != nil {
//	    log.Fatal(err)
//	}
//	defer commerce.Close()
//
//	customer, err := commerce.Customers().Create("alice@example.com", "Alice", "Smith", "")
//	if err != nil {
//	    log.Fatal(err)
//	}
//
//	fmt.Printf("Created customer: %s\n", customer.ID)
package stateset

/*
#cgo LDFLAGS: -L${SRCDIR}/../../../target/release -lstateset_go -lm -ldl -lpthread
#cgo linux LDFLAGS: -Wl,-rpath,${SRCDIR}/../../../target/release
#cgo darwin LDFLAGS: -Wl,-rpath,${SRCDIR}/../../../target/release

#include <stdlib.h>

typedef void* StateSetHandle;

// Memory management
extern void stateset_free_string(char* s);

// Commerce lifecycle
extern StateSetHandle stateset_new(const char* db_path);
extern void stateset_free(StateSetHandle handle);

// Customers API
extern char* stateset_customer_create(StateSetHandle handle, const char* email, const char* first_name, const char* last_name, const char* phone);
extern char* stateset_customer_get(StateSetHandle handle, const char* id);
extern char* stateset_customer_list(StateSetHandle handle);
extern int stateset_customer_delete(StateSetHandle handle, const char* id);

// Products API
extern char* stateset_product_create(StateSetHandle handle, const char* name, const char* sku, double price, const char* description);
extern char* stateset_product_get(StateSetHandle handle, const char* id);
extern char* stateset_product_publish(StateSetHandle handle, const char* id);
extern char* stateset_product_list(StateSetHandle handle);

// Orders API
extern char* stateset_order_create(StateSetHandle handle, const char* customer_id, const char* items_json, const char* currency);
extern char* stateset_order_get(StateSetHandle handle, const char* id);
extern char* stateset_order_list(StateSetHandle handle);
extern char* stateset_order_update_status(StateSetHandle handle, const char* id, const char* status);

// Inventory API
extern char* stateset_inventory_create_item(StateSetHandle handle, const char* sku, const char* name, double initial_quantity);
extern int stateset_inventory_adjust(StateSetHandle handle, const char* sku, double quantity_delta, const char* reason);
extern char* stateset_inventory_get_level(StateSetHandle handle, const char* sku);

// Carts API
extern char* stateset_cart_create(StateSetHandle handle, const char* customer_id, const char* currency);
extern char* stateset_cart_add_item(StateSetHandle handle, const char* cart_id, const char* variant_id, int quantity);
extern char* stateset_cart_get(StateSetHandle handle, const char* cart_id);

// Returns API
extern char* stateset_return_create(StateSetHandle handle, const char* order_id, const char* reason, const char* notes);
extern char* stateset_return_list(StateSetHandle handle);

// Payments API
extern char* stateset_payment_create(StateSetHandle handle, const char* order_id, double amount, const char* currency, const char* method);

// Analytics API
extern char* stateset_analytics_sales_summary(StateSetHandle handle, const char* period);
extern char* stateset_analytics_top_products(StateSetHandle handle, int limit);
extern char* stateset_analytics_top_customers(StateSetHandle handle, int limit);
*/
import "C"

import (
	"encoding/json"
	"errors"
	"unsafe"
)

// ErrNullHandle is returned when the commerce handle is null
var ErrNullHandle = errors.New("null commerce handle")

// ErrOperationFailed is returned when a native operation fails
var ErrOperationFailed = errors.New("operation failed")

// Commerce is the main entry point for the StateSet commerce engine
type Commerce struct {
	handle                   C.StateSetHandle
	customers                *CustomersAPI
	products                 *ProductsAPI
	orders                   *OrdersAPI
	inventory                *InventoryAPI
	carts                    *CartsAPI
	returns                  *ReturnsAPI
	payments                 *PaymentsAPI
	analytics                *AnalyticsAPI
	shipments                *ShipmentsAPI
	warranties               *WarrantiesAPI
	suppliers                *SuppliersAPI
	purchaseOrders           *PurchaseOrdersAPI
	invoices                 *InvoicesAPI
	bom                      *BOMAPI
	workOrders               *WorkOrdersAPI
	currency                 *CurrencyAPI
	kernelAudit              *KernelAuditAPI
	approvals                *ApprovalsAPI
	outbox                   *OutboxAPI
	giftCards                *GiftCardsAPI
	storeCredits             *StoreCreditsAPI
	promotions               *PromotionsAPI
	subscriptions            *SubscriptionsAPI
	generalLedger            *GeneralLedgerAPI
	tax                      *TaxAPI
	loyalty                  *LoyaltyAPI
	accountsPayable          *AccountsPayableAPI
	accountsReceivable       *AccountsReceivableAPI
	companies                *CompaniesAPI
	fraud                    *FraudAPI
	revenueRecognition       *RevenueRecognitionAPI
	credit                   *CreditAPI
	fixedAssets              *FixedAssetsAPI
	shippingZones            *ShippingZonesAPI
	reviews                  *ReviewsAPI
	wishlists                *WishlistsAPI
	segments                 *SegmentsAPI
	warehouse                *WarehouseAPI
	fulfillment              *FulfillmentAPI
	receiving                *ReceivingAPI
	inboundShipments         *InboundShipmentsAPI
	transferOrders           *TransferOrdersAPI
	productionBatches        *ProductionBatchesAPI
	quality                  *QualityAPI
	backorder                *BackorderAPI
	lots                     *LotsAPI
	serials                  *SerialsAPI
	costAccounting           *CostAccountingAPI
	paymentObligations       *PaymentObligationsAPI
	prepayments              *PrepaymentsAPI
	vendorCredits            *VendorCreditsAPI
	vendorReturns            *VendorReturnsAPI
	activityLogs             *ActivityLogsAPI
	channels                 *ChannelsAPI
	customObjects            *CustomObjectsAPI
	ediDocuments             *EdiDocumentsAPI
	integrationFieldMappings *IntegrationFieldMappingsAPI
	integrationMappings      *IntegrationMappingsAPI
	maintenance              *MaintenanceAPI
	priceLevels              *PriceLevelsAPI
	priceSchedules           *PriceSchedulesAPI
	printStations            *PrintStationsAPI
	purgatory                *PurgatoryAPI
	searchConfig             *SearchConfigAPI
	stockSnapshots           *StockSnapshotsAPI
	supplierSkus             *SupplierSkusAPI
	topologySnapshots        *TopologySnapshotsAPI
	unitsOfMeasure           *UnitsOfMeasureAPI
	events                   *EventsAPI
	erc8004                  *Erc8004API
	x402                     *X402API
}

// New creates a new Commerce instance
// dbPath can be a file path or ":memory:" for an in-memory database
func New(dbPath string) (*Commerce, error) {
	cPath := C.CString(dbPath)
	defer C.free(unsafe.Pointer(cPath))

	handle := C.stateset_new(cPath)
	if handle == nil {
		return nil, errors.New("failed to create commerce instance")
	}

	c := &Commerce{handle: handle}
	c.customers = &CustomersAPI{commerce: c}
	c.products = &ProductsAPI{commerce: c}
	c.orders = &OrdersAPI{commerce: c}
	c.inventory = &InventoryAPI{commerce: c}
	c.carts = &CartsAPI{commerce: c}
	c.returns = &ReturnsAPI{commerce: c}
	c.payments = &PaymentsAPI{commerce: c}
	c.analytics = &AnalyticsAPI{commerce: c}
	c.shipments = &ShipmentsAPI{commerce: c}
	c.warranties = &WarrantiesAPI{commerce: c}
	c.suppliers = &SuppliersAPI{commerce: c}
	c.purchaseOrders = &PurchaseOrdersAPI{commerce: c}
	c.invoices = &InvoicesAPI{commerce: c}
	c.bom = &BOMAPI{commerce: c}
	c.workOrders = &WorkOrdersAPI{commerce: c}
	c.currency = &CurrencyAPI{commerce: c}
	c.kernelAudit = &KernelAuditAPI{commerce: c}
	c.approvals = &ApprovalsAPI{commerce: c}
	c.outbox = &OutboxAPI{commerce: c}
	c.giftCards = &GiftCardsAPI{commerce: c}
	c.storeCredits = &StoreCreditsAPI{commerce: c}
	c.promotions = &PromotionsAPI{commerce: c}
	c.subscriptions = &SubscriptionsAPI{commerce: c}
	c.generalLedger = &GeneralLedgerAPI{commerce: c}
	c.tax = &TaxAPI{commerce: c}
	c.loyalty = &LoyaltyAPI{commerce: c}
	c.accountsPayable = &AccountsPayableAPI{commerce: c}
	c.accountsReceivable = &AccountsReceivableAPI{commerce: c}
	c.companies = &CompaniesAPI{commerce: c}
	c.fraud = &FraudAPI{commerce: c}
	c.revenueRecognition = &RevenueRecognitionAPI{commerce: c}
	c.credit = &CreditAPI{commerce: c}
	c.fixedAssets = &FixedAssetsAPI{commerce: c}
	c.shippingZones = &ShippingZonesAPI{commerce: c}
	c.reviews = &ReviewsAPI{commerce: c}
	c.wishlists = &WishlistsAPI{commerce: c}
	c.segments = &SegmentsAPI{commerce: c}
	c.warehouse = &WarehouseAPI{commerce: c}
	c.fulfillment = &FulfillmentAPI{commerce: c}
	c.receiving = &ReceivingAPI{commerce: c}
	c.inboundShipments = &InboundShipmentsAPI{commerce: c}
	c.transferOrders = &TransferOrdersAPI{commerce: c}
	c.productionBatches = &ProductionBatchesAPI{commerce: c}
	c.quality = &QualityAPI{commerce: c}
	c.backorder = &BackorderAPI{commerce: c}
	c.lots = &LotsAPI{commerce: c}
	c.serials = &SerialsAPI{commerce: c}
	c.costAccounting = &CostAccountingAPI{commerce: c}
	c.paymentObligations = &PaymentObligationsAPI{commerce: c}
	c.prepayments = &PrepaymentsAPI{commerce: c}
	c.vendorCredits = &VendorCreditsAPI{commerce: c}
	c.vendorReturns = &VendorReturnsAPI{commerce: c}
	c.activityLogs = &ActivityLogsAPI{commerce: c}
	c.channels = &ChannelsAPI{commerce: c}
	c.customObjects = &CustomObjectsAPI{commerce: c}
	c.ediDocuments = &EdiDocumentsAPI{commerce: c}
	c.integrationFieldMappings = &IntegrationFieldMappingsAPI{commerce: c}
	c.integrationMappings = &IntegrationMappingsAPI{commerce: c}
	c.maintenance = &MaintenanceAPI{commerce: c}
	c.priceLevels = &PriceLevelsAPI{commerce: c}
	c.priceSchedules = &PriceSchedulesAPI{commerce: c}
	c.printStations = &PrintStationsAPI{commerce: c}
	c.purgatory = &PurgatoryAPI{commerce: c}
	c.searchConfig = &SearchConfigAPI{commerce: c}
	c.stockSnapshots = &StockSnapshotsAPI{commerce: c}
	c.supplierSkus = &SupplierSkusAPI{commerce: c}
	c.topologySnapshots = &TopologySnapshotsAPI{commerce: c}
	c.unitsOfMeasure = &UnitsOfMeasureAPI{commerce: c}
	c.events = &EventsAPI{commerce: c}
	c.erc8004 = &Erc8004API{commerce: c}
	c.x402 = &X402API{commerce: c}

	return c, nil
}

// Close releases the commerce instance resources
func (c *Commerce) Close() {
	if c.handle != nil {
		C.stateset_free(c.handle)
		c.handle = nil
	}
}

// Customers returns the Customers API
func (c *Commerce) Customers() *CustomersAPI {
	return c.customers
}

// Products returns the Products API
func (c *Commerce) Products() *ProductsAPI {
	return c.products
}

// Orders returns the Orders API
func (c *Commerce) Orders() *OrdersAPI {
	return c.orders
}

// Inventory returns the Inventory API
func (c *Commerce) Inventory() *InventoryAPI {
	return c.inventory
}

// Carts returns the Carts API
func (c *Commerce) Carts() *CartsAPI {
	return c.carts
}

// Returns returns the Returns API
func (c *Commerce) Returns() *ReturnsAPI {
	return c.returns
}

// Payments returns the Payments API
func (c *Commerce) Payments() *PaymentsAPI {
	return c.payments
}

// Analytics returns the Analytics API
func (c *Commerce) Analytics() *AnalyticsAPI {
	return c.analytics
}

// Shipments returns the Shipments API
func (c *Commerce) Shipments() *ShipmentsAPI {
	return c.shipments
}

// Warranties returns the Warranties API
func (c *Commerce) Warranties() *WarrantiesAPI {
	return c.warranties
}

// Suppliers returns the Suppliers API
func (c *Commerce) Suppliers() *SuppliersAPI {
	return c.suppliers
}

// PurchaseOrders returns the Purchase Orders API
func (c *Commerce) PurchaseOrders() *PurchaseOrdersAPI {
	return c.purchaseOrders
}

// Invoices returns the Invoices API
func (c *Commerce) Invoices() *InvoicesAPI {
	return c.invoices
}

// BOM returns the Bill of Materials API
func (c *Commerce) BOM() *BOMAPI {
	return c.bom
}

// WorkOrders returns the Work Orders API
func (c *Commerce) WorkOrders() *WorkOrdersAPI {
	return c.workOrders
}

// Currency returns the Currency API
func (c *Commerce) Currency() *CurrencyAPI {
	return c.currency
}

// KernelAudit returns the read-only KernelAudit API
func (c *Commerce) KernelAudit() *KernelAuditAPI {
	return c.kernelAudit
}

// Approvals returns the persistent multi-agent Approvals operator API
func (c *Commerce) Approvals() *ApprovalsAPI {
	return c.approvals
}

// Outbox returns the durable transactional Outbox operator API
func (c *Commerce) Outbox() *OutboxAPI {
	return c.outbox
}

// GiftCards returns the Gift Cards API
func (c *Commerce) GiftCards() *GiftCardsAPI {
	return c.giftCards
}

// StoreCredits returns the Store Credits API
func (c *Commerce) StoreCredits() *StoreCreditsAPI {
	return c.storeCredits
}

// Promotions returns the Promotions and Coupons API
func (c *Commerce) Promotions() *PromotionsAPI {
	return c.promotions
}

// Subscriptions returns the Subscriptions and Plans API
func (c *Commerce) Subscriptions() *SubscriptionsAPI {
	return c.subscriptions
}

// GeneralLedger returns the exact-decimal General Ledger API
func (c *Commerce) GeneralLedger() *GeneralLedgerAPI {
	return c.generalLedger
}

// Tax returns the multi-jurisdiction Tax Engine API
func (c *Commerce) Tax() *TaxAPI {
	return c.tax
}

// Loyalty returns the Loyalty Programs and Rewards API
func (c *Commerce) Loyalty() *LoyaltyAPI {
	return c.loyalty
}

// AccountsPayable returns the exact-decimal Accounts Payable API
func (c *Commerce) AccountsPayable() *AccountsPayableAPI {
	return c.accountsPayable
}

// AccountsReceivable returns the exact-decimal Accounts Receivable API
func (c *Commerce) AccountsReceivable() *AccountsReceivableAPI {
	return c.accountsReceivable
}

// Companies returns the B2B Companies and Contacts API
func (c *Commerce) Companies() *CompaniesAPI {
	return c.companies
}

// Fraud returns the Fraud Assessment and Rules API
func (c *Commerce) Fraud() *FraudAPI {
	return c.fraud
}

// RevenueRecognition returns the ASC 606 Revenue Recognition API
func (c *Commerce) RevenueRecognition() *RevenueRecognitionAPI {
	return c.revenueRecognition
}

// Credit returns the exact-decimal B2B Credit Management API
func (c *Commerce) Credit() *CreditAPI {
	return c.credit
}

// FixedAssets returns the exact-decimal Fixed Asset Register API
func (c *Commerce) FixedAssets() *FixedAssetsAPI {
	return c.fixedAssets
}

// ShippingZones returns the Geographic Shipping Zones and Rate Calculation API
func (c *Commerce) ShippingZones() *ShippingZonesAPI {
	return c.shippingZones
}

// Reviews returns the Product Reviews and Ratings API
func (c *Commerce) Reviews() *ReviewsAPI {
	return c.reviews
}

// Wishlists returns the Customer Wishlists API
func (c *Commerce) Wishlists() *WishlistsAPI {
	return c.wishlists
}

// Segments returns the Customer Segments API
func (c *Commerce) Segments() *SegmentsAPI {
	return c.segments
}

// Warehouse returns the Warehouse, Locations, Cycle Counts & Bins API
func (c *Commerce) Warehouse() *WarehouseAPI {
	return c.warehouse
}

// Fulfillment returns the Fulfillment (Waves, Picks, Packs, Cartons & Ships) API
func (c *Commerce) Fulfillment() *FulfillmentAPI {
	return c.fulfillment
}

// Receiving returns the Goods Receiving & Put-Away API
func (c *Commerce) Receiving() *ReceivingAPI {
	return c.receiving
}

// InboundShipments returns the Inbound Shipments (ASN) API
func (c *Commerce) InboundShipments() *InboundShipmentsAPI {
	return c.inboundShipments
}

// TransferOrders returns the Inter-Warehouse Transfer Orders API
func (c *Commerce) TransferOrders() *TransferOrdersAPI {
	return c.transferOrders
}

// ProductionBatches returns the Manufacturing Production Batches API
func (c *Commerce) ProductionBatches() *ProductionBatchesAPI {
	return c.productionBatches
}

// Quality returns the Quality Control (Inspections, NCRs, Holds & Defect Codes) API
func (c *Commerce) Quality() *QualityAPI {
	return c.quality
}

// Backorder returns the Backorder Management & Allocation API
func (c *Commerce) Backorder() *BackorderAPI {
	return c.backorder
}

// Lots returns the Lot/Batch Traceability & Genealogy API
func (c *Commerce) Lots() *LotsAPI {
	return c.lots
}

// Serials returns the Serial Number Lifecycle & Traceability API
func (c *Commerce) Serials() *SerialsAPI {
	return c.serials
}

// CostAccounting returns the Exact-Decimal Cost Accounting, FIFO/LIFO Layers & Valuation API
func (c *Commerce) CostAccounting() *CostAccountingAPI {
	return c.costAccounting
}

// PaymentObligations returns the Scheduled Supplier Payment Obligations API
func (c *Commerce) PaymentObligations() *PaymentObligationsAPI {
	return c.paymentObligations
}

// Prepayments returns the Supplier Prepayments API
func (c *Commerce) Prepayments() *PrepaymentsAPI {
	return c.prepayments
}

// VendorCredits returns the Supplier Vendor Credits API
func (c *Commerce) VendorCredits() *VendorCreditsAPI {
	return c.vendorCredits
}

// VendorReturns returns the Return-to-Supplier (RTV) API
func (c *Commerce) VendorReturns() *VendorReturnsAPI {
	return c.vendorReturns
}

// ActivityLogs returns the Append-Only Subject Activity Logs API
func (c *Commerce) ActivityLogs() *ActivityLogsAPI {
	return c.activityLogs
}

// Channels returns the Sales & Fulfillment Channels API
func (c *Commerce) Channels() *ChannelsAPI {
	return c.channels
}

// CustomObjects returns the Schema-Driven Custom Objects / Metaobjects API
func (c *Commerce) CustomObjects() *CustomObjectsAPI {
	return c.customObjects
}

// EdiDocuments returns the Trading-Partner EDI Documents API
func (c *Commerce) EdiDocuments() *EdiDocumentsAPI {
	return c.ediDocuments
}

// IntegrationFieldMappings returns the Integration Field-Path Mappings API
func (c *Commerce) IntegrationFieldMappings() *IntegrationFieldMappingsAPI {
	return c.integrationFieldMappings
}

// IntegrationMappings returns the External-to-Internal Value Translation Mappings API
func (c *Commerce) IntegrationMappings() *IntegrationMappingsAPI {
	return c.integrationMappings
}

// Maintenance returns the Backup, Restore, Export & Import Maintenance API
func (c *Commerce) Maintenance() *MaintenanceAPI {
	return c.maintenance
}

// PriceLevels returns the B2B Pricing Tiers (Price Levels) API
func (c *Commerce) PriceLevels() *PriceLevelsAPI {
	return c.priceLevels
}

// PriceSchedules returns the Time-Bounded Pricing Schedules API
func (c *Commerce) PriceSchedules() *PriceSchedulesAPI {
	return c.priceSchedules
}

// PrintStations returns the Paired Print Stations & Print Job Queue API
func (c *Commerce) PrintStations() *PrintStationsAPI {
	return c.printStations
}

// Purgatory returns the Order Ingestion Staging (Purgatory) API
func (c *Commerce) Purgatory() *PurgatoryAPI {
	return c.purgatory
}

// SearchConfig returns the Search Tuning Configuration API
func (c *Commerce) SearchConfig() *SearchConfigAPI {
	return c.searchConfig
}

// StockSnapshots returns the Point-in-Time Stock Snapshots & Aging API
func (c *Commerce) StockSnapshots() *StockSnapshotsAPI {
	return c.stockSnapshots
}

// SupplierSkus returns the Per-Supplier SKU & Unit-Cost Overrides API
func (c *Commerce) SupplierSkus() *SupplierSkusAPI {
	return c.supplierSkus
}

// TopologySnapshots returns the Operational Topology Snapshots API
func (c *Commerce) TopologySnapshots() *TopologySnapshotsAPI {
	return c.topologySnapshots
}

// UnitsOfMeasure returns the Unit Classes, UOMs & Conversion Rules API
func (c *Commerce) UnitsOfMeasure() *UnitsOfMeasureAPI {
	return c.unitsOfMeasure
}

// Events returns the In-Process Event Pub/Sub & Webhooks API
func (c *Commerce) Events() *EventsAPI {
	return c.events
}

// Erc8004 returns the ERC-8004 Trustless Agent Identity, Reputation & Validation API
func (c *Commerce) Erc8004() *Erc8004API {
	return c.erc8004
}

// X402 returns the x402 Payment Protocol, Credit Ledger & Agent Cards API
func (c *Commerce) X402() *X402API {
	return c.x402
}

// Vector returns a Vector Search API handle bound to the given embedding API key
func (c *Commerce) Vector(apiKey string) *VectorAPI {
	return &VectorAPI{commerce: c, apiKey: apiKey}
}

// Helper to convert C string to Go string and free the C string
func goStringFree(cstr *C.char) string {
	if cstr == nil {
		return ""
	}
	s := C.GoString(cstr)
	C.stateset_free_string(cstr)
	return s
}

// Helper to parse JSON response
func parseJSON[T any](cstr *C.char) (*T, error) {
	if cstr == nil {
		return nil, ErrOperationFailed
	}
	jsonStr := goStringFree(cstr)
	if jsonStr == "" {
		return nil, ErrOperationFailed
	}

	var result T
	if err := json.Unmarshal([]byte(jsonStr), &result); err != nil {
		return nil, err
	}
	return &result, nil
}

// Helper to parse JSON array response
func parseJSONArray[T any](cstr *C.char) ([]T, error) {
	if cstr == nil {
		return nil, nil
	}
	jsonStr := goStringFree(cstr)
	if jsonStr == "" {
		return nil, nil
	}

	var result []T
	if err := json.Unmarshal([]byte(jsonStr), &result); err != nil {
		return nil, err
	}
	return result, nil
}
