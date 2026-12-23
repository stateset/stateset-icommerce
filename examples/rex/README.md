# StateSet iCommerce × Superlogical Rex Blocks

Drop-in Lua modules for [Superlogical Rex](https://www.superlogical.com/rex/)
(`rex 1.0.1+`, API revision 31) supporting **100 executable playbooks**,
**24 live exact-decimal data views**, **9 multi-block workspace presets**,
**cross-block selection & X12 EDI hydration**, **OSC 7501 live status**, and
**OSC 7577 multi-store program resume**:

- [`stateset.lua`](./stateset.lua) — Registers 16 native Command Palette actions
  (including `stateset_playbooks` on `ctrl+g > k` for all 100 workflows), 15
  optional `ctrl+g > ...` keybindings, and multi-store OSC 7577 resume trust
  rules.
- [`watch-commerce.lua`](./watch-commerce.lua) — Subscribes to
  `terminal.program_status_changed` and `block_creators_changed` via `rex.on`
  to dynamically update Rex block labels when StateSet blocks report OSC 7501
  `blocked` (pending approval) or `error` (outbox DLQ) states.

## Install via CLI (Recommended)

```bash
# Preview what will be installed into ~/.config/rex/
stateset-rex init --db ./store.db --operator operator:dom

# Install stateset.lua and watch-commerce.lua
stateset-rex init --db ./store.db --operator operator:dom --apply

# Validate and reload Rex config
rex config check && rex config reload
```

## Quick Commands

```bash
# Launch specialized multi-block workspaces (data, finance, support, swarm, edi, storefront, full, compact, mcp)
stateset-rex workspace --db ./store.db --preset finance --apply
stateset-rex workspace --db ./store.db --preset swarm --apply

# Open live commerce tables or dataset groups beside your agent
stateset-rex open finance --db ./store.db --apply
stateset-rex open low-stock --db ./store.db --apply
stateset-rex open audit-receipts --db ./store.db --apply

# Inspect sibling non-terminal selections & X12 EDI reconciliation context
stateset-rex context --db ./store.db --prompt

# Build an exact-decimal support dossier for a selected order/customer
stateset-rex explain --from-context --write-view --db ./store.db
```

See the full guide in [`docs/src/integrations/rex-blocks.md`](../../docs/src/integrations/rex-blocks.md)
and the complete 100-playbook catalog in [`docs/src/integrations/rex-playbooks.md`](../../docs/src/integrations/rex-playbooks.md).
