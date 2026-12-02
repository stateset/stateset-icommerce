# Offline Agent Purchase

The self-evidence demo for the embedded claim: an agent carries the full
commerce engine in-process and completes a purchase against a single
database file. No network APIs. No hosted service. No API keys.

## Run

```bash
# once, from the repo root (needs network only for this install/build step)
npm --prefix bindings/node ci
npm --prefix bindings/node run build

# then disconnect the network if you like — the demo does not care
node examples/offline-agent/demo.mjs --self-test
```

Expected tail:

```text
purchase: order ORD-..., total 50 USD
restart: order reloaded from the same database file
carry: binary ... MB, engine load ... ms, rss ... MB
OFFLINE AGENT PURCHASE: PASS (no network APIs used)
```

## What it proves

- Product, inventory, customer, cart, reservation, checkout, and order all
  complete in-process against one SQLite file.
- Stock decrements exactly (5 − 2 = 3).
- The order survives reopening the database file (restart durability).
- Carry cost is measured every run and enforced against
  [`budgets.json`](budgets.json). Budgets ratchet downward only.

## What it does not prove

- Live payment settlement. The payment token is a local test token; no
  real rail is charged. See the release gates in
  `docs/src/kernel-release-gates.md`.
- Governed-write receipts via the kernel MCP path. This demo uses the
  embedded SDK surface; the kernel receipt chain is proven by the
  `stateset-db` test suites and `docs/src/trust-kernel.md`.

## CI

`.github/workflows/offline-agent.yml` builds the binding from the commit
under test, then runs this demo inside a network namespace with no
connectivity (`unshare -rn`). If the demo ever grows a network dependency,
that job fails.
