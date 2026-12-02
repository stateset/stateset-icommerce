# Production Workflows: Studio, Canonical MCP, Migrations, Tax & Accounting

This guide covers the operator and developer workflows for taking a local
StateSet iCommerce store from prototype to production.

---

## 1. Local Store Inspector (`stateset studio`)

Inspect any SQLite store in a browser with zero setup:

```bash
stateset studio --demo                      # instant seeded in-memory sandbox
stateset studio --db ./store.db --port 4173 # inspect your store
stateset studio --db ./store.db --a2a-db ./a2a.db --approvals-dir ./.stateset/approvals
```

- Binds strictly to `127.0.0.1` by default (non-loopback binds require both
  `--allow-remote` and `--token <secret>`).
- Includes live views for **Overview**, **Orders**, **Customers**, **Products**,
  **Inventory**, **Payments**, **Returns**, **Ledger**, **Approvals** (with
  one-click Approve/Reject, cross-process `--approvals-dir` sync, and signed
  callback endpoint `/api/approvals/callback`), **Governance**, **Recovery &
  Alerts** (native Rust `KernelAudit` chain verification, native
  `EconomicBudget` utilization, aging budget holds, and quarantined A2A rows),
  **Receipt Verifier** (real Ed25519 signature verification), and **Backend
  Parity**.
- Provides one-click downloads for Xero CSV, QuickBooks IIF, SHA-256 Audit
  Packets, and printable HTML invoices.

---

## 2. Compact 9-Tool MCP Server (`stateset mcp-canonical`)

For context-constrained AI agents that perform better with a small, high-level
tool surface instead of 210–1,007 granular CRUD tools:

```bash
# Stdio (Claude Desktop, Cursor, Windsurf)
stateset mcp-canonical \
  --db ./store.db \
  --apply \
  --autonomous-max 250.00 \
  --hard-max 1000.00 \
  --approvals-dir ./.stateset/approvals

# Stateless Streamable HTTP (remote / hosted agents)
stateset mcp-canonical --http --port 8091 --db ./store.db --autonomous-max 250.00 --hard-max 1000.00
```

Exposes exactly 9 tools over MCP stdio (protocol `2026-07-28` + legacy 2025):

- `commerce_quote`, `commerce_buy`, `commerce_sell`, `commerce_pay`,
  `commerce_fulfill`, `commerce_return_order`, `commerce_refund`,
  `commerce_subscribe`
- `commerce_discover_tools` — progressive keyword search over the full 990+
  domain catalog when specialized ERP/finance tools are needed.

Without `--apply`, all mutating verbs run in preview mode and write nothing.

---

## 3. Deterministic Agent Commerce Evaluations (`stateset eval`)

Benchmark governance, precision, and state-machine invariants across 6
isolated scenarios (`checkout-e2e`, `policy-deny-overspend`,
`approval-escalation-resume`, `refund-precision-and-guard`, `oversell-guard`,
`return-restock`):

```bash
stateset eval
stateset eval --json
stateset eval --markdown >> "$GITHUB_STEP_SUMMARY"
```

---

## 4. Multi-Platform Store Migration (`stateset migrate`)

All migrations are deterministic (no LLM or API key required for file exports),
idempotent via `IdMapStore`, and preview-only until `--apply` is passed:

```bash
stateset migrate shopify     --from ./shopify-export     --db ./store.db
stateset migrate woocommerce --from ./woo-export         --db ./store.db
stateset migrate stripe      --from ./stripe-export      --db ./store.db
stateset migrate csv         --from ./csv-export         --db ./store.db
```

Add `--apply` once the preview report looks clean.

---

## 5. Database Portability & SQLite ↔ PostgreSQL Parity (`stateset db`)

```bash
stateset db inspect --db ./store.db
stateset db export  --db ./store.db --out ./export.json
stateset db import  --in ./export.json --db ./new-store.db --apply
stateset db parity
```

In Rust, inspect backend readiness programmatically via
`stateset_db::backend_capability_matrix()` and
`stateset_db::check_postgres_migration_readiness(&[...])`.

---

## 6. External Tax Providers & Accountant-Ready Exports

### Rust Tax Providers (`stateset-embedded`)

`TaxProvider` ships with `MockTaxProvider` (offline tests/demos) plus
`events`-gated `StripeTaxProvider` and `AvalaraProvider`:

```rust,no_run
use stateset_embedded::{Commerce, MockTaxProvider, TaxQuoteLine, TaxQuoteRequest};
use stateset_core::{ProductTaxCategory, TaxAddress};
use rust_decimal_macros::dec;

let commerce = Commerce::new("./store.db")?;
let provider = MockTaxProvider::default();
let quote = commerce.tax().calculate_with_provider(&provider, &request)?;
```

### Cryptographically Bound Tax Receipts & Accounting Exports

`EconomicReceipt::with_tax(EconomicTaxEvidence { ... })` binds jurisdiction,
exact tax collected, basis-point rate, and external tax references into the
receipt's canonical Ed25519 signing payload.

Generate finance artifacts directly from any store:

```bash
stateset export --db ./store.db --format xero       --out ./xero-sales.csv
stateset export --db ./store.db --format quickbooks --out ./journal.iif
stateset export --db ./store.db --format packet     --out ./audit-packet.json
stateset export --db ./store.db --format invoice    --order ORD-1001 --out ./invoice.html
```
