# Shopify migration command: design

**Date:** 2026-11-20

## Intent

A merchant should be able to move a store off Shopify and onto StateSet
iCommerce with one command, and be able to tell afterwards whether it worked.

## What existed

`cli/src/adapters/shopify/` already read customers, products, inventory, orders
and fulfillments from the Admin API, CSV exports and JSON dumps. Run against
the repo's own fixtures it created 5 customers and 5 products and failed all 5
orders: imported products stay in `draft`, so nothing is purchasable. File
sources created no stock. The only entry points were a model-driven agent
(`stateset-import`) and `stateset import shopify '<json>'`, and nothing checked
the result.

## Goals

- One deterministic command, no model, no API key.
- Preview by default: without `--apply` nothing is written to the store.
- Proof: read the store back and reconcile it against Shopify.
- Safe to re-run.
- Say plainly what was not migrated.

## Non-goals

- Keeping Shopify and StateSet in sync during a cutover window (the webhook
  handlers exist; wiring them is separate work).
- Replacing the storefront.
- Engine changes.

## Approaches considered

1. **Wrap the existing `DataImporter`.** Least code, but it has no hook to
   activate products, seed stock or classify orders, and it swallows failures.
2. **A new orchestrator that reuses the adapter's readers and mappers**
   (chosen). Owns ordering, SKU repair, stock arithmetic and verification;
   leaves the existing importer and its tools untouched.
3. **Add a historical-order import to the engine** so closed orders become
   native orders with their dates and numbers. The right long-term answer for
   order history, but a Rust change across both backends and every binding.
   Deferred; closed orders are archived to a file meanwhile.

## Design

`cli/bin/stateset-migrate.js` parses arguments and opens the stores.
`cli/src/migrate/shopify.js` does the work against whatever `Commerce` it is
handed: the real store with `--apply`, an in-memory one for a rehearsal.

Order of work: customers, products, read and classify orders, stock, create
open orders, verify.

Decisions that are not obvious from the code:

- **Stock.** Shopify "available" is already net of open orders, and creating a
  native order allocates stock. On-hand is therefore set to available plus the
  units owed on the open orders being migrated, so native available equals
  Shopify available afterwards. Verification checks exactly that.
- **Open orders only.** `orders.create` always produces a new pending order
  dated now. Replaying closed orders would record old sales as new ones and
  allocate stock for goods already shipped.
- **Paid orders are flagged, not marked paid.** Payment status is derived from
  native payment records. Recording a payment would put a figure in the ledger
  that does not match what Shopify collected.
- **SKU repair.** The engine requires unique SKUs of letters, digits, `-` and
  `_`; Shopify requires neither. Renames are deterministic, remembered in the
  ID map, and reported.
- **ID links live in a sidecar file** (`<db>.shopify-idmap.db`), not in the
  store, to avoid a second SQLite connection to the engine's database.

## Open questions for the owner

- Should Shopify-paid open orders get a native payment record, and for what
  amount?
- Is engine-level historical order import (approach 3) wanted?
