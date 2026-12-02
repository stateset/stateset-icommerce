# How StateSet iCommerce Compares

Engineers evaluating StateSet iCommerce usually compare it against four common
alternatives: **hosted SaaS (Shopify)**, **headless Node/TS commerce servers
(Medusa / Vendure)**, **payment rails & agent toolkits (Stripe)**, and
**rolling your own PostgreSQL schema**.

This page lays out where each option shines and where StateSet iCommerce is
structurally different.

---

## Side-by-Side Matrix

| Dimension | Shopify (Hosted SaaS) | Medusa / Vendure (Headless Server) | Stripe + Agent Toolkit | **StateSet iCommerce** |
| --- | --- | --- | --- | --- |
| **Deployment model** | Multi-tenant hosted SaaS | Dedicated Node.js server + Postgres + Redis | Hosted payment API | **In-process Rust library + 1 SQLite file** *(or PostgreSQL)* |
| **Works offline / air-gapped?** | No | Only with local DB/server stack | No | **Yes — CI-verified with zero network interfaces** |
| **Local mutation latency** | ~150–400 ms network RTT + rate limits | ~10–60 ms HTTP + DB hop | ~150–350 ms network RTT | **19.0 µs stock lookup · 463 µs order create** *(Criterion local SQLite)* |
| **Money arithmetic** | Platform-managed (often floats in wrappers) | Integer minor units / JS numbers | Integer minor units | **128-bit exact `Decimal` end-to-end (`12.5 ns`)** |
| **AI agent authorization** | API keys + prompt instructions | Custom middleware | Scoped API keys / issuing limits | **Deny-by-default Trust Kernel + atomic budgets + preview-only default** |
| **Tamper-evident audit proof** | Vendor admin logs | Application logs | Stripe Dashboard / Sigma | **Offline-verifiable `sha256-jcs-v1` chain (`stateset-verify`, zero deps)** |
| **Scope beyond checkout** | Storefront + app ecosystem | Core commerce + plugins | Payments, billing, Connect | **Commerce + WMS + manufacturing + double-entry GL / AP / AR / close** |
| **Multi-language native SDKs** | HTTP REST/GraphQL | HTTP REST/GraphQL | HTTP SDKs | **Native Rust, Node.js N-API, Python PyO3** *(+ source bindings)* |
| **License & platform fees** | $39–$2,300+/mo + gateway/app fees | MIT (self-hosted infra) | Payment processing fees | **Dual-licensed MIT OR Apache-2.0 ($0 platform fee)** |

---

## When to Choose Each Option

### StateSet iCommerce vs. Shopify
- **Choose Shopify** when a non-technical merchant wants hosted themes, turnkey checkout conversion, Shop Pay distribution, and an existing app marketplace out of the box.
- **Choose StateSet iCommerce** when your application, edge device, or autonomous AI agent needs local-first execution, sub-millisecond reads/writes, zero API rate limits, programmable policy/budget enforcement, full ERP/GL ownership, or $0 SaaS/GMV platform overhead.
- **Switching is reversible:** [`stateset-migrate shopify`](guides/data-migration.md) parses real Shopify CSV exports (`customers`, `products`, `orders`) dry-run first and applies idempotently into a local SQLite store.

### StateSet iCommerce vs. Stripe
- **They are complementary, not rivals.** Stripe is a regulated card-processing and settlement rail; StateSet iCommerce is the **embedded commerce & Trust Kernel control plane** that manages products, inventory reservations, carts, orders, returns, subscriptions, double-entry finance, agent policy, and cryptographic receipts — with Stripe wired in as a first-class payment adapter (see [Stripe Adapter](adapters/stripe.md)).

### StateSet iCommerce vs. Medusa / Vendure
- **Choose Medusa or Vendure** when your team is pure TypeScript, wants a traditional microservice HTTP backend from day one, and prefers their existing plugin ecosystems.
- **Choose StateSet iCommerce** when you want an **embeddable Rust engine** that runs inside Rust, Node.js, Python, or an MCP server with zero external runtime, supports offline/edge deployments, includes native double-entry finance & WMS, and ships an operator-owned AI Trust Kernel with offline cryptographic receipts.

### StateSet iCommerce vs. Roll-Your-Own PostgreSQL
- Rolling your own works for a simple 3-table checkout, until you hit partial refunds, multi-currency rounding, inventory reservation races, tax/promotions, idempotent retries, audit chains, and AI agent safety boundaries.
- StateSet gives you the tested Rust state machines, exact 128-bit `Decimal` invariants, SQLite zero-ops default, and PostgreSQL multi-writer backend behind the same API — dual-licensed MIT OR Apache-2.0.

---

## Verify Locally in 10 Seconds

```bash
# Live proof + hardware benchmark + Trust Kernel attack defense + 1¢ tamper catch
npx -y -p @stateset/cli stateset-demo

# Interactive browser Red-Team Playground & Shopify calculator (zero install)
# https://stateset.github.io/stateset-icommerce/
```
