---
name: commerce-rex-blocks
description: Operate StateSet iCommerce inside Superlogical Rex Blocks with 100 executable playbooks (10 domains × 10 workflows), 24 live exact-decimal data views, 9 workspace presets (Finance Cockpit, Multi-Agent Swarm, EDI Reconciliation, Support Split, Storefront), cross-block selection & X12 EDI hydration, OSC 7501 status, OSC 7577 resume, and 16 Command Palette actions. Use when running `stateset-rex`, launching any of the 100 Rex playbooks, opening live store tables beside an agent, reading selections from neighboring Rex blocks, reconciling EDI files, explaining orders/customers, or managing approvals and outbox DLQ from Rex.
---

# Commerce Rex Blocks (Superlogical Rex)

Run files, live commerce tables, finance ledgers, EDI documents, governance monitors, and multi-agent commerce swarms side-by-side inside a single Superlogical Rex window.

## How It Works

1. Check Rex integration state with `stateset-rex status --json` or `stateset-rex doctor`.
2. When assisting a user inside Rex (`$REX_BLOCK` set), inspect neighboring non-terminal Files, Editor, or Table blocks via `stateset-rex context --prompt` to see selected files, X12 EDI segments (`850`/`810`/`856`/`997`), and hydrated live store entities (orders, returns, inventory/low-stock, AP bills, AR invoices, carts, POs, EDI documents, approvals, outbox DLQ, audit receipts, customers).
3. Open any of the 14 exact-decimal views (`orders`, `inventory`, `low-stock`, `approvals`, `outbox`, `returns`, `customers`, `carts`, `bills`, `invoices`, `trial-balance`, `edi`, `audit`, `audit-receipts`) or 5 dataset groups (`finance`, `ops`, `support`, `forensics`, `edi`) beside the current pane with `stateset-rex open <dataset|group> --apply`.
4. Build exact-decimal customer/order support dossiers from a neighboring selection via `stateset-rex explain --from-context --write-view --json`, or launch multi-block layouts (`data`, `finance`, `support`, `swarm`, `edi`, `storefront`, `full`, `compact`, `mcp`) with `stateset-rex workspace --preset <name> --apply`.
5. Review and resolve Trust Kernel approvals (`stateset-rex approvals list|approve|deny`) and redrive dead-lettered durable outbox events (`stateset-rex outbox dead-letters|redrive`) with explicit `--by <operator-id>` and `--apply`.

## Usage

- CLI: `stateset-rex <init|workspace|watch|open|export-views|context|explain|playbooks|creators|approvals|outbox|orders|attention|audit|status|doctor>`
- Interactive Chat inside Rex: `stateset-chat --db ./store.db --rex-context [--agent orders|invoices|inventory|returns|customer-service]` (supports `/rex`, `/open <dataset|group>`, `/explain [target]`, `/playbooks [query]`, `/playbook <1..100|id>`, `/agent [name|auto]`).
- Server Control API: `GET /api/rex/status`, `GET /api/rex/datasets`, `GET /api/rex/context`, `GET /api/rex/explain`, `GET /api/rex/playbooks`, `GET /api/rex/playbooks/:id`, `POST /api/rex/playbooks/:id/run`, `POST /api/rex/export-views`, `POST /api/rex/open`.
- Writes require `--apply` (preview-only by default).
- MCP tools: `list_orders`, `get_order`, `explain_order`, `list_bills`, `list_invoices`, `get_trial_balance`, `list_approvals`, `approve_request`, `deny_request`, `outbox_delivery_health`, `list_outbox_dead_letters`, `redrive_outbox_dead_letter`.

## Output

```json
{
  "available": true,
  "sessionId": "sess-commerce",
  "selectedFiles": ["/path/to/.stateset-rex/views/orders.csv"],
  "ediContext": { "detected": true, "transactionSets": ["810"], "invoiceNumbers": ["INV-EDI-550"] },
  "hydratedEntities": {
    "orders": [
      { "id": "ord_123", "orderNumber": "ORD-1001", "totalAmount": "149.50", "currency": "USD" }
    ],
    "bills": [
      { "id": "bill_123", "billNumber": "BILL-1001", "amountDue": "251.00", "currency": "USD" }
    ]
  }
}
```

## Present Results to User

- Summarize neighboring Rex block selections, detected X12 EDI references, and matched live store entities.
- Always preview approval decisions, outbox redrives, and Rex layout/open actions before passing `--apply`.
- Report exact decimal amounts and audit verification status.

## Troubleshooting

- `stateset.lua` not loaded: run `stateset-rex init --db ./store.db --apply` then `rex config check && rex config reload`.
- `session.open_items` unsupported: check `stateset-rex creators --json` to verify a non-terminal file/table block creator plugin is active on the Rex server.
- No neighbor context detected: verify `$REX_BLOCK` is set or pass `--session <id>` explicitly.

## References

- docs/src/integrations/rex-blocks.md
- docs/src/integrations/rex-playbooks.md
- examples/rex/README.md
- examples/rex/stateset.lua
- examples/rex/watch-commerce.lua
