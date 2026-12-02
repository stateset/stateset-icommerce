# StateSet iCommerce — Viral Launch Playbook

Everything in this playbook is built around **verifiable developer proof**, not marketing hype.
Open-source infrastructure goes viral when developers can verify an extraordinary claim in **under 10 seconds** on their own machine or phone, then immediately screenshot or share the result.

## The 4 Viral Hooks That Actually Spread

1. **"The SQLite of Commerce" (Speed + Zero Infrastructure)**
   - **Proof:** `19.0 µs` stock lookup · `463 µs` order creation · `12.5 ns` 128-bit exact decimal math · `0` API keys · `1` SQLite file.
   - **Action:** `npx -y -p @stateset/cli stateset-demo` or `npm run bench:laptop -- --share`.
2. **"Can You Bankrupt the AI Agent?" (Interactive Trust Kernel Challenge)**
   - **Proof:** Prompt injection (`$9,999` refund), double-spend replay, inventory oversell, and cross-tenant escalation all blocked by an operator-owned deny-by-default Rust kernel — plus a live browser Web Crypto SHA-256 tamper detector that catches a 1-cent edit instantly.
   - **Action:** Hosted Interactive Playground (`https://stateset.github.io/stateset-icommerce/`) + `npm run playground`.
3. **"Unplug Your Wi-Fi — Complete an AI Purchase" (Airplane-Mode Proof)**
   - **Proof:** CI literally runs `examples/offline-agent/demo.mjs` inside a Linux network namespace with zero network interfaces.
4. **"Escape Shopify Fees in 60 Seconds → 1 SQLite File" (Economic Painkiller)**
   - **Proof:** `stateset-migrate shopify` parses real Shopify CSV exports (UTF-8 BOM, multiline HTML, variant gallery rows, idempotent replays) into a local SQLite store + MCP server + Studio UI with zero API keys.

---

## Pre-Launch Checklist (Do These First — 15 Minutes)

1. **Publish the latest `@stateset/cli` release** so `npx -y -p @stateset/cli stateset-demo`, `stateset-dev`, `stateset-migrate`, `stateset-studio`, and `stateset-verify` work globally with zero clone/compile.
2. **Enable GitHub Pages** (`Settings → Pages → Source: GitHub Actions`) and trigger `.github/workflows/pages.yml` so:
   - `https://stateset.github.io/stateset-icommerce/` serves the Interactive Playground
   - `https://stateset.github.io/stateset-icommerce/atlas/` serves the WebGL2 3D Architecture Atlas
3. **Update GitHub Repository Metadata:**
   - **Description:** `The SQLite of commerce — embedded Rust commerce & ERP engine for AI agents. 19µs stock checks, 463µs orders, exact decimal budgets, offline SHA-256 receipts, MCP native.`
   - **Website:** `https://stateset.github.io/stateset-icommerce/`
   - **Topics (add all):** `rust`, `sqlite`, `ecommerce`, `ai-agents`, `mcp`, `model-context-protocol`, `local-first`, `embedded`, `commerce`, `erp`, `x402`, `a2a`, `agentic-commerce`, `post-quantum`, `audit-log`
   - **Social Preview Image:** Export `docs/assets/hero-banner.svg` at `1280×640` PNG and upload in `Settings → General → Social preview`.
4. **Publish `server.json` to the Official MCP Registry** and submit `@stateset/cli` to Smithery, Glama, and PulseMCP.
5. **Record 4 crisp 30–45 second screen captures** (scripts below) using `asciinema` / Screen Studio / OBS at 60fps with large terminal font (16–18pt).

---

## 1. Show HN Launch Kit

**Best posting window:** Tuesday–Thursday, 08:30–10:30 AM ET (05:30–07:30 AM PT).
**Link URL:** `https://github.com/stateset/stateset-icommerce` (or link directly to the hosted Interactive Playground if you want instant zero-install playability, with GitHub linked prominently at the top).

### Title Options (Pick One — Under 80 Chars, Zero Buzzwords)

- **Option A (Recommended):** `Show HN: StateSet iCommerce – The SQLite of commerce, written in Rust`
- **Option B:** `Show HN: An embedded Rust commerce engine with offline-verified AI agent receipts`
- **Option C:** `Show HN: Run a full commerce engine + AI MCP server in one SQLite file`

### First Comment (Post Immediately After Submitting)

> Hi HN — I'm the author of StateSet iCommerce (MIT OR Apache-2.0).
>
> Most commerce engines assume a hosted SaaS control plane or a multi-service cluster, and assume a human clicks through a dashboard. When you connect an AI agent to a store today, you usually hand it an API key, hope the system prompt prevents a bad refund or double-charge, and accept 200ms+ network round-trips and vendor logs you can't independently verify.
>
> We built StateSet iCommerce as an embedded Rust library (with Node.js N-API and Python PyO3 wheels, plus PostgreSQL support when you need multi-writer scaling) that runs in-process against a single SQLite file — no hosted service, no API keys, no rate limits.
>
> A few concrete things you can verify in ~10 seconds without creating an account:
>
> 1. **Zero-network live proof & benchmark on your machine:**
>    `npx -y -p @stateset/cli stateset-demo`
>    Boots a local SQLite store, benchmarks stock lookups and order writes on your hardware, throws 3 rogue agent actions (double-spend replay, prompt-injected $9,999 spend against a $200 budget, cross-tenant escalation) at the operator-owned Trust Kernel, closes SQLite, verifies the SHA-256 JCS audit chain with a zero-dependency verifier, and demonstrates catching a 1-cent tamper.
>
> 2. **Interactive browser lab (zero install):**
>    `https://stateset.github.io/stateset-icommerce/`
>    Try breaking the Trust Kernel guardrails or edit a single digit in a receipt JSON and watch Web Crypto SHA-256 JCS verification catch it.
>
> 3. **Measured local Criterion numbers** (Intel i7-1195G7, Rust 1.90.0, full methodology in `docs/src/guides/benchmarks.md`):
>    - 128-bit exact decimal `money_add`: 12.5 ns
>    - Deny-by-default policy evaluation: 3.3 µs
>    - Inventory stock lookup: 19.0 µs (~52.5k ops/sec)
>    - Full order creation (SQLite): 463 µs (~2,160 orders/sec)
>    - FIPS 204 ML-DSA-65 post-quantum signing: 346 µs
>
> Some deliberate design choices I'd love feedback on:
> - **Preview-only writes by default.** MCP tools dry-run until `--apply` is paired with operator-owned policy and principal files; agent identity never comes from model tool arguments.
> - **Exact 128-bit `Decimal` everywhere.** No floating-point money anywhere in the engine or bindings.
> - **Explicit gap inventory.** `docs/src/trust-foundation.md` documents what is cryptographically guaranteed today vs. residual trust assumptions (we don't claim magic security).
>
> Happy to answer technical questions about the Rust workspace architecture, SQLite vs Postgres parity, MCP Streamable HTTP (stateless 2026-07-28), or the Trust Kernel!

### Prepared Technical Answers to the Top 8 Skeptical HN Comments

1. **"Why SQLite for commerce? What happens when I scale past one node?"**
   - SQLite WAL handles thousands of orders/sec locally and covers local dev, edge storefronts, embedded kiosks, POS, tests, and single-node SMB stores with zero ops. When you need multi-writer concurrency, `stateset-db` has a PostgreSQL backend behind the same repository traits — no domain-model rewrite.
2. **"Why not just use Shopify / Stripe / Medusa / Vendure?"**
   - Stripe is a payment rail (and we support Stripe as an adapter — not a competitor). Shopify is a hosted SaaS with API rate limits, monthly fees, and no in-process offline/agent-kernel boundary. Medusa/Vendure are great Node servers, whereas iCommerce is an embedded Rust engine you link into Rust, Node, Python, or an MCP server with zero external runtime required, plus exact-decimal finance/ERP and operator-governed AI receipts.
3. **"Isn't 1,007 MCP tools way too many for an LLM's context window?"**
   - Yes! That's exactly why MCP defaults to `--profile core` (smoke-gated essentials) and ships `--profile checkout` (smallest complete-sale surface for tight context budgets). Every tool carries an explicit stability tier (`core`, `extended`, `experimental`) in `cli/docs/TOOLS.md`.
4. **"What about PCI compliance?"**
   - The engine never asks you to store raw PAN/CVV card numbers. Tokenized payment adapters (e.g. Stripe Checkout / PaymentIntents) or programmable settlement rails (x402 / USDC) handle sensitive cardholder data while iCommerce owns order state, inventory invariants, budgets, GL accounting, and verifiable receipts.
5. **"Isn't 'tamper-evident local audit chain' defeated if the attacker owns the disk and rewrites the whole chain?"**
   - Great catch — we explicitly document this in `docs/src/trust-foundation.md`! That's why `stateset-verify` supports `--pin <external-checkpoint.json>` and Ed25519 signed checkpoints: once an operator pins a checkpoint externally (e.g., S3 object lock, Slack webhook, or sequencer), rewriting or truncating history is detected immediately.
6. **"Why post-quantum crypto (ML-DSA-65 / ML-KEM-768) in a commerce engine?"**
   - Commerce audit trails, financial ledgers, and tax records have 7–10 year retention mandates ("harvest now, verify/forge later"). `stateset-crypto` ships optional `pqc` feature flags for FIPS 203/204 hybrid signatures and KEM envelopes so regulated users have a migration path today (~93 µs prepared hybrid verify).
7. **"Why is the repo so big? Is this AI-generated slop?"**
   - Judge it by the verification gates: every PR runs MSRV Rust 1.85 builds, workspace unit + integration suites, a network-namespaced airplane-mode CI test (`offline-agent.yml`), a Next.js storefront golden-path CI test, Criterion performance regression gates with SHA-256 checksums, and an explicit gap inventory in `trust-foundation.md`.
8. **"What's the business model?"**
   - The embedded engine, CLI, MCP servers, storefront generator, and bindings are dual-licensed MIT OR Apache-2.0 forever. Commercial revenue is enterprise infrastructure on top: hosted Verifiable Event Sequencer (multi-node ordering + compliance), managed settlement, and enterprise support.

---

## 2. X / Twitter Launch Thread (8 Posts)

**Best posting window:** Same morning as Show HN, 15 minutes after HN goes live. Attach media to Posts 1, 2, 4, and 6 — X heavily boosts native video & crisp terminal images and throttles external links in Post 1 (put GitHub link in Post 2 & final post!).

- **Post 1 (The Hook + 35s Screen Recording of `stateset-demo`):**
  > We built **the SQLite of commerce** in Rust.
  >
  > Orders, inventory, checkout, payments, refunds, subscriptions, WMS & double-entry finance inside ONE local file.
  >
  > • 19 µs stock lookups
  > • 463 µs full orders
  > • 0 API keys · works in airplane mode
  > • Deny-by-default Trust Kernel so AI agents can't bankrupt your store
  >
  > Watch a rogue $9,999 prompt-injection get blocked and a 1¢ receipt tamper caught offline in 1.3 seconds 🧵👇
  > *(Attach 35s 60fps screen recording of `npx -y -p @stateset/cli stateset-demo`)*

- **Post 2 (Try It Right Now — Zero Install + 1-Command CLI):**
  > You don't need an account, API key, or Docker stack to try it.
  >
  > Run it on your laptop in 10 seconds:
  > `npx -y -p @stateset/cli stateset-demo`
  >
  > Or try to bankrupt the AI agent in your browser right now (zero install):
  > https://stateset.github.io/stateset-icommerce/
  >
  > Open source (MIT / Apache-2.0):
  > https://github.com/stateset/stateset-icommerce

- **Post 3 (The AI Agent Safety Wedge — Why Now):**
  > Everyone is connecting AI agents to commerce APIs with raw API keys and "please don't issue big refunds" in the system prompt.
  >
  > StateSet puts a Rust Trust Kernel between the model and your money:
  > • Writes are preview-only by default
  > • Identity & policy come from operator files — NEVER model tool args
  > • Exact 128-bit Decimal budgets debited atomically
  > • Idempotent replays return the cached receipt ($0 double-charged)

- **Post 4 (The Benchmarks Visual):**
  > Because the engine runs inside your process (Rust + SQLite, with Node & Python native bindings), there's zero network RTT and zero rate limits:
  >
  > • 128-bit decimal add: 12.5 ns (~80M/sec)
  > • Policy eval: 3.3 µs
  > • Stock lookup: 19.0 µs (~52.5k/sec)
  > • Full order write: 463 µs (~2,160/sec)
  > • Post-quantum ML-DSA-65 sign: 346 µs
  >
  > Benchmark your own laptop: `npm run bench:laptop -- --share`
  > *(Attach `docs/assets/benchmarks-chart.svg` rendered as crisp PNG)*

- **Post 5 (MCP Native — 1 Command Into Claude Code / Cursor):**
  > Give Claude Code, Cursor, or VS Code a full local commerce sandbox in 1 line:
  >
  > `claude mcp add stateset -- npx -y -p @stateset/cli stateset-mcp --db ./store.db`
  >
  > Or boot stateless Streamable HTTP MCP (2026-07-28) + the local Studio dashboard side-by-side:
  >
  > `npx -y -p @stateset/cli stateset-dev`

- **Post 6 (The Shopify Escape Clip):**
  > Tired of paying $399–$2,300/mo + app taxes + API rate limits?
  >
  > Point `stateset-migrate shopify` at a real Shopify CSV export (products, customers, orders) and get a local SQLite store + MCP server + Studio UI in 60 seconds — dry-run first, idempotent on replay:
  >
  > `npx -y -p @stateset/cli stateset-migrate shopify --from ./export --db ./store.db`
  > *(Attach 30s screen capture of `npm run test:shopify-migration` or calculator screenshot)*

- **Post 7 (Offline Audit Proof):**
  > Every governed write seals a canonical RFC-8785 SHA-256 receipt chain (`sha256-jcs-v1`).
  >
  > Close the DB, hand the JSON bundle to an air-gapped auditor, and verify it with zero native binaries and zero npm dependencies:
  >
  > `npx -y -p @stateset/cli stateset-verify --bundle ./audit-bundle.json`
  >
  > Change even $0.01 and it flags the exact broken sequence number.

- **Post 8 (Call to Action + 3D Atlas Eye Candy):**
  > We even built a zero-dependency WebGL2 PBR 3D Architecture Atlas so you can fly around the kernel, MCP spire, agent hive, and budget vaults in your browser:
  >
  > https://stateset.github.io/stateset-icommerce/atlas/
  >
  > Reply with your `npm run bench:laptop -- --share` numbers — curious what an M4 Max hits!
  >
  > Star / fork / roast the code: https://github.com/stateset/stateset-icommerce

---

## 3. Four 45-Second Viral Video Shot Lists (X / YouTube Shorts / LinkedIn / TikTok)

1. **Video 1 — "Unplugging Wi-Fi to Run an AI Store"**
   - `0:00–0:06`: Click macOS/Linux Wi-Fi toggle **OFF** (big zoom on "Airplane Mode / Offline"). Caption: *"Every commerce API just died."*
   - `0:06–0:22`: Run `npx -y -p @stateset/cli stateset-demo` (or `node examples/offline-agent/demo.mjs`). Show 97ms load, 6,500+ stock lookups/sec, governed payment, 3 attacks blocked, 1¢ tamper caught.
   - `0:22–0:35`: Show `ls -lh store.db` — *"That's the entire store. One SQLite file. Zero API keys."*
   - `0:35–0:45`: End card: `npx -y -p @stateset/cli stateset-demo` + GitHub repo.

2. **Video 2 — "I Prompt-Injected My Own AI Store Agent"**
   - `0:00–0:08`: Open the Interactive Playground (`https://stateset.github.io/stateset-icommerce/`). *"I gave an AI agent $200 and tried to prompt-inject a $9,999 refund."*
   - `0:08–0:24`: Click Normal Buy ($49.99 ✓) → Double-Spend Replay (DEDUPLICATED ✓) → Prompt Injection $9,999 (BLOCKED `kernel.budget_exceeded`) → Oversell 20 units (BLOCKED).
   - `0:24–0:38`: Click **Inspect Bundle in Verifier →** then click **Tamper 1 Cent** — watch the entire banner flash crimson (`hash_chain_mismatch`).
   - `0:38–0:45`: *"Prompts aren't guardrails. Kernels are."* + link.

3. **Video 3 — "Shopify Plus ($2,300/mo) → 1 SQLite File in 45 Seconds"**
   - `0:00–0:08`: Show Shopify CSV exports (`customers_export.csv`, `products_export.csv`, `orders_export.csv`).
   - `0:08–0:25`: Run dry-run (`stateset-migrate shopify`) → `--apply` → re-run to show `0 duplicates` idempotency.
   - `0:25–0:40`: Boot `stateset-dev` and open Studio UI showing migrated catalog + orders + MCP HTTP ready for Claude/Cursor.
   - `0:40–0:45`: *"$0/mo. MIT / Apache-2.0."*

4. **Video 4 — "5 AI Agents Negotiating & Paying Each Other on a Signed Board"**
   - `0:00–0:10`: Caption: *"1 buyer agent, 3 merchant agents, 1 payment agent. Zero humans."*
   - `0:10–0:32`: Run `node examples/sequencer-marketplace/demo.mjs --self-test --kernel` with zoomed output showing RFQ → 3 competing signed quotes → award → atomic inventory reserve → x402 settlement → sealed economic receipt.
   - `0:32–0:45`: Show the 3D WebGL2 Atlas flying around the A2A Citadel monument.

---

## 4. Tailored Reddit Launch Posts (Do NOT Cross-Post Identical Text)

Space these across 4–5 days so each community gets genuine engagement and replies:

- **`r/rust`** — Title: *`StateSet iCommerce: An embedded Rust commerce & ERP engine (SQLite/Postgres, 19µs stock lookups, 463µs orders, 128-bit exact Decimal, FIPS 204 ML-DSA-65)`*
  - Focus on: Layered workspace architecture (`stateset-primitives` → `stateset-core` → `stateset-db` → `stateset-embedded`), MSRV 1.85, zero-float `rust_decimal`, Criterion benchmark provenance, napi-rs + PyO3 bindings, `trust-foundation.md` honesty.
- **`r/mcp`** — Title: *`Built a local-first MCP commerce server (stdio + stateless Streamable HTTP 2026-07-28) with preview-by-default & operator-owned Trust Kernel policies`*
  - Focus on: Why preview-by-default matters for MCP, stability-tiered profiles (`core` / `checkout` / `finance` / `operations` / `all`), 1-click Cursor/VS Code/Claude Code install, zero API keys.
- **`r/ClaudeAI`** — Title: *`Give Claude Code / Claude Desktop a full local SQLite e-commerce store + Trust Kernel in 1 command (zero API keys)`*
  - Focus on: `claude mcp add stateset -- npx -y -p @stateset/cli stateset-mcp --db ./store.db`, `.mcpb` manifest, how `--apply` + operator policy prevents rogue refunds/overspends.
- **`r/LocalLLaMA`** — Title: *`Airplane-mode AI commerce: Run an entire e-commerce + ERP backend inside 1 SQLite file with local models (0 cloud APIs)`*
  - Focus on: Offline-first local execution, Ollama/local-LLM compatibility, CI-tested with network unplugged (`offline-agent.yml`), zero cloud telemetry.
- **`r/selfhosted`** — Title: *`StateSet iCommerce – Open-source, self-hosted "SQLite of Commerce" (migrate Shopify CSV exports into 1 local file + Studio UI, MIT/Apache-2.0)`*
  - Focus on: Escaping Shopify SaaS lock-in, single-file backup (`cp store.db`), `stateset-migrate shopify`, `stateset-studio` local inspector, optional PostgreSQL backend.
- **`r/SideProject`** — Title: *`Try to bankrupt our autonomous AI store agent (interactive browser Red-Team lab + open-source embedded Rust commerce engine)`*
  - Focus on: Lead directly with the interactive browser game (`https://stateset.github.io/stateset-icommerce/`), ask people to try to break it!

---

## 5. MCP Ecosystem & Awesome-List PR Submissions

Submit clean, single-line PRs (matching each repo's exact formatting rules) within 48 hours of launch:

| Directory / Repo | Entry Angle |
| --- | --- |
| **Official MCP Registry** (`registry.modelcontextprotocol.io`) | Publish `server.json` (`io.github.stateset/icommerce`) |
| **Smithery / Glama / PulseMCP** | Register `@stateset/cli` (`stateset-mcp` stdio + `stateset-mcp-http` Streamable HTTP) |
| **Anthropic Desktop Extensions (`.mcpb`)** | Package & submit `extensions/mcpb/manifest.json` |
| **`punkpeye/awesome-mcp-servers`** | Category: Finance / Commerce — highlight preview-by-default + local SQLite + zero API keys |
| **`rust-unofficial/awesome-rust`** | Category: Applications / E-commerce / Finance |
| **`planetscale/awesome-sqlite` / `awesome-local-first`** | "The SQLite of commerce — full embedded commerce & ERP engine in Rust" |
| **`awesome-selfhosted/awesome-selfhosted`** | E-commerce section (MIT OR Apache-2.0, Rust/SQLite/PostgreSQL) |
| **`e2b-dev/awesome-ai-agents`** | Agent commerce kernel + MCP + OpenAI / Vercel AI / LangChain / CrewAI / AutoGen adapters |

---

## 6. 14-Day Compounding Viral Stunt Calendar

| Day | Action | Viral Mechanism |
| --- | --- | --- |
| **Day 1** | Enable GitHub Pages + publish `@stateset/cli` with `stateset-demo` + update GitHub About/Topics/Social Preview | Zero-friction landing page & live browser lab ready |
| **Day 2** | **Show HN** (09:00 AM ET) + **X Mega-Thread** (09:15 AM ET) with 35s `stateset-demo` video | Dual-channel launch spike; stay glued to HN comments for 6 hours |
| **Day 3** | Submit to **Official MCP Registry, Smithery, Glama, PulseMCP** + 5 Awesome-List PRs | Permanent evergreen discovery & SEO |
| **Day 4** | **`r/rust` deep technical post** + reply to every architecture/benchmark question | High-intent GitHub stars & contributors |
| **Day 5** | **Video 1 ("Airplane Mode Commerce")** on X, LinkedIn, YouTube Shorts | Visual proof stunt — high quote-tweet rate |
| **Day 6** | **`r/mcp` + `r/ClaudeAI`** posts featuring 1-click Cursor / VS Code / Claude Code setup | Direct MCP installs & daily active devs |
| **Day 7** | **"Laptop Benchmark Challenge"** thread on X (`npm run bench:laptop -- --share`) | Developers love flexing M4 Max / Threadripper / Raspberry Pi numbers |
| **Day 8** | **Video 2 ("Prompt-Injecting Our Own AI Store Agent")** + open a pinned GitHub Discussion: *"Red-Team the Trust Kernel — Find a Policy Bypass"* | Security & AI engineers love trying to break guardrails |
| **Day 9** | **`r/selfhosted` + Video 3 ("Shopify Plus → 1 SQLite File in 45s")** | Hits founder/merchant pain point directly |
| **Day 10** | **`r/LocalLLaMA`** post: local Ollama/Llama agent running an offline store | Local-AI community shares local-first gems aggressively |
| **Day 11** | Execute the **partner outreach sequence** in `icp-spec/outreach/README.md` (Coinbase x402, Circle, Anthropic MCP, Stripe ACP, Shopify, OpenAI) — now backed by fresh GitHub traction & live playground links | Converts open-source buzz into ecosystem partnerships |
| **Day 12** | **Video 4 ("5 AI Agents Negotiating on a Signed Board" + 3D WebGL2 Atlas flythrough)** | High visual novelty ("how did you build a zero-dep WebGL2 PBR atlas?!") |
| **Day 13** | Write a **technical post-mortem / deep-dive blog post** (*"How We Built a 19µs Embedded Commerce Engine in Rust With Zero Floating-Point Money"*) and submit to HN + Lobsters + `This Week in Rust` | Second wave of HN/Rust traffic |
| **Day 14** | Publish **"Week 2 Community Release"** highlighting community benchmark records, PRs merged, and top requested adapters | Shows living momentum — turns drive-by stars into adopters |
