# Go API Reference

The Go binding provides `stateset.New` and the `Commerce` handle for building commerce applications.

## Installation

```bash
go get github.com/stateset/stateset-icommerce/bindings/go/stateset@v1.41.0
```

## Quick Start

```go
package main

import (
    "fmt"
    "log"

    "github.com/stateset/stateset-icommerce/bindings/go/stateset"
)

func main() {
    // Initialize with SQLite database
    commerce, err := stateset.New("commerce.db")
    if err != nil {
        log.Fatal(err)
    }
    defer commerce.Close()

    // Create a customer
    customer, err := commerce.Customers().Create(stateset.CreateCustomer{
        Email:     "alice@example.com",
        FirstName: "Alice",
        LastName:  "Smith",
        Phone:     "+1-555-0123",
    })
    if err != nil {
        log.Fatal(err)
    }

    // Create a product
    product, err := commerce.Products().Create(stateset.CreateProduct{
        Name:        "Premium Widget",
        SKU:         "WIDGET-001",
        Price:       29.99,
        Description: "High-quality widget",
    })
    if err != nil {
        log.Fatal(err)
    }

    // Create inventory
    item, err := commerce.Inventory().CreateItem(stateset.CreateInventoryItem{
        SKU:             "WIDGET-001",
        Name:            "Premium Widget",
        InitialQuantity: 100,
    })
    if err != nil {
        log.Fatal(err)
    }

    // Create an order
    order, err := commerce.Orders().Create(stateset.CreateOrder{
        CustomerID: customer.ID,
        Items: []stateset.OrderItem{
            {SKU: "WIDGET-001", Name: "Widget", Quantity: 2, UnitPrice: 29.99},
        },
        Currency: "USD",
    })
    if err != nil {
        log.Fatal(err)
    }

    // Ship the order
    shipped, err := commerce.Orders().Ship(order.ID)
    if err != nil {
        log.Fatal(err)
    }
    fmt.Printf("Order %s shipped!\n", shipped.OrderNumber)
}
```

## Common Operations

### Customer Management

```go
// Create customer
customer, err := commerce.Customers().Create(stateset.CreateCustomer{
    Email:     "test@example.com",
    FirstName: "Test",
    LastName:  "User",
})

// Get customer by ID
found, err := commerce.Customers().Get(customerID)

// List all customers
customers, err := commerce.Customers().List()

// Delete customer
deleted, err := commerce.Customers().Delete(customerID)
```

### Inventory Management

```go
// Create inventory item
item, err := commerce.Inventory().CreateItem(stateset.CreateInventoryItem{
    SKU:             "SKU-001",
    Name:            "Widget",
    InitialQuantity: 100,
})

// Adjust inventory
err = commerce.Inventory().Adjust("SKU-001", 50, "Received shipment")

// Reserve inventory
reservation, err := commerce.Inventory().Reserve("SKU-001", 10, nil)

// Release reservation
err = commerce.Inventory().Release(reservation.ID)

// Get stock level
level, err := commerce.Inventory().GetLevel("SKU-001")
fmt.Printf("Available: %d\n", level.Available)
```

### Order Processing

```go
// Create order
order, err := commerce.Orders().Create(stateset.CreateOrder{
    CustomerID: customer.ID,
    Items: []stateset.OrderItem{
        {SKU: "SKU-001", Name: "Widget", Quantity: 2, UnitPrice: 29.99},
    },
})

// Update status
err = commerce.Orders().UpdateStatus(order.ID, "processing")

// Ship order
shipped, err := commerce.Orders().Ship(order.ID)

// Cancel order
cancelled, err := commerce.Orders().Cancel(order.ID)

// List orders by status
pending, err := commerce.Orders().ListByStatus("pending")
```

### Subscriptions

```go
// Create and activate a subscription plan (exact-decimal price strings)
plan, err := commerce.Subscriptions().CreatePlan(stateset.CreateSubscriptionPlanInput{
    Code:            "PREMIUM",
    Name:            "Premium Plan",
    BillingInterval: "monthly",
    Price:           "19.99",
    Currency:        "USD",
})
plan, err = commerce.Subscriptions().ActivatePlan(plan.ID)

// Subscribe a customer
subscription, err := commerce.Subscriptions().Subscribe(stateset.CreateSubscriptionInput{
    CustomerID: customer.ID,
    PlanID:     plan.ID,
})

// Pause / Resume / Skip / Cancel
paused, err := commerce.Subscriptions().Pause(subscription.ID, stateset.PauseSubscriptionInput{Reason: "Vacation"})
resumed, err := commerce.Subscriptions().Resume(subscription.ID)
skipped, err := commerce.Subscriptions().SkipNextCycle(subscription.ID, "Travel")
cancelled, err := commerce.Subscriptions().Cancel(subscription.ID, stateset.CancelSubscriptionInput{Reason: "Done"})
```

### Carts, Gift Cards, Store Credits & Promotions (Exact-Decimal)

```go
// Full cart checkout lifecycle
cart, err := commerce.Carts().Create(customer.ID, "USD")
_, err = commerce.Carts().AddLineItem(cart.ID, stateset.AddCartItemInput{
    ProductID: product.ID, SKU: "SKU-001", Name: "Widget", Quantity: 2, UnitPrice: "29.99",
})
cart, err = commerce.Carts().SetShippingAddress(cart.ID, stateset.CartAddress{
    FirstName: "Alice", LastName: "Smith", Line1: "123 Main St", City: "Austin", PostalCode: "78701", Country: "US",
})
cart, err = commerce.Carts().ApplyDiscount(cart.ID, "SAVE10")
cart, err = commerce.Carts().SetTax(cart.ID, "4.95")
checkout, err := commerce.Carts().Complete(cart.ID)

// Gift cards & store credits
gc, err := commerce.GiftCards().Create(stateset.CreateGiftCardInput{InitialBalance: "100.00", Currency: "USD"})
_, err = commerce.GiftCards().Charge(gc.ID, "25.00", checkout.OrderID)
sc, err := commerce.StoreCredits().Create(stateset.CreateStoreCreditInput{CustomerID: customer.ID, Amount: "25.00", Currency: "USD", Reason: "return"})
_, err = commerce.StoreCredits().Apply(sc.ID, "10.00", checkout.OrderID)

// General Ledger, Tax Engine & Loyalty
_, err = commerce.GeneralLedger().InitializeChartOfAccounts()
tb, err := commerce.GeneralLedger().GetTrialBalance("2026-06-30")
taxQuote, err := commerce.Tax().Calculate(stateset.TaxCalculationRequest{
    LineItems:       []stateset.TaxLineItemInput{{ID: "1", Quantity: "1", UnitPrice: "100.00", TaxCategory: "standard"}},
    ShippingAddress: stateset.TaxAddress{Country: "US", State: "CA"},
    Currency:        "USD",
})
prog, err := commerce.Loyalty().CreateProgram(stateset.CreateLoyaltyProgramInput{Name: "VIP", PointsPerDollar: 10})
acct, err := commerce.Loyalty().Enroll(customer.ID, prog.ID)
_, err = commerce.Loyalty().AdjustPoints(stateset.AdjustPointsInput{AccountID: acct.ID, Points: 500, TransactionType: "earn"})

// Promotions & coupons
promo, err := commerce.Promotions().Create(stateset.CreatePromotionInput{Name: "10% Off", PromotionType: "percentage_off", Trigger: "coupon_code", PercentageOff: "0.10"})
_, err = commerce.Promotions().Activate(promo.ID)
coupon, err := commerce.Promotions().CreateCoupon(stateset.CreateCouponCodeInput{PromotionID: promo.ID, Code: "SAVE10"})

// Accounts Payable, Accounts Receivable, B2B Companies, Fraud & ASC 606 Revenue Recognition
company, err := commerce.Companies().Create(stateset.CreateCompanyInput{Name: "Northwind", Currency: "USD"})
apSummary, err := commerce.AccountsPayable().GetAgingSummary()
arSummary, err := commerce.AccountsReceivable().GetAgingSummary()
fraudRule, err := commerce.Fraud().CreateRule(stateset.CreateFraudRuleInput{Name: "Velocity", SignalType: "velocity_spike", Threshold: 0.8, Action: "review"})
revContract, err := commerce.RevenueRecognition().CreateContract(stateset.CreateRevenueContractInput{
    CustomerID: customer.ID, TransactionPrice: "1200.00", Currency: "USD", EffectiveDate: "2026-01-01",
    Obligations: []stateset.CreatePerformanceObligationInput{{
        Description: "Annual SaaS", AllocatedAmount: "1200.00",
        RecognitionMethod: stateset.RecognitionMethodSpec{Method: "ratable_over_time", Start: "2026-01-01", End: "2026-12-31"},
    }},
})

// Supply Chain, WMS & Procurement (Warehouse, Cycle Counts, Bins, Fulfillment, Receiving, Inbound Shipments, Transfer Orders & Purchase Orders v2)
wh, err := commerce.Warehouse().CreateWarehouse(stateset.CreateWarehouseInput{Code: "WH-1", Name: "Reno Hub", WarehouseType: "distribution"})
loc, err := commerce.Warehouse().CreateLocation(stateset.CreateLocationInput{WarehouseID: wh.ID, LocationType: "pick"})
_, err = commerce.Warehouse().AdjustInventory(stateset.AdjustLocationInventoryInput{LocationID: loc.ID, SKU: "SKU-001", Quantity: "50", Reason: "Initial stock"})
wave, err := commerce.Fulfillment().CreateWave(stateset.CreateWaveInput{WarehouseID: wh.ID, OrderIDs: []string{order.ID}})
rcpt, err := commerce.Receiving().CreateReceipt(stateset.CreateReceiptInput{ReceiptType: "purchase_order", WarehouseID: wh.ID})
asn, err := commerce.InboundShipments().List(nil)
transfers, err := commerce.TransferOrders().List(nil)

// Manufacturing, Quality, Backorders, Warranties v2, Traceability (Lots & Serials) & Cost Accounting
bom, err := commerce.BOM().CreateDetailed(stateset.CreateBomInput{ProductID: product.ID, Name: "Widget BOM"})
batch, err := commerce.ProductionBatches().Create(stateset.CreateProductionBatchInput{Name: "Q2 Run"})
wo, err := commerce.WorkOrders().CreateDetailed(stateset.CreateWorkOrderInput{ProductID: product.ID, QuantityToBuild: "25"})
insp, err := commerce.Quality().CreateInspection(stateset.CreateInspectionInput{InspectionType: "receiving", ReferenceType: "purchase_order", ReferenceID: rcpt.ID})
bo, err := commerce.Backorder().CreateBackorder(stateset.CreateBackorderInput{OrderID: order.ID, CustomerID: customer.ID, SKU: "SKU-001", Quantity: "5"})
lot, err := commerce.Lots().Create(stateset.CreateLotInput{SKU: "SKU-001", Quantity: "100"})
serial, err := commerce.Serials().Create(stateset.CreateSerialNumberInput{SKU: "SKU-001"})
val, err := commerce.CostAccounting().GetInventoryValuation("average")
```

### Analytics

```go
// Get sales summary
summary, err := commerce.Analytics().SalesSummary()
fmt.Printf("Total revenue: %s\n", summary.TotalRevenue)

// Get top products
topProducts, err := commerce.Analytics().TopProducts(10)

// Get top customers
topCustomers, err := commerce.Analytics().TopCustomers(10)
```

## Error Handling

```go
order, err := commerce.Orders().Ship(orderID)
if err != nil {
    if errors.Is(err, stateset.ErrNotFound) {
        fmt.Println("Order not found")
    } else if errors.Is(err, stateset.ErrInvalidState) {
        fmt.Println("Cannot ship order in current state")
    } else {
        return fmt.Errorf("failed to ship order: %w", err)
    }
}
```

## Available APIs

| API | Description |
|-----|-------------|
| `Customers()` | Customer lifecycle, `FindOrCreate`, GDPR `Anonymize`, addresses & defaults |
| `Products()` | Product catalog, `Activate`/`Archive`, search, slugs & exact-decimal variants |
| `Orders()` | Order lifecycle, `CreateFromCart`, line mutations, partial `ShipLines`, `Deliver` & `CancelWith` |
| `Inventory()` | Stock levels, exact-decimal `AdjustAtLocation`, reservations, sweeps, reorder alerts & transactions |
| `Carts()` | Full checkout lifecycle, billing/shipping/payment, rates, discounts, tax & external settlement |
| `Returns()` | Return lifecycle, `AddTracking`, `MarkReceived`, `SetItemDisposition`, `Cancel` & pending queries |
| `Payments()` | Payments, captures, refunds (`CompleteRefund`/`FailRefund`), stored payment methods & processor routes |
| `Shipments()` | Full fulfillment lifecycle, versioned items, carrier tracking events & lookup by number/tracking |
| `Warranties()` | Full warranty & claim lifecycle (`GetByNumber`/`GetBySerial`, `Transfer`, `Expire`, `Void`, `IsValid`, claim CRUD & counts) |
| `Suppliers()` | Supplier CRUD, `GetByCode`, update/delete & counts |
| `PurchaseOrders()` | Full PO lifecycle, line item CRUD, `Acknowledge`, `Hold`, `Complete`, `Receive` & counts |
| `Invoices()` | Exact-decimal B2B invoicing, line items, `MarkViewed`/`Dispute`/`WriteOff`, recalculate & `CustomerBalance` |
| `BOM()` | Full Bills of Materials CRUD, revision updates, component CRUD, activation, `ForProduct` & counts |
| `ProductionBatches()` | Manufacturing production batches grouping work orders (`IsSupported`, CRUD, `AddWorkOrders`/`RemoveWorkOrder`) |
| `WorkOrders()` | Full manufacturing work order lifecycle (`CreateDetailed`, `Hold`/`Resume`, tasks CRUD/start/complete, materials, `ForProduct`/`ForBOM`) |
| `Currency()` | Multi-currency & exact-decimal conversions |
| `Subscriptions()` | Recurring billing plans, subscriptions, billing cycles, worker leases, events & paid renewals |
| `Promotions()` | Discounts, coupons, conditions, pricing engine (`Apply`) & usage ledger |
| `GiftCards()` | Exact-decimal gift cards, updates, charges, refunds & transaction history |
| `StoreCredits()` | Exact-decimal store credit accounts, adjustments, applications & transaction history |
| `Tax()` | Multi-jurisdiction tax calculations |
| `Quality()` | Inspections, NCRs (root cause/CAPA/disposition), quality holds & defect codes |
| `Backorder()` | Backorder tracking, priority allocation/auto-allocation, partial/full fulfillment & summaries |
| `Lots()` | Lot/batch tracking, FEFO availability, reservations, split/merge genealogy, certificates & bidirectional trace |
| `Serials()` | Serial unit lifecycle, bulk creation, reservations, transfers, lot quarantine, lookup & validation |
| `CostAccounting()` | Exact-decimal item costs, FIFO/LIFO layers, variances, adjustments, BOM rollups, valuation, COGS & close-books readiness |
| `Warehouse()` | Warehouses, zones, locations, inventory movements, cycle counts & bin reconciliation |
| `Receiving()` | Goods receiving & put-away tasks |
| `Fulfillment()` | Waves, pick tasks, pack tasks, cartons & ship tasks |
| `InboundShipments()` | Inbound ASN shipments & line receiving |
| `TransferOrders()` | Inter-warehouse transfer order shipping & receiving |
| `AccountsPayable()` | Exact-decimal A/P bills, payments, payment runs, three-way match & aging |
| `AccountsReceivable()` | Exact-decimal A/R aging, collections, dunning, credit memos, write-offs & statements |
| `PaymentObligations()` | Scheduled supplier payment obligations, bill linking, exact-decimal payment tracking & dashboard |
| `Prepayments()` | Supplier advance prepayments, bill/obligation applications, reversals & refunds |
| `VendorCredits()` | Supplier vendor credits, applications, reversals & cancellations |
| `VendorReturns()` | Return-to-supplier (RTV) lifecycle (`Create`, `Submit`, `Process`, `Cancel`) |
| `Companies()` | B2B companies, contacts, shipping addresses & price overrides |
| `Fraud()` | Order fraud risk assessments, manual review & detection rules |
| `RevenueRecognition()` | Exact-decimal ASC 606 revenue contracts, schedules & period recognition |
| `GeneralLedger()` | Exact-decimal double-entry GL accounts, batch creation, periods, `CloseMonth`, auto-posting, FX revaluation & statements |
| `Loyalty()` | Loyalty programs, member accounts, points ledger & rewards |
| `Credit()` | Exact-decimal B2B credit accounts, reservations, holds, applications, transactions & aging |
| `FixedAssets()` | Exact-decimal fixed asset register, depreciation schedules, posting & disposals |
| `ShippingZones()` | Geographic shipping zones, carrier methods & exact-decimal rate calculation |
| `Reviews()` | Product reviews, moderation, helpful/report counters & rating summaries |
| `Wishlists()` | Customer wishlists & saved items |
| `Segments()` | Static/dynamic customer segments & membership management |
| `ActivityLogs()` | Structured audit/activity log entries & per-subject history |
| `Channels()` | Omnichannel storefront channels, API locking & product SKU mappings |
| `CustomObjects()` | Schema-validated custom object types & instances (metaobjects) |
| `EdiDocuments()` | Trading-partner EDI document tracking (`850`/`855`/`856`/`810`), status transitions & summary |
| `IntegrationFieldMappings()` | Per-account field mapping transforms, bulk operations & group discovery |
| `IntegrationMappings()` | External-to-internal value lookup tables, bulk upsert & resolution |
| `Maintenance()` | Verified SQLite backup/restore & portable JSON export/import |
| `PriceLevels()` | Customer pricing tiers & exact-decimal product price overrides |
| `PriceSchedules()` | Time-bounded promotional/contract price schedules & `ResolvePrice` |
| `PrintStations()` | Warehouse print station pairing, revocation & print job queues |
| `Purgatory()` | External order staging/ingestion, SKU line mapping & posting |
| `SearchConfig()` | Catalog search fields, facets, synonyms, boost rules & active profile selection |
| `StockSnapshots()` | Point-in-time stock snapshots & inventory aging reports |
| `SupplierSkus()` | Supplier-to-product SKU cross-references, exact-decimal costs & bulk upsert |
| `TopologySnapshots()` | Commerce topology health snapshots & signal tracking |
| `UnitsOfMeasure()` | Unit classes, base UOMs & exact-decimal conversion rules |
| `Events()` | In-process `CommerceEvent` subscriptions (`Subscribe`/`TryRecv`/`Close`) & SSRF-hardened webhook management |
| `Erc8004()` | ERC-8004 trustless agent identity, metadata, reputation feedback & validator attestations |
| `X402()` | x402 payment intents, metered credit ledgers & A2A agent card discovery |
| `Vector(apiKey)` | Semantic vector search, entity indexing/unindexing, embedding generation & index stats |
| `Analytics()` | Full reporting, inventory health, return/fulfillment metrics & demand/revenue forecasts |
| `KernelAudit()` | Read-only receipt hash-chain verification, checkpoints & portable audit bundle export |
| `Agent(agentJSON, authorityJSON)` | Deny-by-default governed `EconomicAgentRuntime` (`Identity`, `PreviewIntent`, `ApplyIntent`) |
| `ExecuteKernelCommand(cmdJSON, policyJSON)` | Governed kernel execution with durable receipts |
| `ProvisionEconomicBudget` / `EconomicBudgetStatus` / `ListEconomicBudgets` / `ListEconomicBudgetCommitments` | Durable exact-decimal monetary budgets & commitments |
| `Backend()` / `HealthCheck()` / `MetricsSnapshot()` | Engine introspection and RED telemetry |
| `CalculateCartTax(cartID)` / `ApplyCartPromotions(cartID)` | Cart tax & promotion pricing |
| `stateset.VerifyAuditBundle(bundleJSON)` | Offline portable audit bundle verification (no DB handle required) |

## Platform Support

| Platform | Architectures | Status |
|----------|---------------|--------|
| Linux | x64, arm64 | Supported |
| macOS | x64, arm64 | Supported |
| Windows | x64 | Supported |

## Source Files

- Entry point: `stateset.New`
- Sources: `bindings/go/stateset/`

## Examples

- `examples/go/basic_usage.go`
