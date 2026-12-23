# Superlogical Rex Blocks

StateSet iCommerce integrates natively with [Superlogical Rex](https://www.superlogical.com/rex/)
(`rex 1.0.1+`, API revision 31) so **files, live commerce data, finance ledgers,
EDI documents, and AI agents live side-by-side in one Rex window** — and every
agent already knows what you have selected in the neighboring block.

## All 10 Built-In Rex × iCommerce Workflows

1. **Click-to-Act Order & Returns Ops** — Open `orders.csv` / `returns.csv`
   beside `stateset-chat`. Selecting a row hydrates the order, return count,
   payments, shipments, and customer profile before the agent acts.
2. **Interactive AP Three-Way Match & Finance Close Cockpit** — Launch
   `stateset-rex workspace --preset finance --apply` (or `Ctrl+G > b`) to open
   live `bills.csv`, `invoices.csv`, and `trial-balance.csv` next to a Finance
   agent and Governance Watch.
3. **Live Warehouse & Inventory Exception Triage** — Open `low-stock.csv`
   (exact-decimal `reorder_point - available` deficit) alongside `inventory.csv`
   so highlighting a low-stock SKU tells the agent exact stockout deficit.
4. **Visual Kernel Audit & Receipt Forensics** — Export `audit-receipts.csv` /
   `audit-receipts.json` directly from `commerce.kernelAudit.exportBundle()`
   (verified SHA-256 hash chain + policy decisions) and verify offline with
   `Ctrl+G > v`.
5. **Side-by-Side Storefront + Admin + Live Store DB** — Launch
   `stateset-rex workspace --preset storefront --apply` to run
   `stateset-server run --export-views`, `stateset-mcp-http`, a storefront dev
   shell, and live `orders.csv` + `carts.csv` in one window.
6. **Cross-Block EDI / B2B Document Reconciliation** — Launch `--preset edi` or
   open any `.edi`/`.x12`/`.850`/`.810`/`.856`/`.997` file beside your agent.
   `stateset-rex context` parses X12 segments (`ISA`, `ST`, `BEG`, `BIG`, `BSN`,
   `PRF`, `PO1`, `IT1`) and automatically cross-hydrates matching iCommerce EDI
   documents, purchase orders, AP bills, AR invoices, and SKUs.
7. **Instant Crash-Safe Session Resume Across Stores (OSC 7577 v0.6)** —
   `stateset-server`, `stateset-chat` (including `--agent`), `stateset-mcp-http`,
   and `stateset-rex watch` emit signed `OSC7577_TOKEN` resume commands with
   multi-store trust rules in `stateset.lua`.
8. **Keyboard-Driven Command Palette (`Ctrl+G > ...`)** — 15 native Rex
   Command Palette actions and 14 keybindings, including live multi-store
   switching (`Ctrl+G > x`) and safe preview/`--apply` posture toggling
   (`Ctrl+G > p`).
9. **Parallel Multi-Agent Commerce Swarms in One Window** — Launch
   `stateset-rex workspace --preset swarm --apply` (or `Ctrl+G > m`) to run
   scoped `Orders & Support` (`--agent orders`), `Finance & AP/AR`
   (`--agent invoices`), and `Inventory & Ops` (`--agent inventory`) agents
   alongside a shared `Governance Watch` pane with OSC 7501 approval badges.
10. **Customer Support & "Explain Order" Split Screen** — Launch
    `--preset support` or press `Ctrl+G > e` (`stateset-rex explain`) to build
    an exact-decimal `support-dossier.json` (orders, payments, shipments,
    returns, store credit, lifetime spend) from the neighboring selection and
    open it beside the Support agent.

## Quick Start

### 1. Install the Rex Lua Module

Preview first (writes are gated behind `--apply`):

```bash
stateset-rex init --db ./store.db --operator operator:dom
stateset-rex init --db ./store.db --operator operator:dom --apply
```

Add the setup snippet to `~/.config/rex/init.lua` (with optional multi-store
configuration):

```lua
require("stateset").setup({
  db = "/absolute/path/to/store.db",
  operator = "operator:dom",
  server_url = "http://127.0.0.1:3847",
  -- trust_resume = true, -- auto-trust StateSet OSC 7577 resume rules (all stores)
  -- bind_keys = true,    -- bind all 14 ctrl+g > ... shortcuts
  -- stores = {
  --   { name = "Production", db = "/srv/prod/store.db", operator = "operator:dom", apply = false },
  --   { name = "Staging", db = "/srv/staging/store.db", operator = "operator:dom", apply = true },
  -- },
})
```

Validate and reload Rex:

```bash
rex config check && rex config reload
```

### 2. Workspace Presets (9 Multi-Block Layouts)

| Preset       | Blocks & Live Non-Terminal Views                                                                           |
| ------------ | ---------------------------------------------------------------------------------------------------------- |
| `data`       | Non-terminal `.stateset-rex/views/` folder + `Agent Chat` + `Governance Watch`                             |
| `finance`    | Live `bills.csv`, `invoices.csv`, `trial-balance.csv` + `Finance & AP/AR Agent` + `Governance Watch`       |
| `support`    | Live `customers.csv`, `orders.csv`, `returns.csv`, `carts.csv` + `Customer Support Agent` + Watch          |
| `swarm`      | `Orders & Support` + `Finance & AP/AR` + `Inventory & Ops` agents + `Governance Watch` + `ops` views       |
| `edi`        | Live `edi-documents.csv`, `orders.csv`, `bills.csv` + `EDI & B2B Reconciler` + `Governance Watch`          |
| `storefront` | `iCommerce Server (--export-views)` + `MCP HTTP Server` + `Storefront Dev Shell` + live carts/orders views |
| `full`       | `iCommerce Server` + `Governance Watch` + `Agent Chat` + `Store Shell`                                     |
| `compact`    | `Governance Watch` + `Agent Chat`                                                                          |
| `mcp`        | `MCP HTTP Server` + `Governance Watch` + `Store Shell`                                                     |

### 3. Live Datasets (24 Exact-Decimal Views + 10 Groups)

Export all views or any comma-separated dataset/group:

```bash
stateset-rex export-views --db ./store.db
stateset-rex open finance --db ./store.db --apply     # bills.csv + invoices.csv + trial-balance.csv
stateset-rex open low-stock --db ./store.db --apply   # SKUs below reorder point with exact deficit
stateset-rex open audit-receipts --db ./store.db --apply
stateset-rex open edi --db ./store.db --apply
stateset-rex explain --from-context --write-view --db ./store.db
stateset-rex playbooks list                           # Browse all 100 executable workflows
stateset-rex playbooks run 21 --db ./store.db --apply # Run Playbook #21 (AP 3-Way Match)
```

- **Datasets (24)**: `orders`, `inventory`, `low-stock`, `approvals`, `outbox`,
  `returns`, `customers`, `carts`, `bills`, `invoices`, `trial-balance`, `edi`,
  `audit`, `audit-receipts`, `shipments`, `payments`, `purchase-orders`,
  `work-orders`, `products`, `promotions`, `subscriptions`, `warranties`,
  `credit-accounts`, `fixed-assets`.
- **Groups (10)**: `finance`, `ops`, `support`, `forensics`, `edi`, `catalog`,
  `manufacturing`, `fulfillment`, `billing`, `assets`.
- **100 Executable Playbooks**: Full indexed catalog across 10 commerce domains
  in [`docs/src/integrations/rex-playbooks.md`](./rex-playbooks.md).

### 4. Dynamic Block Labels (`watch-commerce.lua`)

```bash
rex do ~/.config/rex/watch-commerce.lua
```

## Command Palette Actions (`stateset.lua` — 16 Actions, 15 Shortcuts)

| Action                      | Shortcut (`bind_keys`) | What it does                                                                                 |
| --------------------------- | ---------------------- | -------------------------------------------------------------------------------------------- |
| `stateset_workspace`        | `ctrl+g > w`           | Pick any of the 9 multi-block Commerce workspace presets                                     |
| `stateset_open_data`        | `ctrl+g > d`           | Export fresh CSV/JSON data (14 datasets + folder) and open via `session.open_items`          |
| `stateset_browse_store`     | `ctrl+g > f`           | Export live store views and open `.stateset-rex/views/` in a non-terminal Files block        |
| `stateset_send_selection`   | `ctrl+g > c`           | Read sibling selections + X12 EDI segments + hydrate 12 entity types and paste into agent    |
| `stateset_approvals`        | `ctrl+g > a`           | Pick a pending Trust Kernel approval, approve/deny with a note (fail-closed non-self)        |
| `stateset_outbox`           | `ctrl+g > o`           | Inspect dead-lettered durable outbox events and redrive them to the ready queue              |
| `stateset_attention`        | `ctrl+g > t`           | Unified triage across approvals, DLQ, low stock, returns, overdue bills/invoices, EDI errors |
| `stateset_orders`           | —                      | Browse recent orders in `rex.ui.pick` and inspect a selected order in a split block          |
| `stateset_agent_split`      | `ctrl+g > s`           | Split a selection-aware preview chat, `--apply` chat, or Governance Watch block              |
| `stateset_audit_verify`     | `ctrl+g > v`           | Run cryptographic Trust Kernel audit chain verification against the embedded SQLite store    |
| `stateset_open_finance`     | `ctrl+g > b`           | Open AP bills, AR invoices, GL trial balance, audit receipts, or launch Finance Cockpit      |
| `stateset_explain_selected` | `ctrl+g > e`           | Build exact-decimal `support-dossier.json` from neighboring selection and open beside agent  |
| `stateset_swarm`            | `ctrl+g > m`           | Launch the 4-pane Parallel Multi-Agent Commerce Swarm window                                 |
| `stateset_switch_store`     | `ctrl+g > x`           | Switch active store DB (`opts.stores` or custom path) live across all Rex actions            |
| `stateset_toggle_apply`     | `ctrl+g > p`           | Toggle spawned workspace/agent write posture between preview-only and `--apply`              |
| `stateset_playbooks`        | `ctrl+g > k`           | Search & launch all 100 executable Rex × iCommerce playbooks (10 domains × 10 workflows)     |

## iCommerce Server Control API (`/api/rex/*`) & Agent Skill

When running `stateset-server run --export-views`, the server keeps
`.stateset-rex/views/` synced automatically on `commerce.*` and `escalation.*`
events and exposes six role-gated control endpoints:

- `GET /api/rex/status` (`viewer+`) — live Rex environment, CLI version/API rev,
  attention counts (including overdue AP bills, AR invoices, and EDI errors),
  and outbox health.
- `GET /api/rex/datasets` (`viewer+`) — lists all 24 datasets, 10 groups, and 9
  workspace presets.
- `GET /api/rex/playbooks` (`viewer+`) — lists or filters all 100 executable
  playbooks (`?category=`, `?search=`, `?dataset=`).
- `GET /api/rex/playbooks/:id` (`viewer+`) — fetches one playbook by ID or
  number (`1..100`).
- `POST /api/rex/playbooks/:id/run` (`operator+`) — previews or launches a
  playbook (exports views, opens via `session.open_items`, hydrates selection
  context, and builds the agent prompt).
- `GET /api/rex/context` (`viewer+`) — sibling block selections, parsed X12 EDI
  references, 12 hydrated entity categories, and compact agent `prompt`.
- `GET /api/rex/explain?target=...&write_view=true` (`viewer+`) — builds an
  exact-decimal customer/order support dossier (optionally saving
  `support-dossier.json`).
- `POST /api/rex/export-views` (`operator+`) — atomically refreshes live CSV &
  JSON views on disk and emits `server.rex.views_exported`.
- `POST /api/rex/open` (`operator+`) — preview-first (`apply: true` requires a
  server booted with `--apply`) wrapper over `session.open_items`.

Inside `stateset-chat`, use `/rex`, `/open <dataset|group>`, `/explain [target]`,
`/playbooks [query]`, `/playbook <1..100|id>`, and `/agent [name|auto]` (plus
`--agent <name>` on the CLI).

## Security & Protocol Guarantees

- **Preview-first writes (`--apply`)**: `init`, `workspace`, `open`,
  `approvals approve/deny`, and `outbox redrive` never mutate files, Rex
  sessions, or `store.db` unless `--apply` is passed explicitly.
- **Exact decimal math end-to-end**: CSV exports, low-stock deficits, and
  support dossier lifetime spend use exact base-10 scaled BigInt arithmetic
  (never floats).
- **Read-only neighbor introspection**: `inspectRexNeighborBlocks` calls ONLY
  safe read-only selection/state methods discovered via `session.describe_block`.
- **Fail-closed operator identity & zero credential leakage in OSC 7577**:
  non-self-approval enforced on approvals; `OSC7577_TOKEN` and secret flags are
  stripped from child environments and resume `argv`.
