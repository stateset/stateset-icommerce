# Production 3PL Deployment Profile

A certified, least-privilege strict Trust Kernel deployment profile for
third-party logistics (3PL) fulfillment providers (such as DCL Logistics,
Capacity, and multi-warehouse fulfillment agents).

## Why a Dedicated 3PL Profile?

Warehouse automation and 3PL fulfillment agents need authority to pick, pack,
split-ship, reserve/confirm stock, and receive RMAs — **without** holding
authority to capture payments, settle refunds, cancel merchant orders, or post
general ledger adjustments.

This profile enforces that boundary inside the Rust Trust Kernel (never via
model prompts):

- **Policy artifact:** [`kernel/examples/3pl-fulfillment-policy.json`](https://github.com/stateset/stateset-icommerce/blob/master/kernel/examples/3pl-fulfillment-policy.json)
- **Principal artifact:** [`kernel/examples/3pl-fulfillment-principal.json`](https://github.com/stateset/stateset-icommerce/blob/master/kernel/examples/3pl-fulfillment-principal.json)
- **Executable certification suite:** `cli/test/unit/3pl-deployment-profile.test.js`

## Granted vs. Denied Capabilities

| Capability | Included in 3PL Profile | Purpose |
| --- | :---: | --- |
| `orders.transition` | Yes | Advance orders (`pending` → `confirmed` → `processing`) |
| `orders.ship` | Yes | Full and per-line partial/split-box fulfillment confirming reservations |
| `orders.ship_reserved` | Yes | Single-command atomic partial/full shipment + physical stock deduction on paid orders |
| `shipments.create` | Yes | Create carrier shipment records and labels |
| `inventory.item.create` | Yes | Onboard warehouse SKUs |
| `inventory.reserve` | Yes | Allocate stock against orders |
| `inventory.reservation.confirm` | Yes | Confirm full or partial reservations |
| `inventory.reservation.release` | Yes | Release unshipped allocations |
| `inventory.order.fulfill` | Yes | Post physical stock consumption for shipped orders (`fulfill_order_stock`) |
| `returns.create` / `returns.tracking.add` / `returns.transition` | Yes | RMA intake, inbound tracking, and warehouse receipt |
| `payments.*` (create, complete, refund, void) | **No (Denied)** | Financial settlement remains isolated to merchant/finance principals |
| `checkout.commit` / `orders.cancel` / `gl.*` | **No (Denied)** | Checkout, cancellation, and accounting postings stay out of 3PL scope |

## Certified Operational Guarantees

Every guarantee below is exercised end-to-end by
`cli/test/unit/3pl-deployment-profile.test.js` against a live SQLite store and
verified offline:

1. **Split-box partial fulfillment correctness:** Calling MCP `ship_order` with
   `lines: [{ orderItemId, quantity }]` ships only the selected lines, deducts
   physical stock only for the shipped SKU(s), keeps unshipped lines open and
   allocated, and seals a SHA-256 governed receipt.
2. **Atomic over-shipment rollback:** Attempting to ship more units than remain
   on any line fails in a single database transaction — leaving order `status`,
   `version`, `shipped_quantity`, physical inventory, and `kernel_outbox`
   completely unchanged.
3. **Fail-closed privilege escalation:** Any attempt by the 3PL principal to
   invoke a financial command (`payments.create_refund`, `payments.complete`,
   etc.) is refused by the Trust Kernel and recorded as a durable `rejected`
   receipt in the audit chain.
4. **Offline audit verification:** Exported `KernelAudit` bundles verify
   cryptographically without database access via both the native Rust verifier
   and the zero-dependency CLI verifier (`stateset-verify`), detecting any
   single-character or single-cent tamper.

## Deploying in Strict MCP Mode

Replace `tenant:replace-me` and `store:replace-me` in both JSON files, then
launch the MCP server in strict mode:

```bash
npx -y -p @stateset/cli stateset-mcp \
  --db ./warehouse.db \
  --profile operations \
  --apply \
  --kernel-policy ./3pl-fulfillment-policy.json \
  --kernel-principal ./3pl-fulfillment-principal.json \
  --kernel-store-id store:warehouse-west
```

Verify the exported audit trail offline at any time (for merchant/3PL SLA
reconciliation):

```bash
npx -y -p @stateset/cli stateset-verify --bundle ./warehouse-audit-bundle.json
```

## Running the Certification Suite

```bash
node --test cli/test/unit/3pl-deployment-profile.test.js
```
