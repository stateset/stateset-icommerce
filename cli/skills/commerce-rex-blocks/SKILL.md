---
name: commerce-rex-blocks
description: Operate StateSet iCommerce inside Superlogical Rex Blocks with non-terminal data views, cross-block selection context, OSC 7501 status, OSC 7577 resume, and Command Palette governance. Use when running `stateset-rex`, opening live store tables beside an agent, reading selections from neighboring Rex blocks, or managing approvals and outbox DLQ from Rex.
---

# Commerce Rex Blocks (Superlogical Rex)

Run files, live commerce tables, governance monitors, and AI agents side-by-side inside a single Superlogical Rex window.

## How It Works

1. Check Rex integration state with `stateset-rex status --json` or `stateset-rex doctor`.
2. When assisting a user inside Rex (`$REX_BLOCK` set), inspect neighboring non-terminal Files or Table blocks via `stateset-rex context --prompt` to see what files, order rows, SKUs, or approval requests the user currently has selected.
3. Open live exact-decimal commerce views (`orders`, `inventory`, `approvals`, `outbox`, `returns`, `customers`, `audit`, `dir`) beside the current pane with `stateset-rex open <dataset> --apply` (preview-only without `--apply`).
4. Review and resolve Trust Kernel approvals (`stateset-rex approvals list|approve|deny`) and redrive dead-lettered durable outbox events (`stateset-rex outbox dead-letters|redrive`) with explicit `--by <operator-id>` and `--apply`.

## Usage

- CLI: `stateset-rex <init|workspace|watch|open|export-views|context|creators|approvals|outbox|orders|attention|audit|status|doctor>`
- Interactive Chat inside Rex: `stateset-chat --db ./store.db --rex-context` (supports `/rex` and `/open <dataset>`).
- Server Control API: `GET /api/rex/status`, `GET /api/rex/context`, `POST /api/rex/export-views`, `POST /api/rex/open`.
- Writes require `--apply` (preview-only by default).
- MCP tools: `list_orders`, `get_order`, `list_approvals`, `approve_request`, `deny_request`, `outbox_delivery_health`, `list_outbox_dead_letters`, `redrive_outbox_dead_letter`.

## Output

```json
{
  "available": true,
  "sessionId": "sess-commerce",
  "selectedFiles": ["/path/to/.stateset-rex/views/orders.csv"],
  "hydratedEntities": {
    "orders": [{ "id": "ord_123", "orderNumber": "ORD-1001", "totalAmount": "149.50", "currency": "USD" }]
  }
}
```

## Present Results to User

- Summarize neighboring Rex block selections and matched live store entities.
- Always preview approval decisions, outbox redrives, and Rex layout/open actions before passing `--apply`.
- Report exact decimal amounts and audit verification status.

## Troubleshooting

- `stateset.lua` not loaded: run `stateset-rex init --db ./store.db --apply` then `rex config check && rex config reload`.
- `session.open_items` unsupported: check `stateset-rex creators --json` to verify a non-terminal file/table block creator plugin is active on the Rex server.
- No neighbor context detected: verify `$REX_BLOCK` is set or pass `--session <id>` explicitly.

## References

- docs/src/integrations/rex-blocks.md
- examples/rex/README.md
- examples/rex/stateset.lua
- examples/rex/watch-commerce.lua
