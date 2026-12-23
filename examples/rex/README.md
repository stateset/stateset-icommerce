# StateSet iCommerce × Superlogical Rex Blocks

Drop-in Lua modules for [Superlogical Rex](https://www.superlogical.com/rex/)
(`rex 1.0.1+`, API revision 31) supporting **non-terminal Files/Data blocks**,
**cross-block selection awareness for agents**, **OSC 7501 live status**, and
**OSC 7577 program resume**:

- [`stateset.lua`](./stateset.lua) — Registers 10 native Command Palette actions
  (`stateset_workspace`, `stateset_open_data`, `stateset_browse_store`,
  `stateset_send_selection`, `stateset_approvals`, `stateset_outbox`,
  `stateset_attention`, `stateset_orders`, `stateset_agent_split`,
  `stateset_audit_verify`) and optional OSC 7577 resume trust rules.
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

## Files, Data & Agent Side-by-Side

```bash
# Launch Data + Agent Studio (non-terminal views block beside selection-aware Agent Chat)
stateset-rex workspace --db ./store.db --preset data --apply

# Open any live commerce dataset in a non-terminal Rex block beside you
stateset-rex open orders --db ./store.db --apply

# Inspect neighboring non-terminal block selections + hydrated store entities
stateset-rex context --db ./store.db --prompt
```

See the full guide in [`docs/src/integrations/rex-blocks.md`](../../docs/src/integrations/rex-blocks.md).
