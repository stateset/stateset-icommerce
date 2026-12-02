# Split Payments

Split payments distribute an authorized amount across recipients and an optional
platform fee. This experimental JavaScript API stores monetary values as exact
strings and computes allocations with integer base units. Enable `--apply` to
create or execute a split through MCP; preview remains the default.

## Create and execute

```javascript
const created = await toolkit.executeTool('a2a_create_split_payment', {
    senderAddress: '0xBuyer',
    totalAmount: '100.000001',
    asset: 'USDC',
    network: 'base',
    splitType: 'percentage',
    platformFeePercent: '2.5',
    platformFeeAddress: '0xPlatform',
    recipients: [
        { address: '0xSeller', percent: '85' },
        { address: '0xPartner', percent: '15' }
    ]
});
```

Use the returned split ID with `a2a_execute_split_payment`. Creation and execution
are separate writes. The sender must be authorized by the configured payment
runtime; creating a split does not authorize a wallet debit.

For fixed allocations, set `splitType: 'fixed'` and use `amount` in each recipient
instead of `percent`. Fixed allocations must sum exactly to the total after the
platform fee, including the smallest asset unit. A nonzero fee requires its
recipient address. MCP accepts 2–20 recipients.

## Exact allocation contract

Amounts, percentages and base-unit values in split results are strings. Send
strings for exact inputs; compatible numeric inputs cannot recover precision
already lost by the caller. The split store supports base-unit values beyond
both JavaScript's safe-integer range and SQLite's signed 64-bit integer range.
Payment adapters must support the same range before execution can complete.
Direct A2A payments also use exact storage. Requests, quotes, escrow and other
legacy paths retain numeric limits; see [overview](overview.md).

Asset precision is pinned when the split is created: 6 places for USDC, USDT,
ssUSD and WSSUSD; 8 for BTC and ZEC; 18 for ETH and DAI. Unknown asset precision
and amounts smaller than one base unit are rejected. Network and asset are
stored with the split; token deployment verification remains the operator's
payment-adapter responsibility.

The platform fee is calculated exactly and rounded half up once to a base unit.
Recipient percentages must sum to exactly 100. Allocation first floors each
exact share, then awards the remaining base units in descending order of
fractional remainder. Ties use input order. No recipient becomes negative;
recipient payouts plus the platform fee always equal the authorized total.
Zero allocations are recorded as complete without invoking a payment adapter.

## Persistence and migration

Creation commits the parent and all recipients in one SQLite transaction.
Custom stores must implement `createSplitPaymentWithRecipients(split, recipients)`
with the same atomic guarantee. Execution requires
`claimSplitPayment(id)`, which checks conservation and atomically changes
`pending` to `processing`. Claimed allocations cannot be edited through the store.

Opening a legacy split database transactionally widens monetary columns to TEXT.
Original rows and detected issues are retained in
`a2a_money_migration_evidence`; its rows cannot be updated or deleted through
ordinary SQL. Original base units determine the migrated decimal projection.
Disagreements, ambiguous integer precision, unsupported assets or incomplete
allocations set `money_status` to `reconciliation_required` and block payout.
The migration never invents missing precision. Restore a backup if rolling back
to an older CLI that assumes numeric split fields.

## Recovery

Concurrent execution and repeat execution after a restart are refused once a
split leaves `pending`. Every payment callback receives a sixth argument with
a stable `idempotencyKey` for the recipient. Runtime and MCP adapters pass it to
the payment service. Callbacks must return a payment ID and an explicit
`status: 'completed'` to acknowledge completion. A returned payment can also be
nested under `payment`. Pending submissions remain `processing`; exceptions,
missing results and ambiguous outcomes remain unresolved. Confirmed failure of
some transfers leaves `partial`; failure of every transfer leaves `failed`.

Operators can call `A2AStore.reconcileSplitPayment(id)` to rebuild recipient and
parent outcomes from existing local payment records. It checks the stable
recipient keys, sender, recipient, asset, network and exact allocation in one
transaction. This also handles a crash after payment completion but before the
recipient row was updated. It never sends a transfer, and missing payment
records remain unresolved. A custom adapter's acknowledged completion remains
that adapter's evidence.

This local reconciliation does not query a provider or turn an unknown payment
into a confirmed payment. Authoritative provider reconciliation, automatic
recovery, verified reversal and the unified operator workflow remain required
for the broader durable-lifecycle milestone.

## MCP tools

| Tool | Description |
|------|-------------|
| `a2a_create_split_payment` | Atomically create a complete allocation |
| `a2a_get_split_payment` | Inspect amounts, recipients and money status |
| `a2a_list_split_payments` | Filter by sender and status |
| `a2a_execute_split_payment` | Claim and disburse a pending split |
