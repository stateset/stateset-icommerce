# AI commerce kernel execution

StateSet's domain repositories remain the embedded commerce engine. The AI
commerce kernel contract adds a uniform control plane around them: a versioned
command enters, policy and concurrency guards run, the domain mutation and its
event commit atomically, and a machine-readable receipt leaves.

Strict mode covers all 525 mutations in the MCP registry. Of those, 355 call
native commands, 168 use named host commands, and two orchestrate governed
steps for plans and replay. Each endpoint still limits the available tools by
profile, operator policy and principal. External integrations require their
configured drivers. Each host entry in the [generated boundary](../../kernel/mutation-boundary.json)
identifies whether its adapter runs at the endpoint, ships as a provider
implementation, or must be supplied by the operator. The [host deployment guide](kernel-host-effects.md)
lists the resources those commands need.

## Contract

`stateset_core::CommandEnvelope<T>` carries the fields that must not be hidden
in prompts or process-local context:

- command identity and a required idempotency key;
- authenticated principal, tenant, delegation, and capabilities;
- store, correlation, causation, trace, and deadline context;
- expected aggregate version and expected policy version;
- approval and cryptographic authority evidence;
- an optional economic mandate (objective, issuer, subject, scope, validity);
- an optional exact resource commitment (budget, fiat money or non-fiat asset,
  quantity, counterparty, and supporting evidence);
- an explicit `preview` or `apply` execution mode.

Constructors default to `preview`. Runtimes must never infer `apply` from model
text. They should validate the envelope, authenticate the principal, evaluate
policy, verify approval and optimistic version, then invoke the domain command.

`KernelPolicy` is a versioned, deny-by-default command allow-list. Each command
rule declares required capabilities and whether approval evidence is mandatory.
Evaluation also rejects policy-version mismatch, approval scope mismatch, and
expired approval. The resulting decision ID, policy version, and stable reason
codes are copied into the receipt.

Command rules require tenant and store scope by default. Agent principals must
also identify their delegating principal. When approval is required, its
evidence is bound to the command type, tenant, store, and idempotency key; it
cannot be replayed for another merchant or semantic intent.

High-assurance deployments can add `with_signed_authority()` to a command rule
and register trusted Ed25519 keys on the policy. The authority signs an RFC 8785
canonical SHA-256 digest of the complete semantic intent, including principal,
tenant, store, payload, versions, deadline, and approval. Changing any bound
field invalidates the signature; key ID, issuer, and validity-window failures
produce stable policy reason codes.

## Bounded economic autonomy

`EconomicAgent` is the first-class operator-owned identity for an autonomous
actor. It binds an agent ID to its delegating principal, organizational role,
tenant, store, capabilities, budget IDs, credentials, and optional Ed25519
public key. `agent.command(...)` produces a correctly scoped, delegated kernel
envelope; the identity document itself stays outside model arguments.

`EconomicAuthority` productizes command policy as three explicit tiers. Each
rule names an autonomous ceiling, a higher approval ceiling, and therefore an
implicit deny range above it. `compile(agent)` verifies that the agent actually
holds the named capability and emits a deny-by-default `KernelPolicy` scoped to
that agent's tenant and store. Tiers may use exact fiat money or exact asset
amounts, but never mix denominations.

```rust,ignore
let agent = EconomicAgent::new(
    "agent:acme:procurement:7",
    "company:acme",
    "procurement",
    "tenant:acme",
    "store:production",
)
.with_capabilities(["payments.create"])
.with_budgets(["budget:procurement:monthly"]);

let authority = EconomicAuthority::new("procurement-v4").allow(
    "payments.create",
    EconomicAuthorityRule::money(
        "payments.create",
        Money::new(dec!(2500.00), CurrencyCode::USD),
        Money::new(dec!(25000.00), CurrencyCode::USD),
    )
    .with_budget(),
);
let policy = authority.compile(&agent)?;
```

Complete operator-owned JSON documents are available in
[`economic-agent.json`](../../kernel/examples/economic-agent.json) and
[`economic-authority.json`](../../kernel/examples/economic-authority.json).
The all-zero example key is deliberately non-production material.

The public intent vocabulary is deliberately smaller than the domain catalog.
`commerce.transactions(agent)` exposes `quote`, `buy`, `sell`, `pay`,
`fulfill`, `return_order`, `refund`, and `subscribe`. These methods create
framework-neutral `EconomicIntent` values carrying identity, scope,
idempotency, exact commitments, and protocol/domain payloads. Adapters map that
stable vocabulary onto ICP and governed domain commands; hundreds of lower-level
tools remain implementation detail.

`EconomicReceipt::from_execution(...)` projects a domain receipt into a compact
artifact containing the agent, principal, intent, exact commitment, policy
decision, canonical result hash, audit-chain hash, and optional settlement
evidence. Agent, merchant, and settler can independently Ed25519 co-sign the
same RFC 8785/SHA-256 digest. Verification uses a caller-owned trusted-key map;
embedded key material is never accepted as its own trust proof. Any change to
the result hash, transaction ID, amount, policy decision, or audit anchor
invalidates every signature.

`EconomicMandate` turns an objective into durable, machine-checkable command
context. It binds the objective to its issuing principal, the agent that may
pursue it, allowed command names, tenant/store boundaries, and a validity
window. `KernelCommandPolicy::with_mandate()` makes this context mandatory.
Policy rejects subject or issuer substitution, cross-tenant/store reuse,
commands outside the mandate, future mandates, and expired mandates.

`EconomicCommitment` declares what the command will place at risk:

```json
{
  "budget_id": "budget:cx-daily",
  "amount": { "amount": "149.00", "currency": "USD" },
  "counterparty_id": "customer:1837",
  "quantity": "1",
  "evidence": ["ticket:991", "return:rma-42"]
}
```

Non-fiat and chain-qualified assets use a separate exact contract rather than
pretending token symbols are ISO currencies:

```json
{
  "asset_amount": {
    "amount": "25.125",
    "asset": "eip155:8453/erc20:0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913"
  }
}
```

Asset amounts are decimal strings and asset identifiers are trimmed,
case-sensitive values of at most 256 bytes. A commitment cannot contain both
`amount` and `asset_amount`, and an asset commitment cannot name a fiat budget.
Command rules can set `max_asset_amount` and `approval_above_asset`; both bind
the amount and exact asset identifier. A2A escrow creation and funding bind
these declarations to executor-observed escrow state before custody changes.
The escrow model canonicalizes bare symbols to uppercase, so those commitments
use forms such as `USDC`; chain-qualified identifiers and checksum-sensitive
addresses are preserved byte-for-byte.

Asset authority on other commands fails closed with
`policy.asset_binding_unsupported`. In particular, `x402.settle` records a
transfer that already occurred externally, so enforcing a newly declared limit
there would be after-the-fact accounting rather than authorization. Durable
asset budgets are intentionally deferred until the kernel has reservation,
release, expiry, refund, and final-settlement semantics; a permanent debit at
escrow funding would strand authority when custody later unwinds.

## Sequencer-to-kernel marketplace execution

The sequencer is an ordered transport, not an authority oracle.
`@stateset/cli/marketplace` provides `KernelMarketplaceBridge`, which consumes
signed `marketplace.award.created` events and derives governed commands from
local configuration. Buyer and merchant workers remain separate economic
actors: the buyer creates escrow while the winning merchant reserves inventory,
each under its own identity, principal delegation, capabilities, and policy.

The bridge maintains a durable SQLite inbox and cursor. It authenticates the
message against an operator-owned agent registry, enforces tenant/store scope,
and rejects planner output that changes the local principal. Command IDs and
idempotency keys are deterministically derived from the sequencer event, so a
crash between kernel execution and receipt publication safely replays the
sealed receipt instead of executing commerce twice. The cursor advances only
after terminal handling.

Marketplace signatures bind the complete canonical message, including the
award, accepted bid, counterparty, exact money and settlement asset, quantity,
addresses, expiry, and reply chain. Transport-level VES signatures should also
be enabled in production; application and transport signatures protect
different boundaries.

Command policy can apply a per-transaction `max_amount`, require approval only
above `approval_above`, cap inventory or capacity with `max_quantity`, and
evaluate declared `allowed_counterparty_ids`.
Currency mismatches fail closed and amounts remain decimal strings end to end.
Checkout, payment, refund, and subscription-charge executors on both SQLite
and PostgreSQL additionally bind the declared amount to the exact domain amount
before preview or apply. This stops an agent from obtaining authorization for
`$10.00` while placing `$100.00` in the payload. Refund binding occurs after
the payment is locked and the actual refundable amount is resolved;
subscription binding uses the locked billing-cycle total. Checkout preview
re-derives coupons and automatic promotions, then binds the resulting order
total. Apply performs the same comparison inside its checkout savepoint, so a
mismatch rolls back the order and inventory reservations. A completed cart
can only replay through its original kernel idempotency key; a different
economic command is rejected rather than receiving success or another debit.

`with_budget()` additionally requires a named, operator-provisioned durable
budget. SQLite and PostgreSQL lock its balance, verify principal, tenant, store,
currency, and validity window, then record exactly one debit per idempotency key
in the same transaction as the domain mutation and receipt. Preview performs
the complete balance check without debiting. Concurrent commands cannot spend
the same remaining balance, failed commands roll the debit back, and replaying
a successful command does not debit twice. `economic_budget_status` exposes
exact committed and available decimal-string balances.

Budget debits currently bind to `checkout.commit`, `payments.create`,
`payments.create_refund`, `subscriptions.charge`, `ap.bill.create`,
`ap.payment.create`, `ap.run.create`, `ar.write_off.create`, `invoices.create`,
`invoices.payment.record`, `invoices.write_off`, `procurement.create`,
`gift_cards.create`, `gift_cards.charge`, `store_credits.create`,
`store_credits.apply`, `prepayments.create`, `prepayments.apply`,
`vendor_credits.create`, `vendor_credits.apply`, `payment_obligations.create`,
and `payment_obligations.record_payment`. A policy that configures
`with_budget()`, `max_amount`, or `approval_above` for another command fails
closed with `policy.money_binding_unsupported` until that command has a
domain-specific observed-amount binding. A signed declaration alone is not
treated as proof of what the underlying mutation commits.

The same distinction applies to counterparties. Payments, refunds,
subscription charges, AR write-offs (`ar.write_off.create`), invoices
(`invoices.create`, `invoices.payment.record`, `invoices.write_off`), and store
credits (`store_credits.create`, `store_credits.apply`) map their customer to
`customer:<uuid>`, while AP bills (`ap.bill.create`), AP payments
(`ap.payment.create`), purchase orders (`procurement.create`), prepayments
(`prepayments.create`, `prepayments.apply`), vendor credits
(`vendor_credits.create`, `vendor_credits.apply`), and payment obligations
(`payment_obligations.create`, `payment_obligations.record_payment`) map their
supplier to `supplier:<uuid>` and compare it with the signed declaration. A
mismatch or an unresolvable declared target is rejected before mutation. Other
executor policies with a non-empty `allowed_counterparty_ids` reject with
`policy.counterparty_binding_unsupported` until they define an equivalent
observed identity mapping.

Quantity ceilings (`max_quantity`) bind to observed unit counts on
`inventory.item.create`, `inventory.reserve`, `inventory.reservation.confirm`,
`checkout.commit`, `orders.ship`, `receiving.items.receive`,
`receiving.put_away.create`, `transfers.create`, `transfers.receive_line`,
`backorders.create`, `backorders.fulfill`, and `backorders.allocate`.
Other commands with `max_quantity` fail closed with
`policy.quantity_binding_unsupported`.

Provision budgets from trusted operator code, never from a model-facing tool:

```javascript
await commerce.provisionEconomicBudget({
  budget_id: 'budget:procurement:2026-09',
  principal_id: 'agent:procurement',
  tenant_id: 'tenant:acme',
  store_id: 'store:production',
  limit: { amount: '100000.00', currency: 'USD' },
  valid_from: '2026-09-01T00:00:00Z',
  expires_at: '2026-10-01T00:00:00Z',
});
```

Provisioning the identical definition is idempotent, which makes deployment
restarts safe. Reusing an ID with a changed principal, scope, limit, currency,
or validity window is rejected; budget authority cannot be reset by replacing
configuration. Native agent toolkits accept trusted `mandate` and `commitment`
values (or callbacks) through execution options before approval and authority
signing occur.

Every newly produced `ExecutionReceipt` contains `economic_context`: the
authenticated principal and delegation, store and correlation ID, mandate,
commitment, approval ID, and signed-authority issuer. That context is sealed in
the append-only receipt audit chain, producing a portable economic receipt
rather than an opaque success message.

To produce the signature, first attach `AuthorityEvidence` with its issuer, key
ID, issue time, expiry, and an empty signature. Compute
`authority_signing_hash`, sign that digest, then replace the empty signature
with its hex-encoded Ed25519 value. The authority metadata is itself in the
signed preimage, so a bearer cannot extend the expiry or substitute an issuer.

`ExecutionReceipt<T>` is the stable response contract. It includes structured
status and retry guidance, affected aggregate/version, committed event IDs,
policy evidence, portable economic context, and an optional audit hash. Agents
should branch on status, error codes, and retry disposition—not error prose.

The current additive wire version is `1.0`. Existing direct repository APIs are
unchanged; adapters can adopt the envelope incrementally.

## Deploying the strict MCP profile

The stdio and HTTP binaries load identity and policy only from
operator-controlled files or environment variables:

```bash
stateset-mcp --db ./store.db --apply \
  --kernel-policy ./kernel-policy.json \
  --kernel-principal ./kernel-principal.json \
  --kernel-store-id store:production
```

The equivalent environment variables are `STATESET_KERNEL_POLICY`,
`STATESET_KERNEL_PRINCIPAL`, and `STATESET_KERNEL_STORE_ID`. Supplying only part
of the configuration aborts startup. Policy and principal never enter the tool
schema, so an agent cannot replace its identity, capabilities, tenant, store,
or trusted keys. Strict mode is automatic when these inputs are configured.
For durable stdio or HTTP stores, `--apply` fails closed unless this complete
trusted profile is present. `--kernel-allow-legacy-writes` is the only explicit
CLI escape hatch; the ephemeral HTTP demo remains writable without configuring
production authority because its private temporary database is discarded.

Example principal file:

```json
{
  "id": "agent:checkout",
  "kind": "agent",
  "tenant_id": "tenant:acme",
  "delegated_by": "user:operator",
  "capabilities": ["checkout.commit", "payments.create"]
}
```

`--kernel-allow-legacy-writes` deliberately disables strict exposure for a
controlled migration. It should never be used on an autonomous-agent endpoint.
Starting templates are available in
[`kernel/examples/strict-policy.json`](../../kernel/examples/strict-policy.json)
and
[`kernel/examples/strict-principal.json`](../../kernel/examples/strict-principal.json);
replace every placeholder and narrow capabilities before deployment.
[`kernel/examples/bounded-economic-policy.json`](../../kernel/examples/bounded-economic-policy.json)
shows a signed procurement-style rule with a `$25,000.00` hard ceiling and
human approval above `$2,500.00`; its all-zero public key is intentionally a
non-production placeholder.

## Finance, inventory, subscriptions and receiving

Each capability below can be granted independently in the host policy and principal.
The native executor runs the repository operation on the same SQLite or PostgreSQL
transaction that seals its receipt. Preview runs the operation under a savepoint and
rolls back the domain changes, including repository outbox events. Apply records
the domain result and a command-context event. The retry key is bound to the
authenticated request.

| Operations                                                                               | Capabilities                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ---------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Create a GL account or initialize the standard chart                                     | `ledger.account.create`, `ledger.chart.initialize`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Create a manual journal draft or create and post it immediately                          | `ledger.journal.draft`, `ledger.journal.create_posted` (required for `autoPost: true`)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Void a posted journal                                                                    | `ledger.void`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Create and change an accounting period                                                   | `ledger.period.create`, `ledger.period.open`, `ledger.period.close`, `ledger.period.reopen`, `ledger.period.lock`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Run month-end close                                                                      | `ledger.month.close`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Reverse a posted journal or revalue foreign-currency balances                            | `ledger.reverse`, `ledger.revalue`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Approve a supplier bill or resolve its dispute                                           | `ap.bill.approve`, `ap.bill.dispute.resolve`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Apply captured customer funds to invoices or undo an application                         | `ar.payment.apply`, `ar.payment.unapply`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Enroll a subscriber and control billing                                                  | `subscriptions.enroll`, `subscriptions.pause`, `subscriptions.resume`, `subscriptions.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Enroll a paid order or record a processor-collected membership renewal                   | `subscriptions.membership.enroll`, `subscriptions.membership.renew`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Edit subscription terms and status                                                       | `subscriptions.update`, `subscriptions.update_status` (required for a status change)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Skip or settle a billing cycle                                                           | `subscriptions.cycle.skip`, `subscriptions.cycle.mark_paid`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Create, apply and void customer credit memos                                             | `ar.credit_memo.create`, `ar.credit_memo.apply`, `ar.credit_memo.void`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Log AR collection activity, update collection status, or send dunning letters            | `ar.collection.log`, `ar.collection.status.update`, `ar.dunning.send`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Create, edit, recalculate, issue, view, dispute, settle, write off, or void an invoice   | `invoices.create`, `invoices.update`, `invoices.item.add`, `invoices.item.update`, `invoices.item.remove`, `invoices.recalculate`, `invoices.send`, `invoices.mark_viewed`, `invoices.dispute`, `invoices.payment.record`, `invoices.write_off`, `invoices.void`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Replace automatic posting accounts or reclose an adjusted period                         | `ledger.posting_config.set`, `ledger.period.reclose`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Write off or reinstate an invoice balance                                                | `ar.write_off.create`, `ar.write_off.reverse`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Enter, edit, dispute or cancel a supplier bill and manage draft line items               | `ap.bill.create`, `ap.bill.update`, `ap.bill.item.add`, `ap.bill.item.remove`, `ap.bill.dispute`, `ap.bill.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Create, clear, or void an allocated supplier payment                                     | `ap.payment.create`, `ap.payment.clear`, `ap.payment.void`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Create, approve, process and cancel supplier payment runs                                | `ap.run.create`, `ap.run.approve`, `ap.run.process`, `ap.run.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Adjust stock and allocate available stock to backorders                                  | `inventory.adjust`, `backorders.allocate_available`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Create and price subscription plans, activate or archive them                            | `subscriptions.plan.create`, `subscriptions.plan.update`, `subscriptions.plan.activate`, `subscriptions.plan.archive`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Create a warehouse receipt manually or from an outstanding purchase order                | `receiving.receipt.create`, `receiving.receipt.create_from_po`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Start receiving, record quantities, finish or cancel the receipt                         | `receiving.receipt.start`, `receiving.items.receive`, `receiving.receipt.complete`, `receiving.receipt.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Create, release, complete and cancel picking waves                                       | `fulfillment.wave.create`, `fulfillment.wave.release`, `fulfillment.wave.complete`, `fulfillment.wave.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Manage warehouse pick, pack, carton and ship tasks                                       | `fulfillment.pick.create`, `fulfillment.pick.create_for_order`, `fulfillment.pick.assign`, `fulfillment.pick.start`, `fulfillment.pick.complete`, `fulfillment.pick.report_short`, `fulfillment.pick.cancel`, `fulfillment.pack.create`, `fulfillment.pack.assign`, `fulfillment.pack.start`, `fulfillment.pack.complete`, `fulfillment.pack.cancel`, `fulfillment.carton.add`, `fulfillment.carton.item.add`, `fulfillment.carton.mark_label_printed`, `fulfillment.ship.create`, `fulfillment.ship.assign`, `fulfillment.ship.print_label`, `fulfillment.ship.complete`, `fulfillment.ship.cancel`                                                                                                                                               |
| Transfer stock between locations, receive lines and reconcile shortages                  | `transfers.create`, `transfers.ship`, `transfers.receive_line`, `transfers.complete`, `transfers.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Create, update, cancel or fulfill backorders                                             | `backorders.create`, `backorders.update`, `backorders.cancel`, `backorders.fulfill`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Reserve inventory for a backorder, confirm, release or expire allocations                | `backorders.allocate`, `backorders.allocation.confirm`, `backorders.allocation.release`, `backorders.allocation.expire`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Create, advance, receive and cancel supplier shipments                                   | `warehouse.inbound.create`, `warehouse.inbound.in_transit`, `warehouse.inbound.arrive`, `warehouse.inbound.receive_line`, `warehouse.inbound.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Record failed payments or cancel unsettled payments                                      | `payments.fail`, `payments.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Post physical stock for a shipped order                                                  | `inventory.order.fulfill`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Manage lot lifecycle, adjustments, reservations, consumption, genealogy and certificates | `lots.create`, `lots.update`, `lots.adjust`, `lots.consume`, `lots.reserve`, `lots.reservation.confirm`, `lots.reservation.release`, `lots.transfer`, `lots.split`, `lots.merge`, `lots.quarantine`, `lots.release_quarantine`, `lots.certificate.add`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Manage serial lifecycle, reservations, moves, ownership, quarantine and scrapping        | `serials.create`, `serials.update`, `serials.status.change`, `serials.reserve`, `serials.reservation.confirm`, `serials.reservation.release`, `serials.move`, `serials.ownership.transfer`, `serials.sell`, `serials.ship`, `serials.return`, `serials.activate`, `serials.quarantine`, `serials.release_quarantine`, `serials.lot.quarantine`, `serials.lot.release_quarantine`, `serials.scrap`                                                                                                                                                                                                                                                                                                                                                  |
| Create, update, start, record item results and complete a quality inspection             | `quality.inspection.create`, `quality.inspection.update`, `quality.inspection.start`, `quality.inspection.result.record`, `quality.inspection.complete`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Open, cancel or close a non-conformance report with disposition                          | `quality.ncr.create`, `quality.ncr.close`, `quality.ncr.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Place and release stock quality holds and manage defect codes                            | `quality.hold.create`, `quality.hold.release`, `quality.defect_code.create`, `quality.defect_code.deactivate`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Capitalize, place in service, dispose and write off fixed assets                         | `assets.create`, `assets.place_in_service`, `assets.dispose`, `assets.write_off`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Generate depreciation schedules and post periodic depreciation                           | `assets.schedule.generate`, `assets.depreciation.post`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Create revenue contracts, schedule obligations and recognize revenue                     | `revenue.contract.create`, `revenue.schedule.generate`, `revenue.recognize`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Register/update suppliers and manage purchase orders, line items, and lifecycle          | `suppliers.create`, `suppliers.update`, `procurement.create`, `procurement.update`, `procurement.submit`, `procurement.approve`, `procurement.send`, `procurement.acknowledge`, `procurement.hold`, `procurement.complete`, `procurement.cancel`, `procurement.item.add`, `procurement.item.update`, `procurement.item.remove`                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Receive a purchase order and post physical stock                                         | `procurement.receive`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Manage sales channels and channel locks                                                  | `channels.create`, `channels.update`, `channels.delete`, `channels.lock.set`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Maintain price levels and per-product prices                                             | `price_levels.create`, `price_levels.update`, `price_levels.delete`, `price_levels.entry.set`, `price_levels.entry.delete`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Maintain scheduled prices and schedule entries                                           | `price_schedules.create`, `price_schedules.update`, `price_schedules.delete`, `price_schedules.entry.set`, `price_schedules.entry.delete`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Maintain external value mappings                                                         | `integration_mappings.create`, `integration_mappings.update`, `integration_mappings.delete`, `integration_mappings.bulk_upsert`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Maintain field mappings and bulk imports                                                 | `integration_field_mappings.create`, `integration_field_mappings.update`, `integration_field_mappings.delete`, `integration_field_mappings.bulk_create`, `integration_field_mappings.bulk_delete`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Maintain supplier catalog and unit costs                                                 | `supplier_skus.create`, `supplier_skus.update`, `supplier_skus.delete`, `supplier_skus.bulk_upsert`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Maintain unit classes, base units and conversion rules                                   | `units.class.create`, `units.class.delete`, `units.unit.create`, `units.unit.set_base`, `units.unit.delete`, `units.rule.create`, `units.rule.delete`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Manage B2B companies and contacts                                                        | `companies.create`, `companies.update`, `companies.delete`, `companies.create_contact`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Manage production batches and membership                                                 | `production_batches.create`, `production_batches.update`, `production_batches.delete`, `production_batches.add_work_orders`, `production_batches.remove_work_order`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Configure shipping zones                                                                 | `shipping_zones.create`, `shipping_zones.update`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Configure zone shipping rates                                                            | `zone_shipping_methods.create`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Issue and manage stored-value gift cards                                                 | `gift_cards.create`, `gift_cards.charge`, `gift_cards.refund`, `gift_cards.disable`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Issue and redeem customer credit                                                         | `store_credits.apply`, `store_credits.create`, `store_credits.adjust`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Capture stock balances                                                                   | `stock_snapshots.capture`, `stock_snapshots.delete`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Record topology metrics                                                                  | `topology_snapshots.delete`, `topology_snapshots.capture`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Manage search configuration and activation                                               | `search_configs.delete`, `search_configs.create`, `search_configs.update`, `search_configs.update_activation`, `search_configs.set_active`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Record authenticated subject activity                                                    | `activity_logs.record`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| Maintain customer segment rules                                                          | `segments.create`, `segments.update`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Manage supplier prepayments and reversals                                                | `prepayments.create`, `prepayments.apply`, `prepayments.reverse_application`, `prepayments.refund`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Manage vendor credits and applications                                                   | `vendor_credits.create`, `vendor_credits.apply`, `vendor_credits.reverse_application`, `vendor_credits.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Manage amounts owed to suppliers                                                         | `payment_obligations.create`, `payment_obligations.record_payment`, `payment_obligations.set_status`, `payment_obligations.link_bill`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Ingest and transition EDI documents                                                      | `edi_documents.create`, `edi_documents.set_status`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Return stock to suppliers and issue linked credit                                        | `vendor_returns.create`, `vendor_returns.submit`, `vendor_returns.cancel`, `vendor_returns.process`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| Resolve and post incoming orders                                                         | `purgatory.ingest`, `purgatory.map_line`, `purgatory.post`, `purgatory.delete`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Record fraud assessments, reviews and rules                                              | `fraud.create_rule`, `fraud.update_rule`, `fraud.create_assessment`, `fraud.review_assessment`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Manage customer wishlists                                                                | `wishlists.create`, `wishlists.add_item`, `wishlists.remove_item`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Create loyalty rewards                                                                   | `rewards.create`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Enroll customers and manage points                                                       | `loyalty.create`, `loyalty.enroll`, `loyalty.points.earn`, `loyalty.points.redeem`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Verify and moderate product reviews                                                      | `reviews.create`, `reviews.approve`, `reviews.reject`, `reviews.flag`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Edit cart items, totals, addresses and lifecycle                                         | `carts.delete`, `carts.items.clear`, `carts.discount.remove`, `carts.ready_for_payment`, `carts.checkout.begin`, `carts.cancel`, `carts.abandon`, `carts.expire`, `carts.inventory.reserve`, `carts.inventory.release`, `carts.recalculate`, `carts.item.update`, `carts.item.remove`, `carts.update`, `carts.update_with_coupon`, `carts.billing_address.set`, `carts.shipping.set`, `carts.tax.set`                                                                                                                                                                                                                                                                                                                                              |
| Maintain customer accounts and address books                                             | `customers.update`, `customers.update_status`, `customers.delete`, `customers.find_or_create`, `customers.address.add`, `customers.address.update`, `customers.address.delete`, `customers.address.set_default`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Edit catalog products and variants                                                       | `products.update`, `products.update_status`, `products.delete`, `products.activate`, `products.archive`, `products.variant.add`, `products.variant.update`, `products.variant.delete`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Manage parcel lines and shipment transitions                                             | `shipments.update`, `shipments.update_status`, `shipments.ship`, `shipments.deliver`, `shipments.cancel`, `shipments.item.add`, `shipments.item.remove`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Create an order, reserve its stock and redeem its quoted coupon                          | `orders.create`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Warranty coverage, transfers, lifecycle and claims                                       | `warranties.create`, `warranties.update`, `warranties.void`, `warranties.expire`, `warranties.transfer`, `warranties.claim.create`, `warranties.claim.update`, `warranties.claim.approve`, `warranties.claim.deny`, `warranties.claim.complete`, `warranties.claim.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| Customer credit accounts, reservations, holds, applications and balances                 | `credit.account.create`, `credit.account.update`, `credit.account.adjust_limit`, `credit.account.suspend`, `credit.account.reactivate`, `credit.reservation.reserve`, `credit.reservation.release`, `credit.charge`, `credit.payment.apply`, `credit.hold.place`, `credit.hold.release`, `credit.application.submit`, `credit.application.review`, `credit.application.withdraw`, `credit.transaction.record`                                                                                                                                                                                                                                                                                                                                      |
| Inventory costing, layers, variances, adjustments and BOM rollups                        | `costs.item.set`, `costs.item.average`, `costs.layer.create`, `costs.variance.record`, `costs.adjustment.create`, `costs.adjustment.approve`, `costs.adjustment.apply`, `costs.adjustment.reject`, `costs.rollup.calculate`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| Store currencies and exchange rates                                                      | `currency.rate.set`, `currency.rate.set_many`, `currency.rate.delete`, `currency.settings.update`, `currency.settings.base`, `currency.settings.enable`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Tax settings and jurisdictions                                                           | `tax.jurisdiction.create`, `tax.rate.create`, `tax.exemption.create`, `tax.settings.update`, `tax.settings.enable`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Custom records and schemas                                                               | `custom_objects.type.create`, `custom_objects.type.update`, `custom_objects.type.delete`, `custom_objects.record.create`, `custom_objects.record.update`, `custom_objects.record.delete`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Print stations and jobs                                                                  | `print.station.revoke`, `print.job.enqueue`, `print.job.pick_up`, `print.job.complete`, `print.station.pair`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Promotion and coupon administration                                                      | `promotions.create`, `promotions.update`, `promotions.update_status`, `promotions.activate`, `promotions.deactivate`, `promotions.delete`, `promotions.condition.add`, `promotions.coupon.create`, `promotions.usage.record`, `promotions.cart.apply`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Manufacturing BOMs, work orders, tasks and materials                                     | `manufacturing.bom.create`, `manufacturing.bom.update`, `manufacturing.bom.component.add`, `manufacturing.bom.component.update`, `manufacturing.bom.component.remove`, `manufacturing.bom.activate`, `manufacturing.work_order.create`, `manufacturing.work_order.route`, `manufacturing.work_order.start`, `manufacturing.work_order.hold`, `manufacturing.work_order.resume`, `manufacturing.work_order.complete`, `manufacturing.work_order.cancel`, `manufacturing.work_order.task.add`, `manufacturing.work_order.task.update`, `manufacturing.work_order.task.remove`, `manufacturing.work_order.task.start`, `manufacturing.work_order.task.complete`, `manufacturing.work_order.material.add`, `manufacturing.work_order.material.consume` |
| Wishlist conversion                                                                      | `wishlists.convert`, `wishlists.convert_and_clear`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Manage warehouses, zones, storage locations, bins and stock movements                    | `warehouse.create`, `warehouse.update`, `warehouse.zone.create`, `warehouse.zone.update`, `warehouse.location.create`, `warehouse.location.update`, `warehouse.bin.create`, `warehouse.bin.update`, `warehouse.inventory.adjust`, `warehouse.inventory.move`, `warehouse.bin.adjust_level`, `warehouse.bin.move`                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Schedule and reconcile physical inventory counts                                         | `warehouse.count.create`, `warehouse.count.start`, `warehouse.count.record`, `warehouse.count.complete`, `warehouse.count.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Create, assign, start, cancel or complete a put-away task                                | `receiving.put_away.create`, `receiving.put_away.assign`, `receiving.put_away.start`, `receiving.put_away.complete`, `receiving.put_away.cancel`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Manage x402 intents, A2A credit lines, agent cards and purchase delivery                 | `x402.intent.cancel`, `a2a.credit_terms.create`, `a2a.credit_terms.charge`, `a2a.credit_terms.payment.record`, `agent_cards.update`, `agent_cards.suspend`, `agent_cards.reactivate`, `a2a.purchase.status.update`, `a2a.purchase.confirm_delivery`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |

Send plan prices and fees as decimal strings. A positive governed stock adjustment
also allocates newly available stock to eligible backorders within the transaction.
Bill approval uses the authenticated principal for three-way match overrides and
the maker/checker check. For receiving tools, the warehouse document is in
`result` and the kernel execution receipt is in `receipt`.

## A complete checkout on the strict profile

Strict mode exposes only governed writes, so the storefront journey itself is
governed. A strict endpoint whose policy and principal grant these commands can
run the whole customer journey — account, cart, pricing, checkout, capture,
fulfilment, return and refund — without any legacy write:

| MCP tool                             | Command                      | Delegates to                                                                                           |
| ------------------------------------ | ---------------------------- | ------------------------------------------------------------------------------------------------------ |
| `create_customer`                    | `customers.create`           | customer insert (normalised e-mail, uniqueness)                                                        |
| `create_cart`                        | `carts.create`               | cart create (currency, catalogue line guard)                                                           |
| `add_cart_item`                      | `carts.item.add`             | cart add-item (exact price, catalogue guard, reprice)                                                  |
| `set_cart_shipping_address`          | `carts.shipping_address.set` | cart shipping address                                                                                  |
| `set_cart_payment`                   | `carts.payment_method.set`   | cart payment method (token redacted on the receipt)                                                    |
| `apply_cart_discount`                | `carts.coupon.apply`         | coupon redemption rules (window, limits, conditions)                                                   |
| `calculate_cart_tax`                 | `carts.tax.calculate`        | tax engine + cart `set_tax`                                                                            |
| `complete_checkout`                  | `checkout.commit`            | checkout (see above)                                                                                   |
| `create_payment`                     | `payments.create`            | payment create                                                                                         |
| `complete_payment`                   | `payments.complete`          | payment capture (state machine, order capture capacity)                                                |
| `update_order_status`                | `orders.transition`          | order state machine                                                                                    |
| `create_shipment`                    | `shipments.create`           | shipment create (order must exist and not be cancelled/refunded)                                       |
| `ship_order`                         | `orders.ship`                | line-aware shipment                                                                                    |
| `create_return`                      | `returns.create`             | return request (returnable quantities)                                                                 |
| `add_return_tracking`                | `returns.tracking.add`       | return update to `in_transit`                                                                          |
| `approve_return` … `complete_return` | `returns.transition`         | return state machine                                                                                   |
| `create_refund`                      | `payments.create_refund`     | refund create                                                                                          |
| `complete_refund`                    | `payments.complete_refund`   | verified refund completion, capture-capacity recheck, payment/order balances and configured GL posting |

Each storefront command runs the same repository function the ungoverned API
uses, on the kernel's transaction and inside a savepoint: a business refusal
(missing cart, invalid coupon, unreturnable quantity, illegal capture) becomes
a durable rejection receipt with a stable code (`commerce.cart_not_found`,
`commerce.validation_failed`, `commerce.return.exceeds_shipped`, …), a
preview rolls the savepoint back only after the step proved it would apply,
and an apply commits the mutation, its `*.v1` command-context fact and the
sealed receipt together. Both backends take that decision in one place
(`kernel::plans::storefront::seal_decision`). `carts.tax.calculate` prices the
tax before taking the cart lock and refuses (`commerce.conflict`, retry after
conflict) if the cart's tax basis changed before the write.

`payments.complete_refund` records settlement of an existing refund; it does
not call a payment provider or verify a remote refund. Operators must verify
settlement before granting or invoking this capability. Completion rechecks
the payment's remaining captured amount and currency under the write lock.
The refund, payment/order projection, configured GL posting, event, receipt
and audit entry commit together. Replaying the same command returns its
original receipt; a different command cannot complete the same refund again.

The example strict checkout policy grants coupon redemption. Operators can delegate promotion management separately with `promotions.create`, `promotions.activate` and `promotions.coupon.create`. Redemption checks the promotion and coupon usage rules inside the cart or order transaction.

Once kernel configuration is present (strict or `--kernel-allow-legacy-writes`
with a policy), these tools always run as kernel commands, so an existing
policy must grant the new capabilities for them to keep working. Without any
kernel configuration (the ephemeral HTTP sandbox, or legacy writes with no
policy) the storefront tools keep their previous legacy handlers; the commands
that were already governed still refuse apply without a kernel.

## Exact money

Agent-facing JSON uses `MoneyWire`:

```json
{ "amount": "9007199254740993.25", "currency": "USD" }
```

The amount is a base-10 string, never a JSON number. Conversion to `Money`
parses directly into `Decimal` and rejects significant fractional precision
beyond the currency's minor units. Payment and refund repository boundaries
enforce the same scale rule for both SQLite and PostgreSQL.

Existing JavaScript/Python numeric APIs remain available for compatibility,
but new agent protocols should use `payments.createExact` /
`payments.createRefundExact` in Node.js and `payments.create_exact` /
`payments.create_refund_exact` in Python. Payment and refund results expose
`amountExact` / `amount_exact` alongside the legacy numeric field. Numeric
bindings should be deprecated in a major-version migration rather than changed
silently. MCP payment/refund tools accept decimal strings and prefer these
exact methods while retaining a legacy-number compatibility path.

## Transactional facts

The `kernel_outbox` table holds durable events. Payment and refund creation,
inventory reservation lifecycle changes, order transitions, return lifecycle
changes, and ledger posting now insert versioned events in the same transaction
as their domain mutation on both SQLite and PostgreSQL. If either write fails,
neither commits. Money and quantity fields in event payloads are decimal
strings.

Return transitions are checked under a database transaction. SQLite takes an
immediate write transaction and PostgreSQL locks the return row; both enforce
the same state machine and optimistic version check before writing the return
and its event. Invalid or stale transitions therefore produce neither a state
change nor an outbox fact.

Consumers read unpublished rows in `(created_at, id)` order, deliver them at
least once, then set `published_at`. Delivery handlers must deduplicate by event
ID. Failures increment `attempts` and record `last_error`.

Production consumers should use `claim_pending` / `claim_pending_async` rather
than the compatibility `pending` reader. Claims atomically lease due events to a
named worker; PostgreSQL uses row locks with `SKIP LOCKED` so replicas can
compete safely. Each claim generates a fresh opaque token in `lease_owner`,
including the worker label and a random nonce. Pass that returned token to
`mark_published_by` / `record_failure_by` (or their async equivalents), rather
than passing the worker label. Acknowledgement and failure require the current
token and an unexpired lease. An old attempt cannot settle a reclaimed event,
even when both attempts use the same worker label. The CLI outbox pump carries
this token with each claimed row, including across awaited appends.

**Consumer upgrade:** code that previously settled with the configured worker
name must instead retain `event.lease_owner` from the claim response. Passing
only the worker name now returns `false`. No database migration is needed.
Upgrade and restart all consumers together; older binaries do not enforce the
new expiry rules. The legacy unleased `mark_published` and `record_failure`
methods reject leased, retry-scheduled, dead-lettered, already-published, or
missing rows with `OptimisticLockFailure`.

Failed deliveries clear the lease and set `next_attempt_at`;
once the configured attempt limit is reached, `dead_lettered_at` removes the
event from normal delivery without deleting its audit history.
Operators can inspect dead letters, explicitly redrive them with optional
attempt reset, and export `delivery_health` counters for ready, leased, delayed,
dead-lettered, and published events.

Leases fence database settlement, not external effects. Delivery remains at
least once: a worker can complete an external request and lose its lease before
acknowledging it. Consumers must still deduplicate downstream by event ID.

The CLI VES pump publishes only `tier = recorded`. Its explicit mappings include
`shipment.status_changed`, `shipments.created.v1`, `shipments.updated.v1`,
`shipments.item_added.v1`, `shipments.item_removed.v1`, `shipments.event_added.v1`,
and `promotion.condition_added`, preserving these names and payload schemas on
the wire. A version suffix alone does not imply governance; the stored tier is
authoritative. Unknown names remain parked for operator inspection.

Signed timestamps are byte-sensitive. Stored outbox events expose `createdAtRaw`
for signing, REST transmission, and encrypted-payload AAD; `createdAt` remains a
JavaScript `Date` for display compatibility. Do not normalize or round the raw
timestamp when relaying a signed event. The native contract test builds a fresh
Rust store, signs its real facts under the default hybrid profile, reopens the
store to exercise replay, and verifies signatures after REST JSON serialization:

```bash
node --test cli/test/integration/native-outbox-pump.test.js
```

This test requires Cargo, installed CLI dependencies, and a native binding with
hybrid signing support. It fails when prerequisites are missing and is included
in CLI CI coverage. Its HTTP boundary is intercepted locally; it does not prove
external sequencer acceptance, gRPC interoperability, or application of replicated
facts to another store's business records.

gRPC unary and streaming pushes enforce the same configured signature/encryption
profile before sending a batch. Streaming preserves the envelope's signature
bundle, payload hashes, encrypted payload, and recipient material. Outgoing
protobuf timestamps accept RFC3339 strings, `Date` values, and integer epoch
milliseconds, preserve up to nine fractional digits, and reject invalid calendar
values and out-of-range instants. A malformed event prevents the entire batch
from being written.

These checks do not make gRPC a lossless transport for signed timestamp text:
the current protobuf `Timestamp` stores only seconds and nanoseconds, not the
original offset or fractional spelling, and the receive path still converts it
to a `Date`. Arbitrary signed RFC3339 envelopes therefore still require a
coordinated client/server protocol change and live acceptance tests. Use the
REST path for the exact-text contract verified above. Local protobuf boundary
coverage lives in `cli/test/unit/grpc-envelope.test.js`; it verifies transport
fields and profile refusal, not cryptographic authenticity or server acceptance.

Hybrid and strict profiles require at least one recipient wrap for encrypted
events, with the required material on every wrap. Empty lists or scheme labels
alone are insufficient. gRPC's supported `payload_kind` and `payload_encrypted`
aliases undergo the same checks as their camelCase equivalents. Required
signature/key material must be nonempty text or bytes, not arbitrary objects or
booleans; cryptographic validity is checked separately by the verifier.

gRPC rejects events whose supplied tenant or store differs from its configured
destination, before sending any part of the batch. It retains the event's
original source agent and protocol version while the batch sender remains the
configured agent. Strict-profile envelopes do not acquire a synthetic Ed25519
signature during serialization, and the legacy `signature` alias cannot bypass
the strict profile's prohibition on Ed25519 material.

The `kernel_receipts` table reserves durable idempotency and receipt storage for
envelope-aware executors. Receipts are stored under both `command_id` and
`idempotency_key`. The key is bound to a SHA-256 hash of the semantic request;
the invocation ID, issue time, and preview/apply mode are excluded. A genuine
retry can therefore use a new invocation ID, and an authorized apply can
atomically promote its stored preview. Changes to command type, principal,
mandate, commitment, authority evidence (including its signature and validity
window), deadline, or payload produce `kernel.idempotency_conflict`. SQLite and PostgreSQL call the
same RFC 8785 canonical hashing implementation for this contract.

`SqliteDatabase::kernel_executor(policy)` now executes checkout commit, payment
creation, refund creation, inventory reservation, reservation
confirmation/release, order transitions, full or partial shipment, return
transitions, journal posting, and x402 settlement;
PostgreSQL exposes the corresponding asynchronous methods. Preview mode validates
current domain state and persists a non-mutating receipt. For a refund this
includes the payment's refundable status, currency precision, captured balance,
and all in-flight refund reservations. For inventory it includes effective
availability after expired holds, reservation state, and the current
inventory-balance version.

The governed inventory commands are `inventory.reserve`,
`inventory.reservation.confirm`, and `inventory.reservation.release`.

`products.create` atomically creates a draft product and all supplied variants
from one authorized intent. Variant prices, compare-at prices, and costs remain
exact decimals; slug and SKU uniqueness are checked under the database write
lock. PostgreSQL additionally takes deterministic advisory locks for the slug
and sorted SKU set, so concurrent commands with different retry keys converge
on one product and durable conflict receipts instead of leaking a raw unique
constraint failure. Preview performs the same semantic checks without creating
a catalog row, while apply commits the product, variants,
`products.created.v1` fact, and sealed receipt together.

`inventory.item.create` atomically creates the SKU master, its location balance,
an initial `receipt` inventory transaction when stock is positive, the
`inventory.item.created.v1` outbox fact, and the sealed command receipt. All
quantities are decimal strings at agent boundaries and unbounded `NUMERIC` in
PostgreSQL, preserving fractional and large quantities without float coercion.
Distinct command keys racing for the same SKU converge on one success and
durable, auditable conflict receipts.

Apply mode commits the payment, refund, reservation mutation, its causally
enriched outbox event, and the success receipt in one database transaction.
Reservation receipts expose the balance version before and after the command,
and honor `expected_version` with `after_conflict` retry guidance. Confirmation
may cover the full reservation or an exact decimal quantity. A partial
confirmation creates a confirmed split and keeps the unfulfilled remainder open;
the receipt identifies the confirmed split. Confirmation does not change the
allocated balance, while release restores availability and increments its
version. Replaying a completed lifecycle command produces neither a second split
nor a duplicate fact.

`orders.transition` applies the non-shipment order state machine under an order-version
check. It supports confirmation, processing, delivery, refund, and cancellation;
cancellation releases linked inventory reservations and backorders in the same
transaction. Shipment targets are rejected with
`commerce.shipment_command_required` because fulfillment needs the separate
line-aware `orders.ship` contract. A command that declares a `payment_status` is
rejected with `commerce.payment_status_derived`: an order's payment status is
derived from its payments and refunds, never declared. Transition receipts identify the order
version before and after the mutation, and the committed `orders.updated.v1`
fact carries the authenticated command context.

`orders.ship` accepts either all remaining units or explicit positive quantities
per order line. Preview resolves the resulting `partially_shipped` or `shipped`
state and validates line ownership, remaining quantities, reservation expiry,
policy, and order version without mutation. Apply confirms the exact inventory
reservation portions, increments line shipment quantities, records tracking,
updates the order, and commits every inventory and order fact plus one receipt
atomically. When the shipment completes the order, the order's open shipment
records (`pending`, `processing`, `ready_to_ship`) move to `shipped` in the same
transaction, adopting the command's tracking number when they have none, each
with a `shipment.status_changed` fact. Every caused fact is listed in the receipt
and inherits the command's principal, correlation, and causation context.

`orders.ship_reserved` is the opt-in stock-consuming counterpart, with its own
policy capability. It uses `ShipOrderCommand` and requires `expected_version`
and a paid order in `processing` or `partially_shipped`. `lines` names the
**additional units** to ship now; omitting lines (or passing an empty list) ships
the remaining quantities. The command refuses quantities above the unshipped
remainder. The order remains `partially_shipped` until all its units have shipped.

For example, after shipping one unit of a three-unit line, a second command with
`lines: [{ order_item_id: "<line-id>", quantity: 1 }]` ships one more unit. Give
that dispatch its own idempotency key and the current order version. Retrying
an earlier dispatch with its original key recovers its historical receipt and
does not ship another unit.

Open, line-bound reservations must exactly cover **remaining** tracked order-line
quantities and be backed by nonnegative inventory balances. Lines sharing a SKU
cannot borrow each other's holds. Partial consumption reduces a hold's quantity;
consuming its remainder marks it fulfilled. Entirely unkeyed legacy holds remain
supported only for a wholly unshipped order shipped in full. Mixed keyed and
unkeyed holds require operator reconciliation.

When units have already shipped, their line IDs, SKUs, ordered quantities and
shipped quantities must match the latest succeeded `orders.ship_reserved`
receipt for that order. A missing or mismatched receipt refuses the command with
`commerce.shipment_stock_provenance_missing`; legacy confirmation-only shipments
cannot be silently treated as consumed stock. Retain those receipts while an
order still needs dispatches.

Preview validates coverage and provenance without changing stock. Apply deducts
only the approved units from on-hand and allocated stock together, writes
shipment inventory transactions and `inventory.reservation_fulfilled.v1` facts,
and updates the order and receipt in the same transaction. Inventory facts link
to their dispatch by exact event ID, so later dispatches cannot relink older
facts. Available stock is preserved; remaining holds and other orders' holds
stay allocated. Untracked SKUs have no inventory to consume.

Existing `orders.ship` retains its confirmation-only behavior. Node hosts can
require `orders.ship_reserved.v1` in `kernelFeatures()` for initial full shipping
and **`orders.ship_reserved.partial.v1`** for partial or subsequent dispatches.
Older binaries must not silently substitute legacy shipping. The native merchant
HTTP adapter can reconcile successive operator-approved partial dispatches;
see [native dispatch recording](durable-merchant.md#optional-native-dispatch-recording)
for journal recovery and cumulative progress responses.

`returns.transition` applies the return state machine under the same governed
boundary. Preview reports the current return and predicted version; apply locks
the return, checks `expected_version`, commits `returns.updated.v1` with exact
string refund amounts, and stores the success receipt atomically. Missing,
stale, and invalid transitions become durable non-mutating rejection receipts.

`ledger.post` verifies authority and policy before atomically posting a balanced
draft journal entry, updating exact-decimal account balances, and recording its
receipt and causal event. Direct repository posting remains a trusted internal
primitive; autonomous callers should use the kernel executor.

Every persisted outcome is also appended to `kernel_receipt_audit_log`. Each
entry commits to the prior hash, semantic request hash, and RFC 8785-canonical
receipt using SHA-256. `verify_audit_chain` (or PostgreSQL's async equivalent)
recomputes the chain and identifies the first altered entry. PostgreSQL takes a
transaction-scoped chain lock so concurrent commands cannot create forks.

`audit_checkpoint` exports a portable, RFC 8785-canonical checkpoint containing
the entry count, chain head, generation time, and its own SHA-256 digest. Publish
that JSON outside the commerce database—such as to an append-only transparency
log, immutable object store, ledger, or notarization service. Later,
`verify_audit_checkpoint` proves the retained checkpoint still names the exact
historical chain head at the checkpoint's declared entry sequence, even after
newer receipts have been appended. A valid hash copied from another position in
the chain is rejected, as is altering either the checkpoint or any earlier
local receipt.

`x402.settle` accepts only sequenced intents and atomically binds the confirmed
transaction hash and block number to the intent, causal event, receipt, and
audit chain. Retries return the original anchored settlement receipt.

`checkout.commit` accepts an optional `payload.stock_policy`:

```json
{ "cart_id": "<cart UUID>", "stock_policy": "reject_if_insufficient" }
```

For tracked inventory SKUs, `reject_if_insufficient` requires enough stock for
the entire checkout inside the database transaction. Preview checks the combined
demand of repeated SKU lines. Omit the field, or specify `allow_backorder`, to
retain historical backorder behavior. Untracked SKUs remain non-inventory lines.
This source-tree addition requires rebuilt native bindings; do not rely on older
binaries to enforce new payload fields. Rust `CommitCheckout` literals now need
`stock_policy: None` for the legacy behavior.

Strict shortage rejections carry `commerce.inventory.insufficient_available`. Retrying the
same command returns its original receipt; changing stock policy under the same
idempotency key is a conflict, not permission to retry with weaker constraints.
Run the SQLite checkout regressions with:

```bash
cargo test -p stateset-db --test sqlite_kernel_outbox kernel_checkout
```

`checkout.commit` runs customer resolution, order and line creation, inventory
reservation/backorder decisions, order confirmation, cart completion, causal
event emission, and receipt sealing in one transaction on both databases. Its
preview validates cart readiness, exact money, addresses, and stock without
allocating an order number or writing domain state. The command deliberately
leaves payment pending; only a separate governed payment
or settlement fact may mark commerce paid.

`subscriptions.charge` is a governed collection request. It locks an eligible
scheduled or retryable billing cycle, verifies the subscription is active or
past due, validates the exact positive cycle amount, creates one pending
payment, links the cycle in `processing`, and commits
`subscriptions.charge_requested.v1` plus its receipt atomically. It never
reports an external processor success; payment outcome handling is separate.

The governed A2A custody lifecycle is `a2a.escrow.create`,
`a2a.escrow.fund`, `a2a.escrow.dispute`, `a2a.escrow.refund`, and
`a2a.escrow.release`. Creation
accepts an exact decimal amount, explicit expiry, participants, network, asset,
and release conditions. Funding is allowed once from `created`, refund is
allowed only from refundable states. Dispute atomically freezes funded value
and records the reason, category, time, and authenticated principal in the
escrow metadata and event. Every transition is serialized under a database
lock. Preview receipts project state without changing custody;
apply commits the state, versioned event, and sealed receipt atomically.

Formal resolution uses `a2a.dispute.file`,
`a2a.dispute.evidence.submit`, and `a2a.dispute.resolve`. Filing binds the case
to the command tenant and store, derives the respondent from the escrow, proves
that the authenticated principal or delegator controls the claimant address,
and freezes custody in the same transaction. Evidence is immutable,
content-addressed with SHA-256, size bounded, and accepted only from a bound
participant before the evidence deadline. Resolution requires resolver policy
authority and atomically updates both case and escrow. Full refund and seller
release derive their allocations; split resolution requires explicit,
non-negative exact-decimal buyer and seller amounts whose sum equals escrow
value. Escalation leaves funds frozen. Every outcome is receipt-sealed and
emits causally linked dispute and custody events.

`a2a.escrow.release` additionally evaluates the embedded escrow state under a database lock.
Only funded or active, unexpired escrows may release, and every stored
seller-fulfilled quote, buyer confirmation, elapsed time lock, milestone, or
explicit custom condition must pass. Apply commits the released state,
`a2a.escrow_released.v1` settlement instruction, and sealed receipt together;
unmet or expired conditions become durable non-mutating rejections.

The MCP A2A runtime and native executor use the same SQLite file. Its richer
quote and agent-card projections have distinct table names, while
`a2a_escrows` is intentionally shared. Consequently an escrow created or funded
through an A2A tool is the same aggregate released by the governed command—no
shadow-store synchronization or dual-write window exists. The HTTP server's
ephemeral mode uses a private temporary SQLite file rather than two unrelated
literal `:memory:` connections, preserving this invariant without making the
demo store durable.

When a trusted `kernel` configuration is supplied to the Node toolkit or MCP
server, strict exposure is the default: read tools remain discoverable, but a
mutation is advertised and executable only when it maps to a typed command in
the governed catalog. The plan executor and mutation replay tool both require write permission.
Every nested live write uses the same command executor and policy. A live replay
of a governed mutation verifies the successful receipt against the store with
the original idempotency key. A missing receipt or a mismatch refuses replay.
Mutation classification is fail closed: `write`,
`delete`, `admin`, missing, and any future permission class are mutating; only
an explicit `read` permission bypasses the command boundary. This closes direct
calls, plans, rollback execution, and MCP transport over the same boundary.
`kernel.strict=false` is an explicit legacy-migration escape hatch; it should
not be enabled for autonomous agents.

[`kernel/mutation-boundary.json`](../../kernel/mutation-boundary.json) is a
generated classification of the complete MCP registry. It records every tool,
permission, governed command mapping or blocked disposition, aggregate counts,
and a SHA-256 digest. The kernel CI and release-hygiene gates derive the report
again from the live registry and fail if it changes. A newly added mutation can
therefore never silently become available to a strict autonomous endpoint.

SQLite serializes writers with an immediate transaction. PostgreSQL uses a
transaction-scoped advisory lock per idempotency key, plus a row lock on the
payment during refund validation. Concurrent refunds therefore cannot reserve
more than the captured balance, while concurrent inventory commands serialize
on the balance row and cannot oversell stock. Policy denials, missing entities,
invalid money or quantities, over-refunds, insufficient stock, and version
conflicts are durable rejection receipts and never create a domain row or event.

## Provider and host commands

Strict MCP endpoints keep their local policies, replay history and agent checkpoints under `.stateset/stores/<database-filename>/` beside each SQLite file. Each `:memory:` endpoint gets its own private temporary directory, removed when the server closes. A configured `policyStorePath` continues to select the entire state directory explicitly.

When upgrading a default store, the server continues enforcing policies from the former `.stateset/policies/` directory as a read-only baseline. For `:memory:`, this is the legacy policy directory in the working directory. Newly registered policies belong to the individual store. A scoped policy attempting to replace an inherited ID is rejected. Legacy replay and checkpoint files stay in their original directory because they lack a reliable originating store. An operator can inspect those files there or set `policyStorePath` to the old root to keep an intentionally shared deployment.

The registry identifies commands that send a payment, write a file, or invoke a provider with `execution: "host_effect"`. Each has its own capability, for example `host.backup_database`. The operator grants that capability to a principal and configures the required file roots, wallet or provider. For CLI, HTTP MCP and the self-hosted server, pass `--kernel-host-effects ./host-effects.json` or set `STATESET_KERNEL_HOST_EFFECTS`. Relative file roots in that file resolve beside the configuration file.

A host command binds the principal, tenant, store, operation, argument digest and adapter configuration to its receipt. Preview checks authority without invoking the adapter. On apply, the kernel records a pending claim before the first invocation. Only the holder of that claim can submit completion evidence. A confirmed result, its event and its audit entry commit together. A lost acknowledgement leaves a recoverable outstanding or uncertain operation.

For an apply call, send a stable key in MCP request metadata `_meta["stateset.com/idempotency-key"]` or use the SDK execution option `idempotencyKey`. Reuse the same key after a timeout. A retry can retrieve the existing receipt without invoking the provider again. For private operations the replay log retains hashes and receipt references. Supply `originalParams` when replaying such an event.

With independent provider evidence, an operator can call `reconcileKernelHostEffect(command, policy)` with the `kernel.host_effect.reconcile` capability and a human or system principal scoped to the original tenant and store. Include `original_idempotency_key`, `expected_receipt_id` and evidence with a definite outcome, result digest and public summary. This records both the resolved original receipt and the operator's reconciliation receipt.

The self-hosted server mounts the same governed tool dispatcher at `/mcp`. Its operator HTTP routes enforce their own role, maintenance and spend controls. See [the server guide](icommerce-server.md) and the [host capability catalog](../../kernel/host-effects.json).

## Further adoption work

1. Add transactional outbox events to remaining lower-risk mutation paths, prioritizing subscriptions and finance automation.
2. Expand multi-process crash-recovery and policy-version compatibility suites beyond the release-gated command catalog.
3. Extend durable budget binding beyond payment and refund commands. Long-lived reservations also need explicit release, settlement and period-rollover semantics.

## Run a signed backup provider on localhost

This example uses a dedicated SQLite store, a loopback HTTPS receiver and a real checksum-verified database backup. From a checkout with the matching CLI and embedded binding installed, use Bash, OpenSSL and Node.js 22.18 or later. The receiver creates `policy.json`, `principal.json` and `host-effects.json` in the private demo directory. It grants `host.backup_database` to `agent:backup` for `tenant:demo` and `store:demo`, routes `backup_database` to the `archive` provider, and limits its output to `backups/`. [Runnable provider and exact generated configuration](../../cli/examples/kernel-backup-provider.mjs)

```bash
umask 077
export BACKUP_DEMO="$(mktemp -d)"
openssl genpkey -algorithm ED25519 -out "$BACKUP_DEMO/provider.key"
openssl rand -hex 32 > "$BACKUP_DEMO/provider.token"
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj '/CN=localhost' \
  -addext 'subjectAltName=IP:127.0.0.1' \
  -keyout "$BACKUP_DEMO/tls.key" -out "$BACKUP_DEMO/tls.crt"
node cli/examples/kernel-backup-provider.mjs "$BACKUP_DEMO" &
export ARCHIVE_PROVIDER_TOKEN="$(cat "$BACKUP_DEMO/provider.token")"
export NODE_EXTRA_CA_CERTS="$BACKUP_DEMO/tls.crt"
```

Once the receiver prints its listening address, run the normal stdio MCP server from the same shell. For an MCP client that launches the server, pass the same arguments and environment to its child process. Omit `--apply` for preview. Add it for the backup.

```bash
node cli/bin/stateset-mcp.js --db "$BACKUP_DEMO/store.db" --domains maintenance \
  --kernel-policy "$BACKUP_DEMO/policy.json" --kernel-principal "$BACKUP_DEMO/principal.json" \
  --kernel-store-id store:demo --kernel-host-effects "$BACKUP_DEMO/host-effects.json" --apply
```

Send these `tools/call` parameters from the initialized MCP client.

```json
{
  "name": "backup_database",
  "arguments": { "backupPath": "snapshot.db" },
  "_meta": { "stateset.com/idempotency-key": "backup-demo-001" }
}
```

Preview returns the authorized operation. Apply writes `backups/snapshot.db` and its manifest. The receiver requires a fresh destination and checks the manifest's source database, byte count and SHA-256 against the backup on disk before signing. The kernel verifies the receiver's Ed25519 signature and the request and result digests before returning a successful receipt. Its `reference` matches the SHA-256 checksum from `sha256sum "$BACKUP_DEMO/backups/snapshot.db"`. Repeat the same call and key to retrieve the sealed receipt. If the result is pending or uncertain, preserve that key and reconcile against the provider's dispatch record and backup manifest.

Catalog coverage measures which commands the kernel can govern. Each external integration still needs a configured operation, credentials, a matching scope and verifiable outcome evidence. The current host protocol rejects monetary limits, resource commitments and other policy predicates for which the driver cannot supply a native binding. [Provider contracts and adapters](kernel-host-effects.md)
