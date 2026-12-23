# StateSet iCommerce Examples

## Flagship Viral & Personal-Agent Demos (Run Locally in Seconds)

| Example                                                                     | What It Proves                                                                                               | Command                                                             |
| --------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------- |
| **[Single-File Store](./single-file-store/server.mjs)**                     | Full Rust + SQLite storefront, atomic stock, SHA-256 receipts, and **100/100 A+ Poppy v1.0** in 1 file       | `npm run demo:single-file-store`                                    |
| **[Personal Agent Commerce](./personal-agent-commerce/demo.mjs)**           | Live **Meta Muse** (OAuth 2.0 PKCE + DPoP) + **Instinct** (Streamable HTTP MCP 2026-07-28) + `100/100` Poppy | `npm run demo:personal-agents`                                      |
| **[Red-Team Trust Kernel CTF](./red-team-challenge/challenge.mjs)**         | 6 live attack invariants (prompt injection, oversell, double-spend, cross-tenant, tamper)                    | `npm run challenge:redteam`                                         |
| **[3-Second Laptop Benchmark](./benchmarks/laptop-bench.mjs)**              | Reproducible exact-decimal, stock, policy & order latency benchmark with `--share` card                      | `npm run bench:laptop`                                              |
| **[Universal Poppy Middleware](./poppy-middleware/README.md)**              | Zero-dep Express, Cloudflare Workers/Hono, FastAPI (ASGI) & Flask (WSGI) `100/100 A+` kit                    | `node examples/poppy-middleware/poppy-middleware.mjs --self-test`   |
| **[Python Offline Audit Verifier](./verify-python/verify_audit_bundle.py)** | Zero-dep Python stdlib `sha256-jcs-v1` verifier with byte-for-byte Node & browser parity                     | `python3 examples/verify-python/verify_audit_bundle.py --self-test` |
| **[CNSA 2.0 Strict Commerce](./cnsa2-strict-commerce/demo.mjs)**            | Full 48-byte `SHA-384` `ML-DSA-87` state proofs, 2-of-3 PQ quorum, PQ audit checkpoints & `100/100 A+` CBOM  | `npm run demo:cnsa2-strict`                                         |
| **[WebGL2 3D Architecture Atlas](./agentic-3d-atlas/index.html)**           | Zero-dependency PBR 3D visualization with 6 choreographed agentic commerce flows                             | `npm run viz:3d`                                                    |
| **[Portable Agent Skill](./agent-skill/SKILL.md)**                          | Drop-in `SKILL.md` for Claude Code, Cursor, Codex & Windsurf                                                 | Copy `examples/agent-skill/SKILL.md`                                |
| **[Superlogical Rex Blocks](./rex/README.md)**                              | Native Rex Lua module (`stateset.lua`), OSC 7501/7577 status/resume & multi-block layouts                    | `stateset-rex init --db ./store.db --apply`                         |
| **[GitHub Actions CI Gates](./github-action-poppy-check/poppy-check.yml)**  | Automated Poppy readiness (`--min-score 80 --badge`) & offline SHA-256 audit verification                    | Copy `.yml` from `github-action-*`                                  |

## Sequenced multi-agent marketplace

[`sequencer-marketplace/demo.mjs`](sequencer-marketplace/demo.mjs) demonstrates
five agents negotiating an RFQ and completing award, inventory reservation,
x402 settlement authorization, order creation, and an economic receipt over a
shared StateSet Sequencer event board. Every marketplace message is signed.
The reusable `@stateset/cli/marketplace` bridge turns accepted awards into
idempotent, policy-governed kernel commands. The demo can run against the real
sequencer or exercise the complete protocol locally with `--self-test`.

## Governed commerce journeys

[`governed-journeys/demo.mjs`](governed-journeys/demo.mjs) exercises operator-governed
selling, partial refund settlement, offline tamper-evident `KernelAudit` bundle
verification, and budgeted buying with simulated restart, aging-hold alerts,
unified operation inspection, and settlement reconciliation (`npm run test:governed-journeys`).

Complete examples, guides, and scripts for the embedded iCommerce engine.

## Documentation

| Guide                                                      | Description                                                                                    |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| **[CLI Reference](./cli-reference.md)**                    | Complete command reference (all commands, examples)                                            |
| **[Getting Started with Sync](./getting-started-sync.md)** | Full setup guide for CLI + Sequencer                                                           |
| **[Common Workflows](./workflows.md)**                     | Step-by-step guides (checkout, returns, inventory, etc.)                                       |
| **[Troubleshooting](./troubleshooting.md)**                | Solutions to common problems                                                                   |
| **`examples/agents/openai-embedded-toolkit.mjs`**          | Minimal embedded agent example using OpenAI-style JSON-schema tools                            |
| **`examples/agents/custom-framework-adapter.mjs`**         | Framework-neutral `{ name, description, schema, execute }` adapter surface for custom runtimes |
| **`examples/agents/framework-adapters.mjs`**               | Minimal Vercel AI and LangChain adapter example using the embedded toolkit                     |
| **`examples/python/agent_toolkit.py`**                     | Native Python agent-toolkit example for OpenAI-compatible and framework-neutral runtimes       |
| **`examples/python/openai_tools.py`**                      | Focused OpenAI-compatible Python example using `stateset_embedded.openai`                      |
| **`examples/python/generic_tools.py`**                     | Focused framework-neutral Python example using `stateset_embedded.generic`                     |
| **`examples/python/langchain_tools.py`**                   | Focused LangChain Python adapter example using `stateset_embedded.langchain`                   |
| **`examples/python/crewai_tools.py`**                      | Focused CrewAI Python adapter example using `stateset_embedded.crewai`                         |
| **`examples/python/autogen_tools.py`**                     | Focused AutoGen Python adapter example using `stateset_embedded.autogen`                       |
| **`examples/python/framework_adapters.py`**                | Native Python framework-module example for LangChain, CrewAI, and AutoGen-style runtimes       |
| **[`examples/agents/README.md`](./agents/README.md)**      | Runnable x402 agent demo flows: paid HTTP, local intents, and metered credits                  |

## Engine-First Examples

If you are trying to make the iCommerce engine the default commerce kernel for
agents, start here:

1. `examples/agents/openai-embedded-toolkit.mjs`
2. `examples/agents/custom-framework-adapter.mjs`
3. `examples/agents/framework-adapters.mjs`
4. `examples/python/agent_toolkit.py`
5. `examples/python/openai_tools.py`
6. `examples/python/generic_tools.py`
7. `examples/python/langchain_tools.py`
8. `examples/python/crewai_tools.py`
9. `examples/python/autogen_tools.py`
10. `examples/python/framework_adapters.py`

Those examples cover the primary adoption surfaces for agent frameworks:
OpenAI-style tool loops, framework-neutral adapters, native wrappers for
Vercel AI SDK and LangChain, direct JS helper modules under
`@stateset/embedded/openai`, `@stateset/embedded/generic`,
`@stateset/embedded/langchain`, and `@stateset/embedded/vercel-ai`, and direct Python helper modules for OpenAI,
framework-neutral runtimes, LangChain, CrewAI, and AutoGen over the
`stateset-embedded` binding.

When you run them inside this repository, they use workspace modules directly.
When you copy the snippets into an external app, the same examples resolve the
published `@stateset/embedded` helper subpaths such as
`@stateset/embedded/openai`, `@stateset/embedded/generic`,
`@stateset/embedded/langchain`, and `@stateset/embedded/vercel-ai`. Install
`@stateset/cli` alongside them for now so the advanced toolkit runtime is
available too.

## Scripts

| Script                    | Description                                             |
| ------------------------- | ------------------------------------------------------- |
| `setup-sync.sh`           | Automated setup (tenant, sync, keys)                    |
| `seed-demo-data.sh`       | Create demo data (10 customers, 20 products, 15 orders) |
| `verify-setup.sh`         | Verify all components work                              |
| `docker-compose.full.yml` | Full stack Docker setup                                 |

Quick start:

```bash
# Generate credentials first
export ADMIN_API_KEY=$(openssl rand -hex 32)
export POSTGRES_PASSWORD=$(openssl rand -hex 16)
export STATESET_TENANT_ID=$(uuidgen)
export STATESET_STORE_ID=$(uuidgen)

# Start services and setup
docker-compose -f docker-compose.full.yml up -d
./setup-sync.sh --api-key $ADMIN_API_KEY --tenant-id $STATESET_TENANT_ID --store-id $STATESET_STORE_ID
./seed-demo-data.sh && ./verify-setup.sh
```

## Language Examples

Complete examples in 9 programming languages, each showing the same workflow:

1. Initialize commerce engine
2. Create customers
3. Create products with variants
4. Set up inventory tracking
5. Create and process orders
6. Analytics and reporting

## Quick Start by Language

### Rust

```bash
cargo run --example basic_usage
```

### Node.js / JavaScript

```bash
cd examples/node
npm install @stateset/embedded
node basic_usage.js
```

### Python

```bash
cd examples/python
pip install stateset-embedded
python basic_usage.py
```

### Go

```bash
cd examples/go
# First build the Rust library
cargo build --release -p stateset-go
# Then run the example
go run basic_usage.go
```

### Kotlin

```bash
cd examples/kotlin
./gradlew run
# Or build a jar:
./gradlew jar
java -jar build/libs/kotlin-2.8.0.jar
```

### Swift

```bash
cd examples/swift
swift run
```

### C# / .NET

```bash
cd examples/dotnet
dotnet run
```

### Ruby

```bash
cd examples/ruby
gem install stateset_embedded
ruby basic_usage.rb
```

### Java

```bash
cd examples/java
# With Maven
mvn compile exec:java -Dexec.mainClass="com.stateset.examples.BasicUsage"
# Or compile manually
javac -d . -cp path/to/stateset-embedded-2.8.0.jar BasicUsage.java
java -cp .:path/to/stateset-embedded-2.8.0.jar com.stateset.examples.BasicUsage
```

## Example Output

All examples produce similar output:

```
=== StateSet iCommerce Example ===

✓ Commerce initialized

1. Creating customer...
   Created customer: Alice Smith (alice@example.com)

2. Creating products...
   Created product: Premium Widget (premium-widget)
   Created product: Super Gadget (super-gadget)

3. Setting up inventory...
   Created inventory for WIDGET-001 (100 units)
   Created inventory for GADGET-001 (50 units)
   Stock check WIDGET-001: 100 available

4. Creating order...
   Created order ORD-1234567890 (total: $109.97)

5. Processing order...
   Order status: confirmed
   Inventory adjusted
   Order shipped with tracking: TRACK123456

6. Final inventory check...
   WIDGET-001: 98 available (was 100)
   GADGET-001: 49 available (was 50)

7. Analytics...
   Revenue: $109.97
   Orders: 1
   AOV: $109.97

=== Summary ===
Customers: 1
Products: 2
Orders: 1

✓ Example completed successfully!
```

## What Each Example Demonstrates

| Feature            | Description                                              |
| ------------------ | -------------------------------------------------------- |
| **Initialization** | Create commerce instance with SQLite (in-memory or file) |
| **Customers**      | Create customer profiles with contact info               |
| **Products**       | Create products with SKUs, pricing, descriptions         |
| **Inventory**      | Track stock levels, create items, adjust quantities      |
| **Orders**         | Create orders with line items, process status changes    |
| **Fulfillment**    | Reserve inventory, ship orders with tracking             |
| **Analytics**      | Sales summaries, revenue metrics, order counts           |

## Platform Support

| Language | Platforms                      |
| -------- | ------------------------------ |
| Rust     | Linux, macOS, Windows          |
| Node.js  | Linux, macOS, Windows          |
| Python   | Linux, macOS, Windows          |
| Go       | Linux, macOS, Windows          |
| Kotlin   | Linux, macOS, Windows, Android |
| Swift    | Linux, macOS, iOS              |
| C#       | Linux, macOS, Windows          |
| Ruby     | Linux, macOS, Windows          |
| Java     | Linux, macOS, Windows, Android |

## Building from Source

If you want to build the native libraries from source:

```bash
# Build all default bindings
cargo build --release

# Build specific binding
cargo build --release -p stateset-go
cargo build --release -p stateset-kotlin
cargo build --release -p stateset-swift
cargo build --release -p stateset-dotnet
```

The native libraries will be in `target/release/`.

## CLI with Sequencer Sync

For setting up the CLI with the StateSet Sequencer for distributed, verifiable commerce operations:

**[Getting Started: CLI + Sequencer Sync](./getting-started-sync.md)**

Quick setup:

```bash
# 1. Start the sequencer
cd ~/stateset-sequencer && docker-compose up -d

# 2. Set up your credentials
export STATESET_API_KEY="your-api-key-here"
export STATESET_TENANT_ID=$(uuidgen)
export STATESET_STORE_ID=$(uuidgen)

# 3. Register tenant
curl -X POST http://localhost:8080/admin/tenants \
  -H "X-API-Key: $STATESET_API_KEY" \
  -H "Content-Type: application/json" \
  -d "{\"tenant_id\": \"$STATESET_TENANT_ID\", \"name\": \"my-store\"}"

# 4. Initialize sync
stateset-sync init \
  --sequencer-url http://localhost:8080 \
  --tenant-id $STATESET_TENANT_ID \
  --store-id $STATESET_STORE_ID \
  --api-key $STATESET_API_KEY \
  --db ./store.db

# 5. Generate and register keys
stateset-sync keys:generate
stateset-sync keys:register

# 6. Use the CLI
stateset --apply "create customer alice@example.com Alice Smith"
stateset-sync push
```

## Need Help?

- [Documentation](https://docs.stateset.com)
- [GitHub Issues](https://github.com/stateset/stateset-icommerce/issues)
- [Discord Community](https://discord.gg/stateset)
