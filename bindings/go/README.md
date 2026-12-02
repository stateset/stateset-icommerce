# stateset-go

Go bindings for StateSet Embedded Commerce via CGo FFI.

## Prerequisites

```bash
# Build the native library first
cargo build -p stateset-go --release
```

## Installation

```go
import "github.com/stateset/stateset-icommerce/bindings/go/stateset"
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
    commerce, err := stateset.New(":memory:")
    if err != nil {
        log.Fatal(err)
    }
    defer commerce.Close()

    // Create a customer
    customer, err := commerce.Customers().Create(
        "alice@example.com", "Alice", "Smith", "+1-555-0123",
    )
    if err != nil {
        log.Fatal(err)
    }
    fmt.Printf("Created customer: %s\n", customer.ID)

    // Create a product
    product, err := commerce.Products().Create(
        "Widget", "WIDGET-001", 29.99, "A quality widget",
    )
    if err != nil {
        log.Fatal(err)
    }
    fmt.Printf("Created product: %s ($%.2f)\n", product.Name, 29.99)

    // Create inventory
    _, err = commerce.Inventory().Create(product.ID, "WIDGET-001", 100)
    if err != nil {
        log.Fatal(err)
    }

    // Create an order
    order, err := commerce.Orders().Create(customer.ID, "USD")
    if err != nil {
        log.Fatal(err)
    }
    fmt.Printf("Created order: %s\n", order.ID)
}
```

## API

### Commerce

```go
commerce, err := stateset.New("store.db")  // SQLite file
commerce, err := stateset.New(":memory:")   // In-memory
defer commerce.Close()
```

### Customers

```go
customer, err := commerce.Customers().Create(email, firstName, lastName, phone)
customer, err := commerce.Customers().Get(id)
customers, err := commerce.Customers().List(limit, offset)
```

### Products

```go
product, err := commerce.Products().Create(name, sku, price, description)
product, err := commerce.Products().Get(id)
products, err := commerce.Products().List(limit, offset)
```

### Orders

```go
order, err := commerce.Orders().Create(customerID, currency)
order, err := commerce.Orders().Get(id)
orders, err := commerce.Orders().List(limit, offset)
```

### Inventory

```go
item, err := commerce.Inventory().Create(productID, sku, quantity)
item, err := commerce.Inventory().Get(id)
err = commerce.Inventory().Adjust(id, delta, reason)
```

### Returns

```go
ret, err := commerce.Returns().Create(orderID, reason)
ret, err := commerce.Returns().Get(id)
err = commerce.Returns().Approve(id)
```

### Storefront Checkout, Gift Cards, Store Credits, Promotions & Subscriptions (Exact-Decimal)

```go
// Full cart checkout lifecycle with exact-decimal money strings
cart, err := commerce.Carts().Create(customer.ID, "USD")
_, err = commerce.Carts().AddLineItem(cart.ID, stateset.AddCartItemInput{
    ProductID: product.ID, SKU: "WIDGET-001", Name: "Widget", Quantity: 2, UnitPrice: "29.99",
})
cart, err = commerce.Carts().SetShippingAddress(cart.ID, stateset.CartAddress{
    FirstName: "Alice", LastName: "Smith", Line1: "123 Main St", City: "Austin", PostalCode: "78701", Country: "US",
})
cart, err = commerce.Carts().ApplyDiscount(cart.ID, "SAVE10")
cart, err = commerce.Carts().SetTax(cart.ID, "4.95")
checkout, err := commerce.Carts().Complete(cart.ID)

// Gift cards, store credits, promotions & coupons, subscriptions
gc, err := commerce.GiftCards().Create(stateset.CreateGiftCardInput{InitialBalance: "100.00", Currency: "USD"})
_, err = commerce.GiftCards().Charge(gc.ID, "25.00", checkout.OrderID)
sc, err := commerce.StoreCredits().Create(stateset.CreateStoreCreditInput{CustomerID: customer.ID, Amount: "50.00", Currency: "USD", Reason: "return"})
promo, err := commerce.Promotions().Create(stateset.CreatePromotionInput{Name: "10% Off", PromotionType: "percentage_off", Trigger: "coupon_code", PercentageOff: "0.10"})
plan, err := commerce.Subscriptions().CreatePlan(stateset.CreateSubscriptionPlanInput{Name: "Pro Monthly", BillingInterval: "monthly", Price: "29.99", Currency: "USD"})
sub, err := commerce.Subscriptions().Subscribe(stateset.CreateSubscriptionInput{CustomerID: customer.ID, PlanID: plan.ID})

// General Ledger (double-entry accounting), Multi-Jurisdiction Tax & Loyalty
accounts, err := commerce.GeneralLedger().InitializeChartOfAccounts()
tb, err := commerce.GeneralLedger().GetTrialBalance("2026-06-30")
taxQuote, err := commerce.Tax().Calculate(stateset.TaxCalculationRequest{
    LineItems:       []stateset.TaxLineItemInput{{ID: "1", Quantity: "1", UnitPrice: "100.00", TaxCategory: "standard"}},
    ShippingAddress: stateset.TaxAddress{Country: "US", State: "CA"},
    Currency:        "USD",
})
prog, err := commerce.Loyalty().CreateProgram(stateset.CreateLoyaltyProgramInput{Name: "VIP", PointsPerDollar: 10})
acct, err := commerce.Loyalty().Enroll(customer.ID, prog.ID)
_, err = commerce.Loyalty().AdjustPoints(stateset.AdjustPointsInput{AccountID: acct.ID, Points: 500, TransactionType: "earn"})

// B2B Accounts, Accounts Payable, Accounts Receivable, Fraud & ASC 606 Revenue Recognition
company, err := commerce.Companies().Create(stateset.CreateCompanyInput{Name: "Northwind", Currency: "USD"})
apAging, err := commerce.AccountsPayable().GetAgingSummary()
arAging, err := commerce.AccountsReceivable().GetAgingSummary()
rule, err := commerce.Fraud().CreateRule(stateset.CreateFraudRuleInput{Name: "Velocity", SignalType: "velocity_spike", Threshold: 0.8, Action: "review"})
contract, err := commerce.RevenueRecognition().CreateContract(stateset.CreateRevenueContractInput{
    CustomerID: customer.ID, TransactionPrice: "1200.00", Currency: "USD", EffectiveDate: "2026-01-01",
    Obligations: []stateset.CreatePerformanceObligationInput{{
        Description: "Annual SaaS", AllocatedAmount: "1200.00",
        RecognitionMethod: stateset.RecognitionMethodSpec{Method: "ratable_over_time", Start: "2026-01-01", End: "2026-12-31"},
    }},
})

// B2B Credit, Fixed Assets, Shipping Zones, Reviews, Wishlists, Segments & Exact-Decimal FX/Analytics
creditAcct, err := commerce.Credit().CreateCreditAccount(stateset.CreateCreditAccountInput{
    CustomerID: customer.ID, CreditLimit: "10000.00", Currency: "USD", PaymentTerms: "Net 30",
})
asset, err := commerce.FixedAssets().Create(stateset.CreateFixedAssetInput{
    Name: "Delivery Van", Category: "vehicle", AcquisitionDate: "2026-01-15",
    AcquisitionCost: "36000.00", SalvageValue: "6000.00", UsefulLifeMonths: 60,
    DepreciationMethod: stateset.DepreciationMethodSpec{Method: "straight_line"}, Currency: "USD",
})
zone, err := commerce.ShippingZones().Create(stateset.CreateShippingZoneInput{
    Name: "US Domestic", Countries: []string{"US"},
})
converted, err := commerce.Currency().ConvertAmount("100.00", stateset.CurrencyUSD, stateset.CurrencyEUR)
health, err := commerce.Analytics().InventoryHealth()

// Full Core Commerce v2 parity (exact-decimal, non-breaking additive methods)
cust, err := commerce.Customers().FindOrCreate(stateset.CreateCustomerInput{
    Email: "ada@example.com", FirstName: "Ada", LastName: "Lovelace",
})
variant, err := commerce.Products().AddVariant(product.ID, stateset.CreateProductVariantInput{
    SKU: "WIDGET-PRO", Price: "49.99",
})
res, err := commerce.Inventory().Reserve("WIDGET-PRO", "2", "order", order.ID, nil)
err = commerce.Inventory().ConfirmReservation(res.ID)
_, err = commerce.Orders().ShipLines(order.ID, nil, nil)
_, err = commerce.Orders().Deliver(order.ID)
balance, err := commerce.Invoices().CustomerBalance(cust.ID)

// Supply Chain, WMS & Procurement (Warehouse, Cycle Counts, Bins, Fulfillment, Receiving, Inbound Shipments, Transfer Orders & Purchase Orders v2)
wh, err := commerce.Warehouse().CreateWarehouse(stateset.CreateWarehouseInput{Code: "WH-1", Name: "Reno Hub", WarehouseType: "distribution"})
loc, err := commerce.Warehouse().CreateLocation(stateset.CreateLocationInput{WarehouseID: wh.ID, LocationType: "pick"})
_, err = commerce.Warehouse().AdjustInventory(stateset.AdjustLocationInventoryInput{LocationID: loc.ID, SKU: "WIDGET-001", Quantity: "50", Reason: "Initial stock"})
wave, err := commerce.Fulfillment().CreateWave(stateset.CreateWaveInput{WarehouseID: wh.ID, OrderIDs: []string{order.ID}})
rcpt, err := commerce.Receiving().CreateReceipt(stateset.CreateReceiptInput{ReceiptType: "purchase_order", WarehouseID: wh.ID})
asnSupported, err := commerce.InboundShipments().IsSupported()
toSupported, err := commerce.TransferOrders().IsSupported()

// Manufacturing, Quality, Backorders, Warranties v2, Traceability (Lots & Serials) & Cost Accounting (Exact-Decimal)
bom, err := commerce.BOM().CreateDetailed(stateset.CreateBomInput{ProductID: product.ID, Name: "Widget BOM"})
batch, err := commerce.ProductionBatches().Create(stateset.CreateProductionBatchInput{Name: "Q2 Batch"})
wo, err := commerce.WorkOrders().CreateDetailed(stateset.CreateWorkOrderInput{ProductID: product.ID, QuantityToBuild: "10"})
insp, err := commerce.Quality().CreateInspection(stateset.CreateInspectionInput{InspectionType: "receiving", ReferenceType: "purchase_order", ReferenceID: rcpt.ID})
bo, err := commerce.Backorder().CreateBackorder(stateset.CreateBackorderInput{OrderID: order.ID, CustomerID: customer.ID, SKU: "WIDGET-001", Quantity: "5"})
wty, err := commerce.Warranties().CreateDetailed(stateset.CreateWarrantyInput{CustomerID: customer.ID, SerialNumber: &sn})
lot, err := commerce.Lots().Create(stateset.CreateLotInput{SKU: "WIDGET-001", Quantity: "50"})
serial, err := commerce.Serials().Create(stateset.CreateSerialNumberInput{SKU: "WIDGET-001"})
cost, err := commerce.CostAccounting().SetItemCost(stateset.SetItemCostInput{SKU: "WIDGET-001", StandardCost: &stdCost})

// Full-Parity B2B AP/Vendor, Catalog Ops, Integrations, Maintenance, Events, ERC-8004, x402 & Vector Search (100% Parity vs Node)
obl, err := commerce.PaymentObligations().Create(stateset.CreatePaymentObligationInput{SupplierID: supplier.ID, Amount: "300.00", DueDate: "2026-08-31"})
prepay, err := commerce.Prepayments().Create(stateset.CreatePrepaymentInput{SupplierID: supplier.ID, Amount: "120.00"})
vcred, err := commerce.VendorCredits().Create(stateset.CreateVendorCreditInput{SupplierID: supplier.ID, Amount: "75.00"})
ch, err := commerce.Channels().Create(stateset.CreateChannelInput{Name: "Shopify US", ChannelType: "ecommerce"})
edi, err := commerce.EdiDocuments().Create(stateset.CreateEdiDocumentInput{DocumentType: "850", Direction: "inbound"})
backup, err := commerce.Maintenance().BackupTo("./store.backup.db")
sub, err := commerce.Events().Subscribe() // Live in-process CommerceEvent stream (TryRecv + Close)
id, err := commerce.Erc8004().RegisterIdentity(stateset.CreateAgentIdentityInput{AgentRegistry: "eip155:1:0x...", AgentID: "agent-1", AgentURI: "https://example.com/agent.json"})
intent, err := commerce.X402().CreateIntent(stateset.CreateX402PaymentIntentInput{PayerAddress: "0x...", PayeeAddress: "0x...", Amount: 1000000})
vecStats, err := commerce.Vector(apiKey).Stats()
```

### Governed Kernel, Budgets, Audit & Agent Runtime

```go
// Engine introspection
backend, err := commerce.Backend()        // "sqlite"
health, err := commerce.HealthCheck()     // Healthy, DatabaseReachable, Metrics, CheckedAt
metrics, err := commerce.MetricsSnapshot()

// Durable economic budgets & governed kernel commands (exact-decimal JSON wire contract)
statusJSON, err := commerce.ProvisionEconomicBudget(budgetJSON)
receiptJSON, err := commerce.ExecuteKernelCommand(commandJSON, policyJSON)
commitmentsJSON, err := commerce.ListEconomicBudgetCommitments(budgetID, 10)

// Autonomous economic agent runtime (operator-owned identity & authority, fail-closed)
runtime, err := commerce.Agent(agentJSON, authorityJSON)
previewReceipt, err := runtime.PreviewIntent(intentJSON)
appliedReceipt, err := runtime.ApplyIntent(intentJSON)

// Read-only receipt hash-chain verification & offline portable audit verification
checkpointJSON, err := commerce.KernelAudit().Checkpoint()
ok, err := commerce.KernelAudit().VerifyCheckpoint(checkpointJSON)
bundleJSON, err := commerce.KernelAudit().ExportBundle()
verifyJSON, err := stateset.VerifyAuditBundle(bundleJSON) // offline, no DB handle required
```

## Running the Example

```bash
# Build native library
cargo build -p stateset-go --release

# Run example
cd bindings/go/example
go run ./
```

## Architecture

The Go binding uses CGo to call the StateSet FFI layer (`libstateset_go`). All commerce data is stored in a local SQLite database, making it zero-dependency and embeddable in any Go application.

```
Go Application
  └── stateset (Go package)
        └── CGo FFI
              └── libstateset_go.so/dylib
                    └── stateset-embedded (Rust)
                          └── SQLite
```

## License

MIT OR Apache-2.0
