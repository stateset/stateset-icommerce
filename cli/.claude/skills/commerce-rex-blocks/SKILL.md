---
name: commerce-rex-blocks
description: Operate StateSet iCommerce inside Superlogical Rex Blocks with non-terminal data views, cross-block selection context, OSC 7501 status, OSC 7577 resume, and Command Palette governance. Use when running `stateset-rex`, opening live store tables beside an agent, reading selections from neighboring Rex blocks, or managing approvals and outbox DLQ from Rex.
---

# Commerce Rex Blocks (Superlogical Rex)

Run files, live commerce tables, governance monitors, and AI agents side-by-side inside a single Superlogical Rex window.

## Key Commands

```bash
# Setup & diagnostics
stateset-rex init --db ./store.db --operator operator:dom --apply
stateset-rex doctor --db ./store.db

# Non-terminal data views & cross-block selection awareness
stateset-rex workspace --db ./store.db --preset data --apply
stateset-rex open orders --db ./store.db --apply
stateset-rex context --db ./store.db --prompt
stateset-rex creators --json

# Governance bridge (preview-first; add --apply to mutate)
stateset-rex approvals list --db ./store.db --json
stateset-rex approvals approve <id> --by operator:dom --note "Verified" --apply
stateset-rex outbox dead-letters --db ./store.db --json
stateset-rex outbox redrive <id> --reset-attempts --apply
```

## References

- `docs/src/integrations/rex-blocks.md`
- `examples/rex/stateset.lua`
- `examples/rex/watch-commerce.lua`
