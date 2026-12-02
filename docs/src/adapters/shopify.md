# Shopify Adapter

Import Shopify data via CSV exports or the Shopify API, with real-time webhook sync.

## Migrating off Shopify

`stateset-migrate` moves a store in one command. It uses no model and needs no
API key. Without `--apply` it rehearses the whole migration against a
throwaway in-memory store, so the rehearsal exercises the same engine
validation the real run will.

```bash
# Rehearse from a folder of Shopify exports (.json or .csv)
stateset-migrate shopify --from ./shopify-export

# Migrate into a store
stateset-migrate shopify --from ./shopify-export --db ./store.db --apply

# Or read straight from the Admin API (token comes from the environment)
SHOPIFY_ACCESS_TOKEN=shpat_... stateset-migrate shopify --shop my-store.myshopify.com
```

The folder may hold `customers`, `products` and `orders` as `.json` (Admin API
response shape) or as the admin CSV exports (`*_export.csv`).

| Shopify | StateSet | Notes |
|---------|----------|-------|
| Customer | Customer | Matched by email, case-insensitively. A customer without an email is refused and reported. |
| Product + variants | Product + variants | Set to its Shopify status, so active products are purchasable. Blank, duplicate or non-`[A-Za-z0-9_-]` SKUs are renamed and every rename is reported. |
| Variant stock | Inventory item | On-hand is Shopify "available" plus the units owed on migrated open orders, so native "available" equals Shopify "available". Untracked variants get no inventory item. |
| Open order | Order | Created for the units still to ship, at the Shopify line price. |
| Every order | Archive file | `<db>.shopify-orders.jsonl`, one Shopify order per line. |

After writing, the command reads the store back and checks customers, prices,
product status, available stock and order totals against Shopify. It exits `0`
when there are no errors and verification passes, `1` otherwise.

Re-running is safe: ID links are kept in `<db>.shopify-idmap.db` and records
already migrated are skipped.

**Not migrated**, and listed in every report:

- Closed, fulfilled and cancelled orders as native orders. The engine cannot
  backdate an order or keep its Shopify number, so they go to the archive file.
- Order-level tax, shipping and discounts on open orders. Native totals are
  merchandise only; the report lists each order whose total differs.
- Payment records. Order payment status is derived from native payments, so an
  order already paid on Shopify shows payment "pending". The report lists
  these orders and each carries a note: do not collect payment again.
- Fulfillments, per-location stock, customer addresses, discounts, gift cards,
  collections, metafields, images, pages and themes.

The Admin API path uses the same code as the file path but has not been run
against a live shop.

## CSV Import

### Export from Shopify

In Shopify Admin: Settings > Export > CSV

Export products, orders, and customers.

### Import

```bash
# Import from CSV files
stateset --apply "import shopify data from csv" --filePath ./exports/

# Or specify individual files
stateset --apply "import shopify products" --filePath ./exports/products.csv
stateset --apply "import shopify orders" --filePath ./exports/orders.csv
stateset --apply "import shopify customers" --filePath ./exports/customers.csv
```

The CSV parser handles Shopify's export format including:
- Product variants (multiple rows per product)
- Order line items
- Customer addresses
- Inventory quantities

## API Import

```bash
stateset --apply "import shopify data" \
    --shopifyDomain mystore.myshopify.com \
    --shopifyAccessToken shpat_...
```

This imports all products, orders, customers, and inventory via the Shopify Admin API.

## Webhook Sync

For real-time updates, configure Shopify webhooks to point at your webhook server:

| Topic | Description |
|-------|-------------|
| `products/create` | New product |
| `products/update` | Product updated |
| `orders/create` | New order |
| `orders/updated` | Order status change |
| `customers/create` | New customer |
| `customers/update` | Customer updated |

## Data Mapping

Product variant prices use the native `priceExact` and `compareAtPriceExact`
fields; order lines use `unitPriceExact`. They remain decimal strings throughout
mapping, including export. Malformed prices and invalid quantities are rejected
instead of silently becoming zero. Native shipping addresses use `line1`,
`line2`, `city`, `state`, `postalCode` and `country`.

Update webhooks now write native customer fields, product fields and variants,
order status/address/note fields, and shipment status/tracking/carrier fields.
Variant IDs are retained when a SKU changes. Omitted fields in partial updates
are preserved. The result lists `updatedFields`; metadata-only events can return
`unchanged`. A missing native write method or rejected update raises an error,
and the ID-map snapshot advances only after the writes succeed. Events older
than the stored `updated_at` snapshot are skipped.

These are field-sync guarantees, not a certification of the complete Shopify
transaction lifecycle. Changed order totals or line economics relative to a
stored snapshot require explicit order editing and financial reconciliation.
Clearing an existing customer phone requires nullable-field support. Product
variant deletion, guest orders, fulfillment creation, inventory location/absolute
quantity semantics, concurrent deliveries, and recovery between native writes
and ID-map commits still require integration work. An external payment status
update does not create a payment transaction or ledger reconciliation.

Native shipment updates enforce the declared lifecycle on SQLite and PostgreSQL:
`pending → processing → ready_to_ship → shipped → in_transit → out_for_delivery → delivered`.
Cancellation is permitted only before handoff to the carrier. Rejected transitions
leave the native shipment and ID-map snapshot unchanged; missing carrier stages
require explicit reconciliation rather than fabricated intermediate events.
Updates accept an optional `expectedVersion` to reject stale writes. Changed
fields increment the shipment version and write an outbox fact in the same
transaction. Reapplying an unchanged patch preserves the version and timestamps
when its optional version precondition is satisfied; stale versions still fail.
Cancellation retains shipment items and tracking history. This does not establish durable
provider idempotency or atomicity between native writes and the ID map.

The current HTTP client still uses REST. Its authenticated requests are confined
to the configured shop and API version, refuse redirects, time out after 15
seconds and detect repeated pagination links. GraphQL migration and live-shop
verification remain tracked in
[`kernel/foundation-program.json`](../../../kernel/foundation-program.json).

Local native integration regressions:

```sh
node --test cli/test/integration/shopify-native-sync.test.js
```

| Shopify Entity | iCommerce Entity |
|---------------|-----------------|
| Product | Product + Variants |
| Order | Order + Line Items |
| Customer | Customer |
| Inventory Level | Inventory Item |

## ID Mapping

The adapter maintains a bidirectional ID map:

```
Shopify Product ID ↔ iCommerce Product ID
Shopify Order ID   ↔ iCommerce Order ID
Shopify Customer ID ↔ iCommerce Customer ID
```

This enables write-back operations to reference the correct external entity.

## Write-Back

```javascript
await toolkit.executeTool('shopify_write_back', {
    type: 'order_status',
    shopifyOrderId: '5678',
    status: 'fulfilled',
    trackingNumber: 'FEDEX-789'
});
```

## CSV Format Details

The Shopify CSV parser handles standard Shopify export format:

### Products CSV

| Column | Required | Description |
|--------|----------|-------------|
| `Handle` | Yes | Product slug (unique identifier) |
| `Title` | Yes | Product name |
| `Variant SKU` | Yes | SKU for each variant |
| `Variant Price` | Yes | Price per variant |
| `Variant Inventory Qty` | No | Stock quantity |
| `Body (HTML)` | No | Product description |
| `Type` | No | Product category |
| `Tags` | No | Comma-separated tags |
| `Option1 Name/Value` | No | Variant attribute (e.g., Size/Large) |
| `Option2 Name/Value` | No | Second variant attribute |

**Variant handling**: Products with multiple variants appear as multiple rows with the same `Handle`. The first row contains the product title; subsequent rows contain only variant-specific data.

### Orders CSV

| Column | Required | Description |
|--------|----------|-------------|
| `Name` | Yes | Order number (e.g., #1001) |
| `Email` | Yes | Customer email |
| `Total` | Yes | Order total |
| `Lineitem name` | Yes | Product name per line |
| `Lineitem quantity` | Yes | Quantity per line |
| `Lineitem price` | Yes | Unit price per line |
| `Financial Status` | Yes | Payment status |
| `Fulfillment Status` | No | Shipping status |

### Encoding & Real-World Shopify CSV Quirks

CSV files should be UTF-8 encoded. The parser automatically strips a leading UTF-8 BOM (`\uFEFF`), preserves multiline quoted fields (such as `Body (HTML)` and customer notes), skips Shopify gallery image-only continuation rows without creating blank `$0` variants, and combines `Option1 Value` / `Option2 Value` / `Option3 Value` into variant titles.

## 5-Minute Deterministic Migration (`stateset-migrate`)

For zero-model, preview-first migration directly into SQLite:

```bash
# 1. Rehearse in memory (nothing written to disk)
npx -y -p @stateset/cli stateset-migrate shopify --from ./shopify-export --db ./store.db

# 2. Apply to SQLite (writes store.db, sidecar ID map, and historical order archive)
npx -y -p @stateset/cli stateset-migrate shopify --from ./shopify-export --db ./store.db --apply

# 3. Boot Studio + MCP HTTP against the migrated store
npx -y -p @stateset/cli stateset-dev --db ./store.db --no-seed
```

Run the self-contained golden-path demo from the repository root with `npm run test:shopify-migration` (see `examples/shopify-migration/README.md`).

## Troubleshooting

### "Duplicate product after re-import"

The ID mapping store (`id-map-store.js`, backed by `better-sqlite3` or built-in `node:sqlite`) tracks Shopify ID → iCommerce ID mappings. Re-running `stateset-migrate shopify --apply` against the same store and ID map skips already-migrated customers, products, and open orders without creating duplicates.

## MCP Tools

Expose the `import` domain (e.g. `stateset-mcp --domains import`) for agent-driven import tools:

| Tool | Description |
|------|-------------|
| `import_shopify` | Import customers, products, inventory, and orders from Shopify CSV/JSON exports or Admin API |
| `import_status` | Inspect import progress and per-entity counts |
| `import_shadow_parity` | Verify entity count parity against source records |
| `import_errors` | List failed records with actionable errors |
