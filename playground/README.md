# StateSet iCommerce Interactive Playground

Zero-dependency, static-hostable interactive web lab for **StateSet iCommerce** ("The SQLite of Commerce"):

1. **Red-Team the Trust Kernel** — Try prompt injection, double-spend replay, inventory oversell, cross-tenant escalation, and silent 1-cent audit tampering against an operator-governed budget & real Web Crypto `sha256-jcs-v1` receipt chain.
2. **Offline Receipt & Audit Verifier** — Runs the exact `sha256-jcs-v1` verification algorithm from `cli/bin/stateset-verify.js` in the browser via Web Crypto API. Paste any real exported `KernelAudit` bundle or tamper 1 cent to watch the chain break immediately.
3. **Shopify → SQLite Calculator** — Estimate annual SaaS + app savings and compare measured local mutation latency against hosted APIs.
4. **1-Click MCP & SDK Config Generator** — Instant configs + Cursor / VS Code deep links for Claude Code, Cursor, VS Code, Claude Desktop, MCP Streamable HTTP, OpenAI SDK, Vercel AI SDK, Node.js, Python, and Rust.

## Run Locally

```bash
npm run playground
# Open http://127.0.0.1:4174
# 3D Architecture Atlas is mounted at http://127.0.0.1:4174/atlas/
```

## Deploy

Published automatically to GitHub Pages via `.github/workflows/pages.yml` alongside the WebGL2 3D Architecture Atlas at `/atlas/`.
