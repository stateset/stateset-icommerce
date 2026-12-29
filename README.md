<p align="center">
  <img src="docs/assets/hero-banner.svg" alt="StateSet iCommerce — The SQLite of Commerce" width="100%" />
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="License" /></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/rust-1.89%2B-orange.svg" alt="Rust" /></a>
  <a href="https://github.com/stateset/stateset-icommerce/actions/workflows/ci.yml"><img src="https://github.com/stateset/stateset-icommerce/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://crates.io/crates/stateset-sdk"><img src="https://img.shields.io/crates/v/stateset-sdk.svg?label=crates.io" alt="crates.io" /></a>
  <a href="https://www.npmjs.com/package/@stateset/embedded"><img src="https://img.shields.io/npm/v/@stateset/embedded.svg?label=npm" alt="npm" /></a>
  <a href="https://pypi.org/project/stateset-embedded/"><img src="https://img.shields.io/pypi/v/stateset-embedded.svg?label=PyPI" alt="PyPI" /></a>
</p>

<p align="center">
  <a href="https://cursor.com/en/install-mcp?name=stateset-commerce&config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIi1wIiwiQHN0YXRlc2V0L2NsaSIsInN0YXRlc2V0LW1jcCIsIi0tZGIiLCIuL3N0b3JlLmRiIiwiLS1wcm9maWxlIiwiY29yZSJdfQ%3D%3D"><img src="https://img.shields.io/badge/Cursor-Install%20MCP-0f172a?style=for-the-badge&logo=cursor&logoColor=38bdf8" alt="Install in Cursor" /></a>
  <a href="https://insiders.vscode.dev/redirect/mcp/install?name=stateset-commerce&config=%7B%22command%22%3A%22npx%22%2C%22args%22%3A%5B%22-y%22%2C%22-p%22%2C%22%40stateset%2Fcli%22%2C%22stateset-mcp%22%2C%22--db%22%2C%22.%2Fstore.db%22%2C%22--profile%22%2C%22core%22%5D%7D"><img src="https://img.shields.io/badge/VS%20Code-Install%20MCP-007acc?style=for-the-badge&logo=visualstudiocode&logoColor=white" alt="Install in VS Code" /></a>
  <a href="https://simulation.stateset.com"><img src="https://img.shields.io/badge/Live%203D%20Network-MCP%20in%2010s-059669?style=for-the-badge" alt="Live 3D Agent Commerce Network" /></a>
  <a href="https://stateset.github.io/stateset-icommerce/"><img src="https://img.shields.io/badge/Playground-Red--Team%20the%20Agent-10b981?style=for-the-badge" alt="Interactive Playground" /></a>
  <a href="https://stateset.github.io/stateset-icommerce/atlas/"><img src="https://img.shields.io/badge/3D%20Atlas-WebGL2%20PBR-6366f1?style=for-the-badge" alt="3D Architecture Atlas" /></a>
</p>

<p align="center">
  <b>English</b> ·
  <a href="docs/i18n/README.zh-CN.md">简体中文</a> ·
  <a href="docs/i18n/README.ja.md">日本語</a> ·
  <a href="docs/i18n/README.ko.md">한국어</a> ·
  <a href="docs/i18n/README.de.md">Deutsch</a> ·
  <a href="docs/i18n/README.es.md">Español</a> ·
  <a href="docs/i18n/README.pt-BR.md">Português</a> ·
  <a href="docs/i18n/README.fr.md">Français</a> ·
  <a href="docs/i18n/README.ar.md">العربية</a> ·
  <a href="docs/i18n/README.hi.md">हिन्दी</a> ·
  <a href="docs/i18n/README.id.md">Bahasa Indonesia</a>
</p>

**The SQLite of commerce.** A complete commerce & ERP runtime — orders, inventory,
checkout, payments, refunds, returns, subscriptions, warehouse operations, and
double-entry finance — that runs **inside your process against one database file**.
No hosted control plane, no service account, no API keys, no rate limits.

For autonomous execution it adds what an AI agent needs before it may spend
money: **delegated identity**, **deny-by-default authority**, **exact 128-bit decimal
budgets**, **idempotent commands**, and **offline-verifiable SHA-256 receipts**.

---

## See it prove itself in 10 seconds (zero compile, zero API keys)

Run one command — no account, no `.env`, no network required. It boots a fresh
SQLite store, benchmarks your machine, throws 3 rogue AI agent attacks at a
`$200.00` Trust Kernel budget, closes the database, verifies the SHA-256 audit
chain offline, and catches a 1-cent tamper:

```bash
npx -y -p @stateset/cli stateset-demo
```

<p align="center">
  <img src="docs/assets/terminal-demo.svg" alt="StateSet iCommerce 10-second terminal demo" width="100%" />
</p>

Or pick your 60-second path:

| Goal                                                                       | One command (zero API keys)                                                                                                                                                                                                        |
| -------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Live 3D Agent Network + Streamable HTTP MCP (zero install)**             | Open [simulation.stateset.com](https://simulation.stateset.com) or connect Claude/Cursor to `https://simulation.stateset.com/api/network/mcp` _(inspect UBL 2.1 XML, 80mm thermal receipts & 1-cent SHA-256 tamper verification)_  |
| **10-second live proof + laptop benchmark**                                | `npx -y -p @stateset/cli stateset-demo`                                                                                                                                                                                            |
| **60-second regional store setup (12 global regions)**                     | `npx -y -p @stateset/cli stateset-server setup --region dach` _(`us`, `latam`, `sea`, `china`, `japan`, `korea`, `india`, `mena`, `eu`, `dach`, `africa`, `australia` — see [Global Commerce Guide](docs/src/global-commerce.md))_ |
| **12-region interactive sandbox (`/shop`, `/pos` PWA & `/wholesale` B2B)** | `npx -y -p @stateset/cli stateset-server run --demo-global --apply` _(live region switcher, Pix/UPI/SEPA QR POS, 80mm Z-reports, DATEV/GSTR-1/Tally/QB/Xero/SAF-T exports, B2B Net-Terms portal)_                                  |
| **Run a self-hosted store server (Tailscale HTTPS + Dashboard + iPhone)**  | `npx -y -p @stateset/cli stateset-server start --tailscale --apply --seed`                                                                                                                                                         |
| **Auto-install MCP (Cursor, Claude Desktop, VS Code, Windsurf, Codex)**    | `npx -y -p @stateset/cli stateset-install-mcp --all` _(preview-only; add `--apply` to write)_                                                                                                                                      |
| **Boot MCP Streamable HTTP + Studio UI**                                   | `npx -y -p @stateset/cli stateset-dev`                                                                                                                                                                                             |
| **Run live Rex Blocks workspace + 100 commerce playbooks**                 | `npx -y -p @stateset/cli stateset-rex --db ./store.db` _(live data views, pane-selection agent context, `/api/rex` sync & 100 executable playbooks)_                                                                               |
| **Wire into Claude Code**                                                  | `claude mcp add stateset -- npx -y -p @stateset/cli stateset-mcp --db ./store.db`                                                                                                                                                  |
| **Scaffold a Next.js storefront**                                          | `npm create stateset-app@latest my-store`                                                                                                                                                                                          |
| **Migrate a Shopify CSV export → 1 SQLite file**                           | `npx -y -p @stateset/cli stateset-migrate shopify --from ./export --db ./store.db`                                                                                                                                                 |
| **Verify an audit bundle offline (zero deps)**                             | `npx -y -p @stateset/cli stateset-verify --bundle ./audit-bundle.json`                                                                                                                                                             |
| **Audit any store for Meta Muse & Instinct (Poppy v1.0)**                  | `npx -y -p @stateset/cli stateset-poppy-check https://yourstore.com`                                                                                                                                                               |
| **Run the Red-Team Trust Kernel CTF challenge**                            | `npm run challenge:redteam` _(try breaking 6 hard invariants)_                                                                                                                                                                     |
| **Launch Interactive Red-Team Playground**                                 | `npm run playground` _(or open the [hosted playground](https://stateset.github.io/stateset-icommerce/))_                                                                                                                           |
| **Launch 3D WebGL2 Architecture Atlas**                                    | `npm run viz:3d` _(or open the [hosted 3D atlas](https://stateset.github.io/stateset-icommerce/atlas/))_                                                                                                                           |

---

## Measured performance

Reproducible offline Criterion benchmarks on local SQLite (Intel i7-1195G7, Rust 1.90.0,
see [Benchmarks & Performance Report](docs/src/guides/benchmarks.md) for full methodology,
95% confidence intervals, and scope notes):

<p align="center">
  <img src="docs/assets/benchmarks-chart.svg" alt="StateSet iCommerce measured Criterion latency benchmarks" width="100%" />
</p>

| Operation                                            | Measured Median | Approx. Throughput | Notes                             |
| ---------------------------------------------------- | --------------: | -----------------: | --------------------------------- |
| **128-bit exact decimal `money_add`**                |    **12.52 ns** |       ~80M ops/sec | Zero floating-point rounding      |
| **Policy eval (`policy_complex_conditions`)**        |     **3.32 µs** |    ~301k evals/sec | Deny-by-default kernel rules      |
| **Inventory stock lookup (`inventory_get_stock`)**   |    **19.03 µs** |    ~52,550 ops/sec | Local SQLite handle               |
| **Sales analytics summary**                          |    **60.57 µs** |    ~16,510 ops/sec | Full store aggregation            |
| **ML-DSA-65 post-quantum sign (FIPS 204)**           |   **345.88 µs** |    ~2,891 sigs/sec | Hybrid verify: `92.7 µs` prepared |
| **Full order creation (`create_order_single_item`)** |   **462.98 µs** |  ~2,160 orders/sec | Durable exact-decimal write       |
| **Event bus publish (1,000 events)**                 |    **90.26 µs** | ~11.08M events/sec | In-process pub/sub                |

Benchmark your own laptop in 3 seconds: `npm run bench:laptop` (add `--share` for a copy-paste summary).

---

## Why iCommerce vs. hosted SaaS or roll-your-own?

| Question                        | Hosted Commerce SaaS                     | Roll-Your-Own Postgres + Scripts | **StateSet iCommerce**                                       |
| ------------------------------- | ---------------------------------------- | -------------------------------- | ------------------------------------------------------------ |
| **Where does it run?**          | Remote API (150–400 ms RTT, rate limits) | Separate DB + app cluster        | **In-process against 1 SQLite file** _(or Postgres)_         |
| **Works offline / air-gapped?** | No                                       | Only with local stack            | **Yes — CI-verified with network unplugged**                 |
| **AI agent safety model**       | API keys + prompt prayers                | Hand-rolled middleware           | **Deny-by-default Trust Kernel + hard budgets**              |
| **Money math**                  | Often JSON floats in wrappers            | Easy to mix float/numeric        | **128-bit exact `Decimal` end-to-end**                       |
| **Writes by default**           | Mutates live store immediately           | Mutates live DB immediately      | **Preview-only until `--apply` + policy**                    |
| **Tamper-evident audit proof**  | Trust vendor logs                        | Build your own                   | **Offline-verifiable SHA-256 JCS chain (`stateset-verify`)** |
| **Platform fees & lock-in**     | Monthly SaaS + GMV surcharge             | Zero license fee                 | **Dual-licensed MIT OR Apache-2.0**                          |

---

## Start here

### 1. Give an AI agent a commerce sandbox (MCP)

For Claude Desktop, Cursor, Windsurf, or any MCP client:

```json
{
  "mcpServers": {
    "stateset-commerce": {
      "command": "npx",
      "args": [
        "-y",
        "-p",
        "@stateset/cli",
        "stateset-mcp",
        "--db",
        "./store.db",
        "--profile",
        "core"
      ]
    }
  }
}
```

**Writes are preview-only by default.** The `core` profile — the default —
exposes only the smoke-gated core tier; `checkout` is the smallest
complete-sale surface for context-constrained sandbox agents, while
`finance`, `operations`, `agents`, and `all` open it up, and
`--domains a2a,x402` adds individual domains. Each tool's tier (`core`,
`extended`, `experimental`) is listed in [`cli/docs/TOOLS.md`](cli/docs/TOOLS.md).
Give an agent apply authority only through operator-owned files, never through
tool arguments:

```json
{
  "args": [
    "-y",
    "-p",
    "@stateset/cli",
    "stateset-mcp",
    "--db",
    "./store.db",
    "--apply",
    "--kernel-policy",
    "./kernel-policy.json",
    "--kernel-principal",
    "./kernel-principal.json",
    "--kernel-store-id",
    "store:production"
  ]
}
```

For hosted deployments or remote agents, `stateset-mcp-http` serves the same
tools over MCP Streamable HTTP (protocol revision `2026-07-28`), stateless by
construction — no session ids, a fresh server per request, so it scales across
replicas:

```bash
npx -y -p @stateset/cli stateset-mcp-http --db ./store.db --port 8090
```

Add `--host 0.0.0.0` to expose it, `--read-only` to disable writes at the
transport boundary, or `--strict-protocol` to refuse pre-2026-07-28 clients.
Or boot both MCP HTTP and the local Studio inspector together in one command:
`npx -y -p @stateset/cli stateset-dev`.

### 2. Run a self-hosted iCommerce server (Storefront + Dashboard + Tailscale HTTPS + iPhone + MCP)

Run one persistent commerce server on your laptop, home server, or VPS — with a
built-in **Public Storefront & Checkout (`/shop`)**, headless Storefront API
(`/api/storefront/*`), AI Shopping Discovery (`/.well-known/agent-commerce.json`),
Operator Web Dashboard (`/`), private Tailscale HTTPS (`https://<machine>.<tailnet>.ts.net`),
Streamable HTTP MCP (`/mcp`), live SSE sync (`/api/events`), and one-scan QR
pairing for **StateSet Console Mobile**:

```bash
# 60-second turnkey store setup (strict kernel + global currency/VAT + optional Shopify CSV migration + iPhone code)
npx -y -p @stateset/cli stateset-server setup --name "My Store" --currency USD --tax-bps 825 --seed --apply
npx -y -p @stateset/cli stateset-server start --strict --tailscale --apply
npx -y -p @stateset/cli stateset-server import products ./shopify-products.csv --apply   # migrate from Shopify
npx -y -p @stateset/cli stateset-server pair        # QR code + deep link for iPhone
npx -y -p @stateset/cli stateset-server doctor      # verify SQLite, kernel, MCP, backups & TLS
```

What ships built in (zero external infrastructure):

- **Global public storefront, SEO, Reviews, Loyalty, Customer Portal & headless checkout (`/shop`, `/shop/p/:sku`, `/api/storefront/*`, `/api/storefront/openapi.json`):**
  responsive zero-dependency storefront in **8 built-in languages** (`en`, `es`, `fr`, `de`, `ja`, `pt`, `zh`, and `ar` with automatic RTL) with 4 visual themes (`modern`, `editorial`, `minimal`, `bold`), grouped multi-variant product cards & PDP selectors, live sort & stock filtering, first-party binary image uploads (`/media/*` with magic-byte raster validation + Shopify `Image Src` auto-import), server-rendered **Schema.org JSON-LD** (`AggregateRating` rich snippets) & OpenGraph cards, `/sitemap.xml` & `/robots.txt`, verified customer reviews, automatic Loyalty points earn & balance lookup, passwordless **6-digit OTP Customer Account Portal** (order history, receipts, loyalty, and IDOR-safe subscription Pause/Resume), persistent bag + **1-click Abandoned Cart Recovery** (`?recoverCart=<id>`), promo codes & exact-decimal **Gift Card redemption**, pure `BigInt` **regional country/state tax tables & multi-zone shipping** (with 1-command `us-top-states` / `eu-vat` / `global-standard` presets) across global ISO-4217 currencies, optional zero-dependency **Stripe Checkout** (`--payment-mode stripe_checkout`), atomic `Idempotency-Key` checkout protection, oversell protection, **SHA-256 verifiable printable receipts**, customer **self-service Return Requests**, machine-readable **OpenAPI 3.1** (`/api/storefront/openapi.json`), and `/.well-known/agent-commerce.json` AI discovery.
- **Built-in transactional email & automated cart recovery (`stateset-server email`):** zero-dependency delivery via Resend, Postmark, HMAC-signed custom webhook, or SQLite sandbox capture for order confirmations, shipment tracking alerts, return status updates, OTP sign-in codes, and deduplicated abandoned cart recovery campaigns.
- **Offline-first Retail Point-of-Sale & Stripe Terminal (`/pos`):** touch-friendly cashier register with USB/Bluetooth barcode/SKU scanning, local catalog cache & **offline sale queue** with automatic `Idempotency-Key` replay on reconnect, exact `BigInt` cash tender & change due, zero-dependency **Stripe Terminal** card-present connection tokens & PaymentIntents, instant cross-channel SQLite inventory sync with `/shop`, and printable receipts.
- **60-second setup, 1-click Shopify migration & zero-trust Cloud/VPS deploy:** launch a complete global store with `stateset-server setup`, migrate catalogs/images/customers from Shopify or CSV (`stateset-server import`), and deploy anywhere with `deploy/icommerce-server/` (private Tailscale HTTPS for admin/POS/MCP + optional Caddy auto-TLS custom domain for public `/shop` & `/media/*`, plus `fly.toml` and 1-command VPS `install.sh`).
- **Governed commerce operations:** orders, shipments, abandoned carts, customers,
  catalog, inventory, returns, payments & exact-decimal refunds, promotions, gift
  cards, store credits, subscriptions, B2B invoices, analytics, reviews, loyalty,
  and CSV/JSON exports — all preview-only until `--apply` is enabled.
- **Operator safety & automation:** one-command strict kernel bootstrap
  (`init --strict`), persistent maintenance mode, exact-decimal spend caps
  (`stateset-server policy`), scheduled Autonomous Ops Playbooks
  (`stateset-server playbooks`), and atomic principal token rotation.
- **Production ops:** replay-protected inbound webhooks with governed payment
  reconciliation (`--reconcile`), signed outbound HMAC webhooks with SSRF checks,
  hardened Expo push relay, verifiable hot SQLite backups & restore, Prometheus
  `/metrics`, `systemd`/`launchd` installers, and a Docker + Tailscale sidecar
  stack (`deploy/icommerce-server/`).

Details: **[Self-Hosted iCommerce Server Guide →](docs/src/icommerce-server.md)**

### 3. Scaffold a working Next.js storefront, B2B wholesale portal, or subscriptions app

```bash
npm create stateset-app@latest my-store
cd my-store
cp .env.example .env.local
npm run seed          # 10 products, stock, a demo catalog in ./store.db
npm run dev           # http://localhost:3000
```

`create-stateset-app` v2 ships **storefront**, **B2B wholesale**, and
**subscriptions** starter templates alongside a production deploy kit and
hot SQLite backup scripts. The generator and seed step are covered end to end
by the [Storefront Golden Path](.github/workflows/storefront-golden-path.yml) CI job.

### 4. Run the airplane-mode embedded proof (from source)

An agent carries the whole engine in-process and completes a purchase against
one database file — no network, no hosted service, no API keys:

```bash
npm --prefix bindings/node ci
npm --prefix bindings/node run build
node examples/offline-agent/demo.mjs --self-test   # unplug the network; it still passes
```

That prints `OFFLINE AGENT PURCHASE: PASS`, proves the order survives a
restart, and enforces binary-size and load-time budgets in CI inside a
networkless namespace ([Offline Agent Purchase](.github/workflows/offline-agent.yml)).
Details: [`examples/offline-agent/`](examples/offline-agent/README.md) ·
[Shopify → SQLite 5-Minute Migration](examples/shopify-migration/README.md).

---

## Install

| Channel               | Command                                  |
| --------------------- | ---------------------------------------- |
| **crates.io**         | `cargo add stateset-sdk --features full` |
| **npm**               | `npm install @stateset/embedded@2.9.1`   |
| **PyPI**              | `pip install stateset-embedded==2.9.1`   |
| **CLI + MCP servers** | `npm install -g @stateset/cli@2.9.1`     |

The Ruby and WASM bindings have published packages that are not kept current:
RubyGems `stateset_embedded` is at 0.1.9 and npm `@stateset/embedded-wasm` at
0.7.22, both far behind 2.9.1. PHP, Java, Kotlin, Swift, .NET, and Go have no
published package at all — build those from source, and see
[`docs/src/api/`](docs/src/api/) for each binding's API and install snippet.

### Use it

```javascript
import { Commerce } from '@stateset/embedded';

const commerce = new Commerce('./store.db');
const customer = await commerce.customers.create({
  email: 'ada@example.com',
  firstName: 'Ada',
  lastName: 'Lovelace',
});
```

```python
from stateset_embedded import Commerce

commerce = Commerce("./store.db")
customer = commerce.customers.create(
    email="ada@example.com",
    first_name="Ada",
    last_name="Lovelace",
)
```

```rust
use stateset_sdk::prelude::*;

let commerce = Commerce::new("store.db")?;
let customer = commerce.customers().create(CreateCustomer {
    email: "ada@example.com".into(),
    first_name: "Ada".into(),
    last_name: "Lovelace".into(),
    ..Default::default()
})?;
```

Amounts are exact decimal values end to end. Every mutation is auditable.

**[Rust Quickstart →](QUICKSTART.md)** ·
**[CLI Quickstart →](docs/src/standalone-quickstart.md)** ·
**[Getting Started (all languages) →](docs/src/getting-started.md)**

### Serve a REST API

`stateset-http` is an embeddable layer, started from your Rust application. It
binds `127.0.0.1:3000` by default and serves the OpenAPI 3.1 spec at
`/api/v1/openapi.json`, with an interactive reference at `/api/v1/docs`. Auth
is on by default: the server generates a token that can be read with
`bearer_auth_token()` before `serve()`; logs show only a redacted preview.
A non-loopback bind requires an explicit operator-owned bearer token,
authorization, and rate limiting (or an explicitly trusted gateway). See
[step 4 of the Rust quickstart](QUICKSTART.md).

---

## Why iCommerce

Most commerce APIs answer "what endpoint can the model call?" StateSet answers
the harder question: "how can this actor commit resources safely, recover from
failure, and prove what happened?"

- **State, not chat history.** Orders, inventory, balances, approvals, and
  workflows survive process restarts and evolve through guarded state machines.
- **Authority, not model confidence.** The agent proposes an intent; an
  operator-owned, deny-by-default policy decides whether it may execute.
- **Transactions, not tool-call optimism.** Domain state, budgets, events, and
  idempotency records commit atomically or roll back together.
- **Receipts, not unverifiable narration.** Consequential actions return a
  sealed record of actor, principal, intent, policy decision, observed result,
  audit anchor, and settlement evidence.
- **A small public vocabulary over deep machinery.** Agents reason in `quote`,
  `buy`, `sell`, `pay`, `fulfill`, `return_order`, `refund`, and `subscribe`
  while the engine keeps its full domain API and generated MCP catalog.
- **Embedded by default.** SQLite is the zero-infrastructure path; PostgreSQL
  is there when multiple workers need a shared backend.

### Kernel-executed commerce

**In 2.9.1, the Trust Kernel covers 100% of audited SDK & MCP surfaces:
661/661 MCP tools that can change state** (`485` native Rust command types with
transactional SQLite + PostgreSQL parity, `180` host commands, `2` governed
composite tools, `0` blocked), **809/809 audited SDK methods across all 32/32
classes**, **89/89 CLI tool-backed command modules**, and **100% portable
binding parity (`1,273/1,273` across Node.js, Python, and Go)** — backed by a
**Unified Durable Outbox** (`Commerce::outbox()`), a **Persistent Multi-Agent
Approval Queue** (Node, Python, Go, HTTP, MCP, and Admin `/governance`), and
**live Shippo, Avalara AvaTax, and TaxJar host-effect adapters**.
[Mutation catalog](kernel/mutation-boundary.json) ·
[MCP API coverage](docs/src/appendix/mcp-api-coverage.md) ·
[2.9.1 release notes](docs/releases/2.9.1.md)

What's new in **2.9.1**:

- **Atomic Order Shipping, MCP Partial Fulfillment & Refund Recovery:**
  `orders.ship()` / `orders.ship_reserved()` and `POST /orders/:id/ship` now
  deduct physical stock and post COGS inside one atomic transaction with full
  rollback on rejection; MCP `ship_order` preserves partial `items`/`orderItems`
  selections and `expectedVersion` locks; Stripe/Square idempotent refund
  retries without an explicit `amount` replay the original receipt cleanly.
- **Subledger-to-GL Auto-Posting, Single Transactional Close & Settlement Tails:**
  automatic balanced GL posting inside AP/AR/invoice/payment/credit/disposal
  transactions, guarded void/reverse of source-linked entries, unified
  transactional month-end close (no 500-item cap, zero-activity close, matching
  dry-run/wet totals, subledger tie-outs), currency-grouped AP/AR aging, FEFO
  allocation with safety-stock protection, partial 3-way match tolerances, and
  subscription renewal/dunning + return provider settlement workers.
- **4-Surface Business-Outcome Conformance, Certified 3PL Profile & Store-File Spec:**
  shared conformance corpus verified across Rust, Node.js, Governed MCP, and
  Python (`16/16`), certified 3PL fulfillment policy/profile, published SQLite
  store-file format specification with legacy upgrade + bidirectional
  SQLite/PostgreSQL schema parity gates (`651/651` live PostgreSQL 17 tests),
  and mirrored modular kernel executors across both backends.
- **10-Second Onboarding, Downloadable `store.db` & Agent Framework Starters:**
  SHA-256-verified SQLite `store.db` snapshot downloads in Studio, Single-File
  Store, Playground, and `stateset-demo --db`, plus Mastra, CrewAI, AutoGen, and
  Python Trust Kernel guardrails starters gated in CI (`16/16` Launch Preflight).

On a local `stateset-mcp` endpoint or StateSet Server’s `/mcp`, the profile selects
which tools the agent can see. Strict mode checks each write against the
operator’s policy and the principal’s capabilities for the tenant and store.
Writes preview by default. Add `--apply` to execute an authorized write.
[Strict deployment and policy examples](docs/src/kernel-execution.md#deploying-the-strict-mcp-profile)

Host commands cover effects such as exporting a file or issuing a payment through
a provider. Use `--kernel-host-effects` to bind file roots, provider endpoints,
and references to operator credentials. The endpoint implements 151 host commands, 17 use
bundled provider implementations, and 12 require an operator-supplied provider.
[Host configuration and provider requirements](docs/src/kernel-host-effects.md)

```text
objective → typed intent → authenticated agent → delegated authority
          → policy decision → native transaction or host effect → receipt
```

| Primitive           | What it guarantees                                                                                                                  |
| ------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `EconomicAgent`     | The actor, delegating principal, role, tenant/store scope, credentials, capabilities, and public key are explicit.                  |
| `EconomicAuthority` | Exact autonomous, approval-required, and denied ranges compile into a deny-by-default kernel policy.                                |
| `EconomicIntent`    | Eight stable commerce verbs carry exact commitments and idempotency, independent of any model framework.                            |
| Durable budgets     | SQLite and PostgreSQL debit scoped money budgets atomically with the economic mutation. Preview and replay do not double-spend.     |
| `EconomicReceipt`   | Actor, intent, decision, result, audit anchor, and settlement evidence share one canonical digest that trusted parties can co-sign. |

Identity and policy are trusted runtime inputs. They are never accepted from a
model-authored tool call. Monetary limits use decimal strings; non-fiat assets
use separate asset identifiers; inventory commands bind the authorized quantity
to the executor-observed quantity.

Details: [Kernel Execution](docs/src/kernel-execution.md) ·
[Trust Foundation](docs/src/trust-foundation.md) (security model and its
explicit gap inventory) · [Kernel Roadmap](docs/src/kernel-roadmap.md)

---

## Agent frameworks

If your agent runtime lives inside your application process and wants
JSON-schema tools rather than stdio MCP, use the embedded toolkit:

| Entrypoint                                                         | For                                                                      |
| ------------------------------------------------------------------ | ------------------------------------------------------------------------ |
| `@stateset/embedded/openai`                                        | OpenAI tool-calling / Agents SDK                                         |
| `@stateset/embedded/vercel-ai`                                     | Vercel AI SDK                                                            |
| `@stateset/embedded/langchain`                                     | LangChain / LangGraph JS                                                 |
| `@stateset/embedded/generic`                                       | any runtime (plain `{ name, description, schema, execute }` descriptors) |
| `stateset_embedded.openai` / `.langchain` / `.crewai` / `.autogen` | Python equivalents                                                       |

Install the Python framework extras in one step with
`pip install "stateset-embedded[agents]==2.9.1"`.

The toolkit also exposes payment-aware helpers (`getPayableToolCatalog()`,
`executePaidTool()`, `discoverRemotePaymentService()`) and contract/replay
helpers (`getRuntimeContract()`, `simulatePlan()`, `executePlan()`,
`replayMutation()`). Call `simulateMutation()` or
`executePlan({ dryRun: true })` before enabling writes, then set `allowApply`
only on agents that should mutate commerce state.

Working examples: [Embedded Agent Toolkit](docs/src/guides/agent-toolkit.md) ·
[AI Agents](docs/src/ai-agents.md)

### Agent-to-agent commerce

Direct agent-to-agent payments, quotes and negotiation, escrow with conditional
release, split payments, subscriptions, discovery and reputation, and signed
event streaming are first-class. See
[Intelligent Commerce Protocol](docs/src/icp.md),
[A2A Protocol Overview](docs/src/a2a/overview.md), and
[x402](docs/src/payments/x402.md).

The deterministic multi-agent marketplace demo puts a buyer, three merchants,
and a payment agent on one Ed25519-signed, totally ordered message board, where
the winning award crosses two independent kernel boundaries:

```bash
(cd bindings/node && npm run build)
node examples/sequencer-marketplace/demo.mjs --self-test --kernel
```

---

## Architecture

A layered Rust kernel with two outer product surfaces: language bindings, and
the Node-based operator runtime.

```text
stateset-primitives | stateset-crypto | stateset-pricing | stateset-observability
stateset-policy | stateset-authz | stateset-a2a | stateset-jobs
stateset-migrations | stateset-macros
        ->
stateset-core | stateset-sync
        ->
stateset-db
        ->
stateset-embedded
        ->
stateset-http | stateset-sdk | bindings/*
        ->
admin | cli
```

Read it in this order: `stateset-core`, `stateset-db`, `stateset-embedded`,
then `stateset-sync`/`stateset-policy`/`stateset-authz`/`stateset-pricing`,
then `stateset-http`, then `bindings/node` and `admin/` or `cli/`.

Full walkthrough: [Architecture](docs/src/architecture.md) ·
[Dependency Direction](docs/src/guides/dependency-direction.md) ·
[Workspace Inventory](docs/src/appendix/workspace-inventory.md) (generated)

---

## Development

```bash
nvm use                      # .nvmrc / .node-version (20.20.0)
rustup show active-toolchain # pinned by rust-toolchain.toml (1.90.0)

npm run check                # developer gate across the core workspace surfaces
npm run check:release        # release preflight; run before cutting a tag
```

Per-surface loops:

```bash
cargo test -p stateset-core -p stateset-db -p stateset-embedded
npm --prefix cli test
npm --prefix admin test
npm --prefix bindings/node run check
```

The authoritative remote gate is CI on `master`. CI also verifies the workspace
MSRV on Rust 1.89 and runs the binding and admin surfaces on the same pinned
Node 20.20.0.

Contributing: [CONTRIBUTING.md](CONTRIBUTING.md) ·
Releasing: [RELEASING.md](RELEASING.md) ·
Security: [SECURITY.md](SECURITY.md)

---

## Documentation

- **[Self-Hosted iCommerce Server (`stateset-server`)](docs/src/icommerce-server.md)** —
  always-on local or VPS commerce server with private Tailscale HTTPS, QR
  pairing for StateSet Console Mobile, Streamable HTTP `/mcp`, zero-dependency
  Operator Web Dashboard, exact-decimal spend-cap guardrails, webhooks, push
  relay, hot SQLite backups, Prometheus `/metrics`, and `systemd`/`launchd`
  service management.
- **[Interactive Playground](playground/README.md)** — 6-tab browser lab:
  Red-Team Trust Kernel challenge, Web Crypto SHA-256 receipt verifier, Shopify
  calculator, 1-click MCP/SDK config generator, 5-agent A2A auction arena, and
  Instinct & Meta Muse Poppy v1.0 + Web Crypto OAuth PKCE/DPoP lab.
- **[Personal Agent Live Proof](examples/personal-agent-commerce/README.md)** —
  end-to-end Meta Muse (OAuth Consent + PKCE + DPoP) + Instinct (MCP 2026-07-28)
  - `stateset-poppy-check` (`npm run demo:personal-agents`).
- **[3D Architecture Atlas](examples/agentic-3d-atlas/README.md)** — zero-dependency
  WebGL2 PBR architecture explorer with 6 live choreographed scenarios.
- **[Single-File Storefront](examples/single-file-store/README.md)** — complete
  storefront, atomic inventory, governed checkout, and offline audit API in 1 JS file.
- **[Red-Team Trust Kernel CTF](examples/red-team-challenge/README.md)** — try
  breaking 6 economic & cryptographic invariants (`npm run challenge:redteam`).
- **[Portable Agent Skill](examples/agent-skill/README.md)** — drop-in `SKILL.md`
  for Claude Code, Cursor, and Codex, plus a [CI Audit Verification workflow](examples/github-action-audit-verify/README.md).
- **[Instinct & Meta Muse (Poppy v1.0)](docs/src/guides/instinct-and-muse.md)** —
  native `/.well-known/poppy.json`, RFC 9728 OAuth, RFC 9449 DPoP, Stripe Link,
  and remote Streamable HTTP MCP integration for personal AI agents.
- **[How StateSet Compares](docs/src/comparisons.md)** — vs. Shopify, Stripe,
  Medusa/Vendure, and roll-your-own PostgreSQL.
- **[Benchmarks & Performance](docs/src/guides/benchmarks.md)** — reproducible
  Criterion numbers and regression gate.
- **[The book](docs/src/SUMMARY.md)** — concepts, every commerce domain, A2A,
  payments, security, policy, adapters, operations, and the API reference.
  Build it locally with `mdbook serve docs`.
- **[Tool catalog](cli/docs/TOOLS.md)** — generated, authoritative list of the
  MCP/CLI tool surface (1212 domain tools across 89 domains, plus 15 agentic runtime tools).
- **[API reference per binding](docs/src/api/)** — Rust, Node, Python, Go,
  Java, Kotlin, Swift, .NET, Ruby, PHP, WASM.
- **[Examples](examples/README.md)** — runnable end-to-end programs.
- **[Rust API docs](https://docs.rs/stateset-sdk)** on docs.rs.
- **[CHANGELOG.md](CHANGELOG.md)** — release history.
- `llms.txt` — a machine-readable index for agents; [AGENTS.md](AGENTS.md) is
  the short orientation for an agent working against this repo.

---

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
option.
