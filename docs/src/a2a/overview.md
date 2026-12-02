# A2A Protocol Overview

The Agent-to-Agent (A2A) Commerce Protocol enables autonomous economic transactions between AI agents. It provides the primitives for agents to discover each other, negotiate terms, exchange value, and resolve disputes — all without human intervention.

## JavaScript money contracts

Direct payments, splits, payment requests and market quotes store decimal amounts
and integer base units as TEXT.
Send exact strings, such as `"1.000000000000000001"` ETH; direct payment results
return `amount: "1.000000000000000001"`,
`amountSmallest: "1000000000000000001"` and `assetDecimals: 18`.
Amounts beyond JavaScript's safe-integer and SQLite's signed-integer ranges
round-trip through these stores. Unknown asset precision, fractional base units
and contradictory unit/decimal pairs are refused. Network and symbol are pinned;
token deployment identity remains the operator adapter's responsibility.

Payment balance summaries use exact strings. Scalar totals are `null` when more
than one asset/network is present; use the per-network buckets or a filter.
No floating-point SQLite `SUM` is used for direct payments.

Negotiation strategies return decimal strings, distinguish quote item base units
from human-readable prices, and round to the quoted asset's precision using
half-to-even rounding. Marketplace ranking compares exact rational scores;
the displayed numeric score is approximate and does not determine the award.

Other JavaScript A2A paths, including subscriptions, escrow, request line-item
metadata, SLA penalties and the native x402 intent adapter, still have numeric boundaries.
Direct chain adapters also have their own network and token limits. These
boundaries are separate from the native Rust decimal engine.

## Direct payment retries and migration

`a2a_pay` accepts a stable `idempotencyKey`. The SQLite store atomically binds it
to sender, recipient, amount, asset, network, memo and reference fields. An equal
retry returns the original payment; changing the request is refused. Keep the
same key across client and process retries. Integration wrappers forward every
retry to this durable validation instead of returning a process-local cached
response. Custom stores must implement the same `createPayment` contract and
return the persisted record.

External execution requires an atomic `claimPayment(id)`. The claim survives
process death. A lost response leaves `unknown`; an interrupted claim can remain
`processing`. Neither status is automatically resent. Sequencer intent IDs are
stored before remote submission. Inspection exposes the intent ID, money status,
settlement error and `reconciliationRequired`. A local `pending` record does not
prove settlement. The full provider lookup/recovery workflow remains incomplete.
An operator-configured `paymentAuthority` now binds direct transfers to the same
durable token budgets used by the Node purchase runtime. Legacy runtime `budget`
options remain in-memory advisory limits; they do not coordinate multiple
processes. See [shared durable budgets](../durable-purchases.md#shared-durable-budgets-for-purchases-and-a2a).

Direct payment and split calls on governed MCP endpoints use their own store and authority, including for
nested plans and replay. A runtime registered elsewhere in the process with the
same wallet cannot replace that authority. This is an opt-in JavaScript payment
boundary; it does not add A2A payment commands to the native strict kernel catalog.
Subscription billing on these endpoints refuses execution until its durable
payment adapter is implemented; legacy billing counters alone are not settlement.

Opening a legacy payment database rebuilds its monetary columns transactionally.
Original rows and issues are retained in immutable
`a2a_money_migration_evidence`. Conflicting decimal/base-unit values, unsafe
legacy integer precision and unknown asset precision are marked
`reconciliation_required`. They cannot be claimed or included in balance totals.
Migration does not invent lost precision. Older CLIs expecting numeric payment
fields require a pre-migration backup.

## Request and quote settlement

`payRequest(id)` and `acceptQuote(id)` use durable payment identities in both the
direct service and the settlement runtime. A local attempt changes a request to
`processing` or a quote to `payment_pending`. Only a completed payment with
settlement evidence changes the request to `paid` or the quote to `accepted`.
Fulfillment requires that bound, completed payment. Failed quote payments use
`payment_failed`; unknown outcomes remain pending reconciliation.

Partial payments require an explicit stable `idempotencyKey`. Reuse it for a
retry, and use a new key for a separate contribution. Pending and unknown attempts
reserve part of the request total, so concurrent processes cannot overpay it.
The document's parties, asset, network, amount and terms are bound before dispatch.
Attached economic terms and terminal payment outcomes cannot be changed.

Payment creation, document binding, shared budget reservation and receipts commit
together. Completion projects the confirmed amount and captures the configured
budget in one transaction. Callback notifications enter the durable notification
queue in that same transaction; a notification worker must run to deliver them.
Transport delivery can retry, so webhook receivers must deduplicate by notification ID.
Custom store adapters must provide these atomic document-payment guarantees;
an application-level counter increment is insufficient.

Legacy request and quote migration preserves original rows and paid counters.
Unverified payment links, historical paid/accepted states, lost precision and
contradictory amounts are flagged `reconciliation_required` and cannot execute.
Inspection exposes the original units and the reconciliation flag; it does not
invent a confirmed balance. A complete operator reconciliation API for these
legacy documents remains to be implemented.

## Why A2A?

Traditional commerce APIs assume one party is a human. A2A assumes both parties are AI agents:

| Human Commerce | Agent-to-Agent Commerce |
|---------------|------------------------|
| Browse a website | Discover capabilities via Agent Cards |
| Request a quote by email | Structured RFQ with max 5 negotiation rounds |
| Wire transfer or credit card | Cryptographically signed payment intents (x402) |
| Escrow via legal contract | Programmatic escrow with coded release conditions |
| Leave a review | Multi-dimensional reputation scoring |
| File a complaint | Structured dispute with evidence hashing |

## Protocol Components

```
┌─────────────────────────────────────────────────────┐
│                   A2A Protocol                        │
│                                                       │
│  ┌──────────┐  ┌──────────┐  ┌──────────┐          │
│  │ Discovery │  │ Quotes & │  │ Payment  │          │
│  │ (Agent   │  │ Negoti-  │  │ (Direct, │          │
│  │  Cards)  │  │  ation   │  │  Escrow, │          │
│  │          │  │          │  │  Splits)  │          │
│  └──────────┘  └──────────┘  └──────────┘          │
│                                                       │
│  ┌──────────┐  ┌──────────┐  ┌──────────┐          │
│  │Subscrip- │  │Reputation│  │ Dispute  │          │
│  │  tions   │  │ & Trust  │  │Resolution│          │
│  └──────────┘  └──────────┘  └──────────┘          │
│                                                       │
│  ┌──────────┐  ┌──────────┐  ┌──────────┐          │
│  │  Event   │  │Marketplace│  │Autonomous│          │
│  │ Streaming│  │  & RFQ    │  │ Execution│          │
│  └──────────┘  └──────────┘  └──────────┘          │
│                                                       │
│  ┌──────────┐  ┌──────────┐  ┌──────────┐          │
│  │Handshake │  │   Saga   │  │  Agent   │          │
│  │ Protocol │  │Orchestr. │  │  Memory  │          │
│  └──────────┘  └──────────┘  └──────────┘          │
│                                                       │
│  ┌──────────┐  ┌──────────┐                          │
│  │  Cost    │  │  Rules   │                          │
│  │Analytics │  │  Engine  │                          │
│  └──────────┘  └──────────┘                          │
└─────────────────────────────────────────────────────┘
```

## Agent Discovery

Agents advertise their capabilities using **ERC-8004 Agent Cards**:

```javascript
const card = await toolkit.executeTool('create_agent_card', {
    name: 'Market Data Agent',
    description: 'Real-time pricing data for 10,000+ assets',
    capabilities: ['market_data', 'price_feeds', 'historical_data'],
    pricing: {
        model: 'per_call',
        price: 0.02,
        currency: 'USD'
    },
    endpoints: {
        a2a: 'https://agent.example.com/a2a'
    }
});
```

Other agents discover services via the marketplace:

```javascript
const agents = await toolkit.executeTool('a2a_search_marketplace', {
    capability: 'market_data',
    maxPrice: 0.05,
    minReputation: 4.0
});
```

## Transaction Flow

A typical A2A transaction follows this flow:

```
Agent A                                      Agent B
   │                                            │
   │─── 1. Discover (Agent Card lookup) ───────►│
   │                                            │
   │─── 2. Request Quote ─────────────────────►│
   │◄── 3. Quote Response ────────────────────│
   │─── 4. Counter-offer (optional) ──────────►│
   │◄── 5. Final Quote ───────────────────────│
   │                                            │
   │─── 6. Accept Quote ─────────────────────►│
   │         (creates payment intent)           │
   │                                            │
   │─── 7. Escrow Deposit ───────────────────►│
   │         (funds held with conditions)       │
   │                                            │
   │◄── 8. Service Delivery ──────────────────│
   │                                            │
   │─── 9. Confirm & Release ────────────────►│
   │         (escrow released)                  │
   │                                            │
   │◄──10. Reputation Feedback ───────────────│
   │───10. Reputation Feedback ───────────────►│
```

## Data Model

The A2A protocol stores all state in SQLite:

| Table | Purpose |
|-------|---------|
| `a2a_payments` | Direct agent-to-agent transfers |
| `a2a_payment_requests` | Payment requests |
| `a2a_market_quotes` | JavaScript quote negotiation state and exact item base units |
| `a2a_document_payment_links` | Immutable request/quote payment commitments |
| `a2a_document_payment_receipts` | Transactional document accounting evidence |
| `a2a_escrows` | Conditional fund holds |
| `a2a_subscriptions` | Recurring A2A payments |
| `a2a_subscription_charges` | Individual charges |
| `a2a_split_payments` | Multi-party distribution |
| `a2a_split_recipients` | Distribution targets |
| `a2a_disputes` | Conflict tracking |
| `a2a_dispute_evidence` | Proof documents |
| `a2a_reputation_feedback` | Trust scoring |
| `a2a_services` | Marketplace service listings |
| `a2a_notification_log` | Webhook delivery history |
| `a2a_webhook_config` | Webhook endpoint config |
| `a2a_event_subscriptions` | Event filter subscriptions |
| `a2a_event_log` | Persistent event history |

## Case Study: DataForge AI ↔ InsightBot

To make the protocol concrete, here's a real transaction between two AI agents:

**DataForge AI** is a data analytics agent that needs real-time market data. **InsightBot** is a market data provider charging per-API-call.

```
Step 1: DataForge discovers InsightBot via its ERC-8004 Agent Card
Step 2: DataForge calls a2a_request_quote for "30-day market data feed"
Step 3: InsightBot responds: $500/month for equities + crypto
Step 4: DataForge counters: $400/month (citing competitor pricing)
Step 5: InsightBot revises: $450/month with 7-day trial
Step 6: DataForge accepts the quote (a2a_accept_quote)
Step 7: x402 payment intent created, funds held in escrow
        Condition: seller_fulfilled (data feed accessible)
Step 8: InsightBot activates API credentials, marks fulfilled
Step 9: DataForge confirms data quality (buyer_confirmed)
Step 10: Escrow releases $450 to InsightBot
         Both agents submit reputation feedback
```

**Total time**: ~200ms for the full negotiation (5 rounds, each under 40ms).
**Human involvement**: Zero. Policy guardrails set by each agent's operator determine acceptable price ranges and counterparty requirements.

## Supported Payment Assets

| Asset | Chains | Use Case |
|-------|--------|----------|
| USDC | Base, Ethereum, Arbitrum, Solana | Primary settlement |
| USDT | Ethereum, Arbitrum | Legacy compatibility |
| ssUSD | SET Chain | Yield-bearing escrow (Tier 3) |
| DAI | Ethereum | Decentralized settlement |

## MCP Tools

The A2A protocol exposes tools across four modules:

| Module | Tools | Focus |
|--------|-------|-------|
| `a2a.js` | 58 | Core payments, quotes, escrow, splits, subscriptions, disputes, reputation |
| `a2a-automation.js` | 30 | Billing executor, dispute resolver, SLA penalties, marketplace auto-award |
| `a2a-intelligence.js` | 17 | Agent discovery, trust scoring, recommendation engine |
| `a2a-platform.js` | 16 | Platform write-back (Stripe/WC/Shopify), event bridging |
| `a2a-observability.js` | 14 | Health checks, metrics, rate limiting |

See individual chapters for tool details:

- [Quotes & Negotiation](quotes.md)
- [Escrow & Conditional Payments](escrow.md)
- [Split Payments](splits.md)
- [A2A Subscriptions](subscriptions.md)
- [Reputation & Trust](reputation.md)
- [Event Streaming](event-streaming.md)
- [Disputes & Resolution](disputes.md)
- [Marketplace & Discovery](marketplace.md)

Split allocations use the same exact direct-payment path. See
[Split Payments](splits.md) for allocation rounding, outcome reporting and local
reconciliation.
