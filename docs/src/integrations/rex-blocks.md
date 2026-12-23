# Superlogical Rex Blocks

StateSet iCommerce integrates natively with [Superlogical Rex](https://www.superlogical.com/rex/)
(`rex 1.0.1+`, API revision 31) so **files, live commerce data, and AI agents
live side-by-side in one Rex window** — and the agent already knows what you
have selected in the neighboring block:

1. **Non-Terminal Data & File Blocks (`session.open_items`)** —
   `stateset-rex export-views` and `stateset-rex open` materialize live,
   exact-decimal CSV & JSON snapshots (`orders.csv`, `inventory.csv`,
   `approvals.csv`, `outbox-dlq.csv`, `returns.csv`, `customers.csv`,
   `audit-summary.json`) from your embedded SQLite `store.db` and open them
   beside your agent via Rex's `session.open_items` API (auto-selecting any
   registered non-terminal Files, Table/Grid, or Data Viewer block creator from
   `block_creator.list`).
2. **Cross-Block Selection Awareness (`stateset-rex context`, `stateset-chat`)** —
   Inspects sibling blocks in the active Rex window via `session.view` →
   `session.describe_block` → safe read-only `block.method` probing, reads what
   files or table rows you currently have selected in neighboring non-terminal
   blocks, hydrates matching live orders, SKUs, customers, and pending Trust
   Kernel approvals from `store.db`, and injects a concise
   `[Rex Workspace Context]` block directly into `stateset-chat` (auto-enabled
   inside Rex, or toggleable with `/rex on|off`).
3. **OSC 7501 Program Status Protocol (v0.4)** — `stateset-server run`,
   `stateset-chat`, `stateset-mcp-http`, and `stateset-rex watch` report live
   hierarchical status records (`idle`, `working`, `blocked` with
   `kind=permission`, `error`, `done`, `clear`). Pending Trust Kernel approvals
   and dead-lettered durable outbox events immediately surface as Rex tab badges
   and session picker indicators.
4. **OSC 7577 Program Resume Protocol (v0.6)** — StateSet foreground blocks
   authenticate resume commands with `OSC7577_TOKEN` (SHA-256 `mac`), strip
   sensitive flags (`--token`, `--api-key`, `--jwt-secret`), remove
   `OSC7577_TOKEN` from child processes, clear records on explicit user exit
   (`SIGINT`, `/exit`), and preserve records on `SIGTERM` / `SIGHUP`.
5. **Rex Lua Module (`stateset.lua`, 10 Command Palette Actions) & Live Event
   Watcher (`watch-commerce.lua`)** — Registers 10 native Command Palette
   actions (`Cmd+K` on macOS and iOS) backed by `rex.layout.*`, `rex.session.*`,
   `session.open_items`, `rex.ui.pick`, `rex.ui.input`, and `rex.exec`.

## Quick Start

### 1. Install the Rex Lua Module

Preview first (writes are gated behind `--apply`):

```bash
stateset-rex init --db ./store.db --operator operator:dom
stateset-rex init --db ./store.db --operator operator:dom --apply
```

This writes `~/.config/rex/stateset.lua` and `~/.config/rex/watch-commerce.lua`
(respecting `$XDG_CONFIG_HOME/rex` and `$REX_CONFIG`).

Add the setup snippet to `~/.config/rex/init.lua`:

```lua
require("stateset").setup({
  db = "/absolute/path/to/store.db",
  operator = "operator:dom",
  server_url = "http://127.0.0.1:3847",
  -- trust_resume = true, -- auto-trust StateSet OSC 7577 resume rules
  -- bind_keys = true,    -- bind ctrl+g > w/d/f/c/a/o/t/s shortcuts
})
```

Validate and reload Rex:

```bash
rex config check && rex config reload
```

### 2. Files, Live Commerce Data & Agent Side-by-Side (`data` Preset)

From Rex's Command Palette (`Cmd+K`), run **StateSet: Open Commerce Workspace**
and choose **Data + Agent Studio**, or launch directly from the CLI:

```bash
# Preview the Data + Agent Studio layout first
stateset-rex workspace --db ./store.db --preset data

# Launch Agent Chat + live Governance Watch (--export-views) + non-terminal Store Views block
stateset-rex workspace --db ./store.db --preset data --apply
```

Open any live store table or folder beside your focused pane at any time:

```bash
# Open live orders.csv in a non-terminal table/data block beside you
stateset-rex open orders --db ./store.db --apply

# Or inside stateset-chat directly:
/open orders
/open inventory
/open approvals
/open dir
```

When you select a row in the neighboring Table block or select a CSV/receipt
file in the neighboring Files block, `stateset-chat` (running with
`--rex-context`, automatic inside `$REX_BLOCK`) automatically hydrates the
selected Order, SKU stock, Customer, or Pending Approval from `store.db`. You
can inspect or toggle this live in chat with `/rex`, or query it from any other
agent (Claude Code, Codex, OpenCode) via:

```bash
stateset-rex context --db ./store.db --prompt
stateset-rex context --db ./store.db --json
```

Available workspace presets:

| Preset    | Blocks                                                                                         |
| --------- | ---------------------------------------------------------------------------------------------- |
| `data`    | Non-terminal Store Data/Files block (`session.open_items`) + `Agent Chat` + `Governance Watch` |
| `full`    | `iCommerce Server` + `Governance Watch` (left), `Agent Chat` + `Store Shell` (right)           |
| `compact` | `Governance Watch` + `Agent Chat`                                                              |
| `mcp`     | `MCP HTTP Server` + `Governance Watch` (left), `Store Shell` (right)                           |

### 3. Enable Dynamic Block Labels (`watch-commerce.lua`)

Run the event watcher inside your Rex session:

```bash
rex do ~/.config/rex/watch-commerce.lua
```

Whenever a StateSet block emits an OSC 7501 `blocked` (`kind=permission`)
approval alert or `error` (dead-lettered outbox event), the watcher updates the
block's label in real time and clears the badge once resolved.

## Command Palette Actions (`stateset.lua`)

| Action                    | Shortcut (`bind_keys`) | What it does                                                                              |
| ------------------------- | ---------------------- | ----------------------------------------------------------------------------------------- |
| `stateset_workspace`      | `ctrl+g > w`           | Pick a preset (`data`, `full`, `compact`, `mcp`) and open a multi-block Commerce window   |
| `stateset_open_data`      | `ctrl+g > d`           | Export fresh CSV/JSON store data and open it beside you via `session.open_items`          |
| `stateset_browse_store`   | `ctrl+g > f`           | Export live store views and open `.stateset-rex/views/` in a non-terminal Files block     |
| `stateset_send_selection` | `ctrl+g > c`           | Read neighboring non-terminal selection + hydrated entities and paste into agent block    |
| `stateset_approvals`      | `ctrl+g > a`           | Pick a pending Trust Kernel approval, approve/deny with a note (fail-closed non-self)     |
| `stateset_outbox`         | `ctrl+g > o`           | Inspect dead-lettered durable outbox events and redrive them to the ready queue           |
| `stateset_attention`      | `ctrl+g > t`           | Unified triage across pending approvals, outbox DLQ, low-stock SKUs, and pending returns  |
| `stateset_orders`         | —                      | Browse recent orders in `rex.ui.pick` and inspect a selected order in a split block       |
| `stateset_agent_split`    | `ctrl+g > s`           | Split a selection-aware preview chat, `--apply` chat, or Governance Watch block           |
| `stateset_audit_verify`   | —                      | Run cryptographic Trust Kernel audit chain verification against the embedded SQLite store |

## CLI Reference (`stateset-rex`)

```bash
# Setup & diagnostics
stateset-rex init [--dir <path>] [--db <path>] [--operator <id>] [--force] [--apply]
stateset-rex doctor [--db <path>] [--json]
stateset-rex status [--db <path>] [--emit-test] [--json]
stateset-rex creators [--json]

# Non-terminal data views & cross-block selection context
stateset-rex export-views [--only orders,inventory,...] [--out-dir <dir>] [--json]
stateset-rex open [orders|inventory|approvals|outbox|returns|customers|audit|dir|<file>] [--format csv|json] [--with <flavor>] [--apply]
stateset-rex context [--session <id>] [--block <id>] [--prompt] [--json]

# Multi-block workspace & live monitor pane
stateset-rex workspace [--preset data|full|compact|mcp] [--session <id>] [--apply]
stateset-rex watch [--db <path>] [--interval 5] [--export-views]

# Governance & store bridge (preview-only unless --apply)
stateset-rex approvals list [--status pending|all] [--json]
stateset-rex approvals approve <id> --by <operator-id> [--note "..."] [--apply]
stateset-rex approvals deny <id> --by <operator-id> [--note "..."] [--apply]
stateset-rex outbox health [--json]
stateset-rex outbox dead-letters [--json]
stateset-rex outbox redrive <event-id> [--reset-attempts] [--apply]
stateset-rex orders [--limit 25] [--json]
stateset-rex attention [--json]
stateset-rex audit verify [--json]
```

## iCommerce Server Control API (`/api/rex/*`) & Agent Skill

When running `stateset-server run --export-views`, the server keeps
`.stateset-rex/views/` synced automatically whenever `commerce.*` or
`escalation.*` events occur, and exposes four role-gated control endpoints:

- `GET /api/rex/status` (`viewer+`) — live Rex environment, installed `rex` CLI
  version/API revision, store attention counts, and outbox health.
- `GET /api/rex/context` (`viewer+`) — sibling Rex block selections, hydrated
  live commerce entities, and a compact agent-ready `prompt` string.
- `POST /api/rex/export-views` (`operator+`) — atomically refreshes live CSV &
  JSON views on disk and emits `server.rex.views_exported`.
- `POST /api/rex/open` (`operator+`) — preview-first (`apply: true` requires a
  server booted with `--apply`) wrapper over `session.open_items`.

The bundled **`commerce-rex-blocks`** skill (`cli/skills/commerce-rex-blocks/SKILL.md`
and `cli/.claude/skills/commerce-rex-blocks/SKILL.md`) is also registered in the
StateSet skills registry so agents automatically discover these workflows.

## Security & Protocol Guarantees

- **Preview-first writes (`--apply`)**: `init`, `workspace`, `open`,
  `approvals approve/deny`, and `outbox redrive` never mutate files, Rex
  sessions, or `store.db` unless `--apply` is passed explicitly.
- **Read-only neighbor introspection**: `inspectRexNeighborBlocks` calls ONLY
  an explicit allowlist of safe read-only selection/state methods discovered
  via `session.describe_block` — it never invokes mutating methods on sibling
  blocks.
- **Fail-closed operator identity**: `approvals approve` and `approvals deny`
  require an explicit `--by <operator-id>` and reject self-approval/self-denial.
- **Zero credential leakage in OSC 7577**: `OSC7577_TOKEN` is never printed or
  logged and is stripped from child process environments; secret CLI flags
  (`--token`, `--api-key`, `--jwt-secret`, `--password`) are stripped from
  reported resume `argv`.
- **Clean JSON pipes**: OSC 7501 and OSC 7577 escape sequences are emitted only
  on interactive TTYs and never when `--json` is active.
