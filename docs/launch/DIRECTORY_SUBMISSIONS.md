# Directory, Product Hunt & Awesome-List Submission Kit

Ready-to-paste submissions for every high-leverage open-source, MCP, Rust, and developer discovery channel.

---

## 1. Product Hunt Launch Listing

- **Product Name:** `StateSet iCommerce`
- **Tagline (59 chars):** `The SQLite of commerce — embedded Rust engine for AI agents`
- **Website URL:** `https://stateset.github.io/stateset-icommerce/`
- **GitHub URL:** `https://github.com/stateset/stateset-icommerce`
- **Pricing:** `Free / Open Source (MIT OR Apache-2.0)`
- **Topics:** `Developer Tools`, `Open Source`, `Artificial Intelligence`, `E-Commerce`, `Rust`

### Short Description (252 chars)
> Run a complete commerce, fulfillment, and double-entry finance engine inside your process against a single SQLite file (or Postgres). Built for autonomous AI agents with deny-by-default budgets, exact 128-bit decimal math, MCP native, and offline SHA-256 receipts.

### Gallery Slides (Upload Assets Already Rendered in Repo!)
1. **Slide 1 (Video):** `docs/launch/media/stateset-demo-clip.mp4` — 18s live animated demo showing 19 µs benchmarks, 3 blocked rogue AI attacks, and 1¢ tamper detection.
2. **Slide 2 (Hero Card):** `docs/assets/social-preview.png` (`1280×640`)
3. **Slide 3 (Terminal Proof):** `docs/assets/terminal-demo.png` (`1280×720`)
4. **Slide 4 (Measured Benchmarks):** `docs/assets/benchmarks-chart.png` (`1280×440`)
5. **Slide 5 (Interactive Red-Team & Verifier Screenshots):** `docs/launch/media/playground-redteam.png` & `docs/launch/media/playground-verifier.png` (high-DPI live Chromium captures)
6. **Slide 6 (Instinct & Meta Muse Poppy Lab + 3D WebGL2 Atlas):** `docs/launch/media/playground-poppy-lab.png` & `docs/launch/media/playground-3d-atlas.png` + `docs/launch/media/poppy-instinct-muse-clip.mp4`

### Maker's First Comment (Paste Immediately at 12:01 AM PT Launch)
> Hey Product Hunt! 👋
>
> We built **StateSet iCommerce** because wiring AI agents to commerce today feels broken: you hand an LLM a hosted SaaS API key, put spending limits in a system prompt, suffer 250ms network round-trips and rate limits, and end up with logs you can't independently audit.
>
> StateSet iCommerce is **the SQLite of commerce** — written in Rust with native Node.js & Python bindings, zero external services, and zero API keys:
> - **Sub-millisecond local speed:** `19 µs` stock lookups, `463 µs` order writes, `12.5 ns` exact 128-bit decimal arithmetic (zero floats).
> - **Deny-by-default Trust Kernel:** Writes are preview-only by default. Operator-owned policies & atomic hard budgets stop prompt-injected refunds, oversells, and double-spend replays.
> - **Offline cryptographic proof:** Every governed action seals into a canonical `sha256-jcs-v1` audit chain verifiable offline with zero dependencies (`stateset-verify`).
> - **Zero-friction adoption:** 1-command MCP installer for Cursor, Claude Desktop, VS Code, Windsurf & Codex (`stateset-install-mcp`), plus a 60-second Shopify CSV → SQLite migrator (`stateset-migrate shopify`).
>
> Try breaking the AI agent right in your browser (no signup) or run `npx -y -p @stateset/cli stateset-demo` in your terminal — would love your feedback and red-team attempts!

---

## 2. Official MCP Registry & MCP Directories

### Official MCP Registry (`registry.modelcontextprotocol.io`)
Your manifest is already present and version-synced at [`server.json`](../../server.json) (`io.github.stateset/icommerce`).
Publish using the official `mcp-publisher` CLI:
```bash
mcp-publisher login github
mcp-publisher publish
```

### Smithery / Glama / PulseMCP Submission Copy
- **Name:** `StateSet iCommerce`
- **Package:** `@stateset/cli` (`npx -y -p @stateset/cli stateset-mcp --db ./store.db --profile core`)
- **HTTP Transport:** `stateset-mcp-http` (Stateless Streamable HTTP, protocol `2026-07-28`)
- **Summary:** `Embedded Rust + SQLite commerce & ERP engine for AI agents. Preview-only writes by default, deny-by-default Trust Kernel budgets, exact decimal money, and offline SHA-256 audit bundles. Zero API keys.`
- **Categories:** `Commerce`, `Finance`, `Databases`, `Developer Tools`

### Claude Desktop Extension (`.mcpb`)
Manifest ready at [`extensions/mcpb/manifest.json`](../../extensions/mcpb/manifest.json). Build and verify the `.mcpb` archive in 1 command:
```bash
node scripts/launch/build-mcpb.mjs --out ./dist/stateset-icommerce.mcpb
```

---

## 3. Awesome-List PR One-Liners (Copy-Paste Exactly)

### `punkpeye/awesome-mcp-servers` (Section: Finance & Fintech / Commerce)
```markdown
- [stateset/stateset-icommerce](https://github.com/stateset/stateset-icommerce) 📇 🏠 🦀 - Embedded Rust + SQLite commerce & ERP engine ("the SQLite of commerce") with stdio + stateless Streamable HTTP MCP, preview-only writes by default, deny-by-default agent budgets, and offline SHA-256 receipts. Zero API keys.
```

### `rust-unofficial/awesome-rust` (Section: Applications / Business & E-commerce)
```markdown
* [stateset-icommerce](https://github.com/stateset/stateset-icommerce) - Embedded commerce & ERP engine ("the SQLite of commerce") with SQLite/PostgreSQL backends, 128-bit exact decimal money, deny-by-default AI agent Trust Kernel, offline SHA-256 audit chains, and optional FIPS 203/204 post-quantum crypto.
```

### `awesome-selfhosted/awesome-selfhosted` (Section: E-commerce)
```markdown
- [StateSet iCommerce](https://github.com/stateset/stateset-icommerce) - Local-first embedded commerce & ERP runtime ("the SQLite of commerce") with single-file SQLite or PostgreSQL storage, Shopify CSV migration, local Studio inspector, storefront generator, and AI MCP server. ([Demo](https://stateset.github.io/stateset-icommerce/), [Source Code](https://github.com/stateset/stateset-icommerce)) `MIT/Apache-2.0` `Rust/Node.js`
```

### `planetscale/awesome-sqlite` / `awesome-local-first`
```markdown
- [StateSet iCommerce](https://github.com/stateset/stateset-icommerce) - The SQLite of commerce: a full Rust commerce, inventory, fulfillment, and double-entry finance engine running in-process against a single SQLite file with offline-verified SHA-256 receipts.
```

### `e2b-dev/awesome-ai-agents`
```markdown
- [StateSet iCommerce](https://github.com/stateset/stateset-icommerce) - Embedded Rust commerce engine and deny-by-default Trust Kernel for autonomous AI agents (MCP, OpenAI, Vercel AI SDK, LangChain, CrewAI, AutoGen, A2A, x402) with exact decimal budgets and offline tamper-evident receipts.
```

---

## 4. This Week in Rust (`this-week-in-rust`) PR Snippet

File under **Project/Tooling Updates** in the next weekly draft PR on `rust-lang/this-week-in-rust`:
```markdown
* [StateSet iCommerce: Building a 19µs embedded Rust commerce & ERP engine with 128-bit decimal budgets and offline SHA-256 receipts](https://github.com/stateset/stateset-icommerce)
```

---

## 5. Meta Muse (`muse.ai/platform`) & Instinct (`app.instinct.com/workspace`) Personal-Agent Rollout

1. **Deploy the public preview-only sandbox in 1 command** (scores **100/100 Grade A+** on `stateset-poppy-check`):
   - **Fly.io:** `cd cli/deploy/personal-agents && fly launch --copy-config --no-deploy && fly secrets set SANDBOX_API_KEY="$(openssl rand -hex 24)" && fly deploy`
   - **Render:** Point Render Blueprints at [`cli/deploy/personal-agents/render.yaml`](../../cli/deploy/personal-agents/render.yaml)
   - **VPS + Caddy HTTPS:** [`cli/deploy/personal-agents/docker-compose.yml`](../../cli/deploy/personal-agents/docker-compose.yml)
   - **Local self-test:** `node cli/deploy/personal-agents/sandbox-gateway.mjs --self-test`

2. **Verify 100/100 A+ & mint the embeddable README SVG badge:**
   ```bash
   npx -y -p @stateset/cli stateset-poppy-check https://<your-sandbox-domain> \
     --min-score 95 \
     --badge ./poppy-badge.svg \
     --share
   ```

3. **Connect Instinct (`app.instinct.com/workspace`):**
   - Remote MCP URL: `https://<your-sandbox-domain>/mcp` (Streamable HTTP `2026-07-28`)
   - Auth: `Authorization: Bearer <SANDBOX_API_KEY>` or OAuth 2.0 PKCE + DPoP (`/.well-known/oauth-authorization-server`)
   - Discovery: `https://<your-sandbox-domain>/.well-known/poppy.json`

4. **Submit Meta Muse Connector (`muse.ai/platform`):**
   - Fill `publicOrigin`, `reviewerAccessInstructions`, `supportUrl`, `privacyPolicyUrl`, and `termsUrl` in [`cli/deploy/muse/submission.example.json`](../../cli/deploy/muse/submission.example.json)
   - OpenAPI 3.1: `https://<your-sandbox-domain>/openapi.json`
   - OAuth 2.0 PKCE + RFC 9449 DPoP: `https://<your-sandbox-domain>/.well-known/oauth-authorization-server`
   - Poppy v1.0: `https://<your-sandbox-domain>/.well-known/poppy.json`

5. **Viral Merchant Badge & Self-Healing Upgrade Loop:**
   - Share [`examples/github-action-poppy-check/poppy-check.yml`](../../examples/github-action-poppy-check/poppy-check.yml) and Tab 06 of the Interactive Playground (`https://stateset.github.io/stateset-icommerce/#poppy`) so merchants audit their own storefronts, run `stateset-poppy-check <url> --fix ./poppy-kit` to generate a tailored 7-file 100/100 kit, enforce `--min-score 80`, and embed the Poppy v1.0 SVG badge linking back to StateSet iCommerce.

