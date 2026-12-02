# The SQLite of Commerce: Why We Built a 19µs Embedded Rust Commerce Engine With Deny-by-Default AI Budgets and Offline SHA-256 Receipts

*Ready to publish on your engineering blog, Dev.to, Hashnode, Substack, Medium, Hacker News (Wave 2), Lobsters, and This Week in Rust.*

---

When developers wire an AI agent into an online store today, the architecture almost always looks the same:

1. Grab a hosted commerce API key with broad read/write scope.
2. Wrap 15 REST endpoints as JSON-schema tools.
3. Put *"Never refund more than $200 and never oversell stock"* in the system prompt.
4. Pray nobody prompt-injects a customer support ticket.

Even before you worry about prompt injection, the operational physics are wrong for autonomous software. Every inventory check costs 150–400 ms of network RTT and burns rate-limit quota. Money slips through JSON floating-point wrappers (`0.1 + 0.2 !== 0.3`). When an agent retries a timed-out checkout, duplicate charges happen unless you hand-rolled idempotency everywhere. And when finance asks *why* an agent issued a refund three months later, you're digging through opaque vendor logs you can't cryptographically verify.

We wanted the opposite architecture — **the SQLite of commerce**: a complete commerce, fulfillment, and double-entry finance engine that runs **inside your process against a single database file**, with zero hosted control plane, zero API keys, and a deterministic Trust Kernel sitting between any LLM and real money.

Here is how we designed [StateSet iCommerce](https://github.com/stateset/stateset-icommerce) (dual-licensed `MIT OR Apache-2.0`), the hard engineering trade-offs we hit in Rust, and how you can verify every claim on your own laptop in 10 seconds.

---

## 1. Prompts Are Not Guardrails. Kernels Are.

The single biggest architectural mistake in early "agentic commerce" stacks is treating authorization as a prompt-engineering problem — or worse, letting the model supply its own `tenant_id`, `role`, or `approved: true` inside tool arguments.

In StateSet iCommerce, every mutating action crosses an explicit kernel boundary:

```text
objective → typed intent → authenticated agent → delegated authority
          → policy + budget → atomic domain command → economic receipt
```

Three non-negotiable rules govern that boundary:

1. **Identity and policy are trusted runtime inputs — never model arguments.** When you expose StateSet over MCP (`stateset-mcp` or stateless Streamable HTTP `stateset-mcp-http`), writes are **preview-only by default**. To enable mutations, the operator passes `--apply` alongside operator-owned `--kernel-policy` and `--kernel-principal` files. If a prompt-injected model passes `tenant_id: "tenant:victim"` inside a tool call, the kernel rejects it with `kernel.policy_denied`.
2. **Exact 128-bit `Decimal` budgets debit atomically inside the same SQLite/PostgreSQL transaction as the commerce write.** Not an approximate check in Redis before an HTTP call; not an IEEE-754 float. If an agent has `$40.00` left in its autonomous budget and attempts `$40.01`, the database transaction rolls back atomically with `kernel.budget_exceeded`.
3. **Idempotency is structural, not optional.** Replaying an applied `idempotency_key` returns the exact original sealed `receipt_id` and debits `$0.00` extra.

---

## 2. Why Embedded Rust + SQLite (With a Clean Postgres Exit Ramp)

Every commerce domain — orders, inventory reservations, carts, payments, refunds, returns, subscriptions, warehouse operations, general ledger — lives behind clean repository traits in `stateset-core`, implemented for both **SQLite** (default, zero-ops) and **PostgreSQL** (`stateset-db` with the `postgres` feature) so single-node stores and local AI agents need zero Docker containers while multi-writer deployments scale cleanly without changing a line of domain logic.

Running in-process changes what is possible for latency and reliability. Here are direct offline Criterion medians measured on a single laptop (Intel i7-1195G7, Rust 1.90.0; full provenance and commands in [`docs/src/guides/benchmarks.md`](https://github.com/stateset/stateset-icommerce/blob/master/docs/src/guides/benchmarks.md)):

| Operation | Measured Median | Approx. Throughput |
| --- | ---: | ---: |
| 128-bit exact decimal `money_add` | **12.52 ns** | ~80M ops/sec |
| Policy eval (`policy_complex_conditions`) | **3.32 µs** | ~301k evals/sec |
| Inventory stock lookup (`inventory_get_stock`) | **19.03 µs** | ~52,550 ops/sec |
| Sales analytics summary | **60.57 µs** | ~16,510 ops/sec |
| FIPS 204 ML-DSA-65 post-quantum sign | **345.88 µs** | ~2,891 sigs/sec |
| Full order creation (`create_order_single_item`) | **462.98 µs** | ~2,160 orders/sec |
| In-process event bus (1,000 events) | **90.26 µs** | ~11.08M events/sec |

Because there is zero network dependency, our CI literally runs an **airplane-mode agent purchase test** inside a Linux network namespace with zero network interfaces (`examples/offline-agent/demo.mjs`): an agent boots the engine, completes a checkout, closes the DB, reopens the file to prove durability, and asserts carry-cost budgets on binary size and startup time.

From one Rust core, we ship prebuilt native bindings for **Node.js** (`@stateset/embedded` via N-API) and **Python** (`stateset-embedded` via PyO3) plus typed adapters for OpenAI, Vercel AI SDK, LangChain, CrewAI, and AutoGen — alongside a stateless Streamable HTTP MCP server (`2026-07-28`) and stdio MCP.

---

## 3. Offline Cryptographic Receipts (`sha256-jcs-v1`) That Any Auditor Can Verify With Zero Dependencies

Every governed write appends an entry to a canonical RFC-8785 (JCS) SHA-256 hash chain sealed into SQLite atomically with the state change:

```text
audit_hash[n] = SHA-256(JCS({
  algorithm: "sha256-jcs-v1",
  previous_audit_hash: audit_hash[n - 1],
  request_hash: SHA-256(JCS(request)),
  receipt: receipt[n]
}))
```

When you export a `KernelAudit` bundle, verification requires **zero Rust binaries, zero third-party npm packages, and zero network access**: `stateset-verify` uses only `node:crypto` and `node:fs` (and we run the exact same verifier in the browser via Web Crypto API). Change a single cent (`125.50` → `125.49`) in any historical receipt and verification fails instantaneously with `hash_chain_mismatch` and the exact broken sequence number.

To close the classic local-disk history-rewrite attack (where an adversary with disk access regenerates the entire chain from scratch), `stateset-verify` supports `--pin <external-checkpoint.json>` and Ed25519 signed checkpoints — and we publish an explicit security gap inventory in [`docs/src/trust-foundation.md`](https://github.com/stateset/stateset-icommerce/blob/master/docs/src/trust-foundation.md) so teams know exactly what is cryptographically enforced vs. what relies on operator host security.

---

## 4. Don't Take Our Word for It — Verify Everything in 10 Seconds

We built three zero-account ways to kick the tires right now:

1. **10-Second Live Terminal Proof + Laptop Benchmark (Zero API Keys):**
   ```bash
   npx -y -p @stateset/cli stateset-demo
   ```
   Boots a real local SQLite store, benchmarks your hardware, fires 3 rogue attacks against a `$200.00` Trust Kernel budget, closes SQLite, verifies the audit chain offline, and catches a 1-cent tamper.

2. **Interactive Browser Lab (Zero Install):**
   Open [stateset.github.io/stateset-icommerce](https://stateset.github.io/stateset-icommerce/) on desktop or mobile to red-team the Trust Kernel, tamper with a live receipt in Web Crypto SHA-256, estimate Shopify-to-SQLite savings, or generate 1-click Cursor / VS Code / Claude Code MCP configs.

3. **Try to Break 6 Hard Invariants (Runnable CTF Challenge):**
   ```bash
   git clone https://github.com/stateset/stateset-icommerce
   npm run challenge:redteam
   ```
   Pass `--attacks ./my-attacks.mjs` with your own adversarial script. If you manage to overspend the `$100.00` vault budget, over-refund, oversell stock, double-charge on replay, escalate tenants, or slip a 1-cent tamper past `stateset-verify`, open a Red-Team Report issue!

---

## What's Next

If you want to connect your own store or coding agent today:
- Auto-install MCP into Cursor, Claude Desktop, VS Code, Windsurf, or Codex (preview-only by default):
  `npx -y -p @stateset/cli stateset-install-mcp --all`
- Boot local Streamable HTTP MCP + Studio dashboard side-by-side:
  `npx -y -p @stateset/cli stateset-dev`
- Migrate a real Shopify CSV export into 1 local SQLite file:
  `npx -y -p @stateset/cli stateset-migrate shopify --from ./export --db ./store.db`

Star, fork, benchmark your machine (`npm run bench:laptop -- --share`), or try to break our kernel at [github.com/stateset/stateset-icommerce](https://github.com/stateset/stateset-icommerce).
