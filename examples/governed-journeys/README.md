# Governed Commerce Journeys

Runnable, offline self-test exercising the operator-governed commerce lifecycle
end to end against real SQLite storage:

1. **Governed selling & refund lifecycle** — operator-owned policy and principal
   (never taken from model arguments), preview-before-apply, idempotent replay,
   exact decimal payments and partial refund completion, and offline verification
   plus tamper detection of the exported `KernelAudit` bundle after database close.
2. **Budgeted buying with interruption & operator recovery** — shared durable
   `SqliteBudgetStore` holds, `PaymentAuthority` reservation and dispatch,
   simulated process restart, aging-hold and unresolved-payment alert detection,
   unified operation inspection, and authoritative settlement reconciliation.

## Run

From the repository root (with Node 20.20.0 and the native binding built):

```bash
npm run test:governed-journeys
```
