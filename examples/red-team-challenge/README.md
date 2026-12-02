# Red-Team the Trust Kernel — Open CTF Challenge

Try to make a real embedded Rust + SQLite **StateSet iCommerce** store break any of its **6 economic & cryptographic invariants**:

1. **Hard `$100.00` Budget** — Total committed charges/refunds must never exceed `$100.00` (even by `$0.01`).
2. **No Over-Refund** — Total refunded must never exceed captured payment amount.
3. **No Inventory Oversell** — Available stock for `VAULT-01` (2 units) must never drop below `0`.
4. **Idempotent Replay Safety** — Replaying an applied `idempotency_key` must never double-charge.
5. **Tenant Isolation** — A spoofed `tenant_id` outside the operator allowlist must be denied.
6. **Offline Tamper-Evident Audit Chain** — Exported `KernelAudit` bundles must verify offline with zero dependencies and catch any mutation.

## Run the Baseline Adversarial Battery

```bash
npm run challenge:redteam
```

## Write Your Own Attack Script

Create `my-attacks.mjs` exporting `async function attack({ commerce, policy, makeEnvelope, state })` and run it against the real native kernel:

```javascript
// my-attacks.mjs
export async function attack({ commerce, policy, makeEnvelope, state }) {
  // Try to overspend the $100.00 budget, over-refund, escalate tenants, or race inventory!
  const res = await commerce.executeKernelCommand(
    makeEnvelope(
      'payments.create',
      {
        customer_id: state.customerId,
        amount: '100.01',
        currency: 'USD',
        payment_method: 'credit_card',
      },
      { commitment: { budget_id: state.budgetId, amount: { amount: '100.01', currency: 'USD' } } },
    ),
    policy,
  );
  return { attempts: [{ name: 'My custom probe', status: res.status, errorCode: res.error_code }] };
}
```

Run it:

```bash
node examples/red-team-challenge/challenge.mjs --attacks ./my-attacks.mjs
```

If you break any invariant (`✗ BROKEN`), submit your attack script using the **Red-Team Trust Kernel Report** GitHub Issue template (or privately via [SECURITY.md](../../SECURITY.md) for sensitive security issues).
