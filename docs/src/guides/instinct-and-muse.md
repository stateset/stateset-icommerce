# Instinct & Meta Muse Integration (Personal Agent Protocol / Poppy v1.0)

Personal AI agents such as **Meta Muse** and **Instinct** act directly on behalf
of merchants and shoppers. StateSet iCommerce integrates with both through three
open, standard surfaces built directly into the CLI and storefront generator:

1. **Personal Agent Protocol (Poppy v1.0) discovery** at `GET /.well-known/poppy.json`
2. **Stateless Streamable HTTP MCP (2026-07-28)** via `stateset-mcp-http` and **OpenAPI 3.1** via `stateset-muse`
3. **RFC 9728 OAuth Protected Resource metadata** (`/.well-known/oauth-protected-resource`) + **RFC 9449 DPoP** proof verification + **Stripe Link & `schema.org/Product` JSON-LD** in `create-stateset-app`

Writes remain **preview-only by default** everywhere until the operator enables
`--apply` alongside operator-owned kernel policy and principal files.

---

## 1. Merchant Operator Mode — Connect Instinct (Remote MCP)

Instinct supports remote **Streamable HTTP MCP** servers with Bearer token auth
configured in `app.instinct.com/workspace`.

```bash
# 1. Create a strong private API key file (mode 0600)
node -e "require('fs').writeFileSync('/run/secrets/stateset-mcp-keys.txt', require('crypto').randomBytes(32).toString('hex') + '\n', { mode: 0o600 })"

# 2. Boot stateless Streamable HTTP MCP + /.well-known/poppy.json + embedded OAuth PKCE/DPoP behind HTTPS
npx -y -p @stateset/cli stateset-mcp-http \
  --host 0.0.0.0 --port 8090 \
  --db /data/store.db \
  --profile core \
  --public-url https://commerce.example.com \
  --store-name "Acme Robotics" \
  --allowed-host commerce.example.com \
  --enable-oauth \
  --require-dpop \
  --api-key-file /run/secrets/stateset-mcp-keys.txt
```

When `--enable-oauth` is set on `stateset-mcp-http`, it automatically serves RFC
9728 (`/.well-known/oauth-protected-resource`), RFC 8414
(`/.well-known/oauth-authorization-server`), `/.well-known/jwks.json`, the
CSP-hardened browser consent screen (`GET/POST /oauth/authorize`), and
`POST /oauth/token` / `POST /oauth/revoke` with PKCE S256 + RFC 9449 DPoP
sender-constrained binding — zero external IdP required. You can also launch a
local seeded stack (SQLite + OAuth/DPoP MCP HTTP + StateSet Studio with Poppy
& offline audit bundle inspection) in one command:

```bash
npx -y -p @stateset/cli stateset-dev --enable-oauth --require-dpop
```

To print the exact setup summary for your hostname at any time:

```bash
npx -y -p @stateset/cli stateset-install-mcp --client instinct --public-url https://commerce.example.com
```

Add `https://commerce.example.com/mcp` with `Authorization: Bearer <your-key>`
in Instinct's workspace settings. You can then text Instinct via iMessage or
WhatsApp to check inventory, summarize sales, or preview refunds without
exposing raw write authority. To enable governed mutations, add `--apply` with
`--kernel-policy`, `--kernel-principal`, and `--kernel-store-id`.

---

## 2. Merchant Operator Mode — Connect Meta Muse (OpenAPI 3.1 + Poppy v1.0 + DPoP)

`stateset-muse` exposes an allowlisted OpenAPI 3.1 service, `/.well-known/poppy.json`,
an **embedded zero-dependency OAuth 2.0 PKCE (S256) + RFC 9449 DPoP token broker**
(`--enable-oauth`), RFC 9728 / RFC 8414 discovery, and JWKS:

```bash
npx -y -p @stateset/cli stateset-muse \
  --host 0.0.0.0 --port 8092 \
  --db /data/store.db \
  --public-url https://commerce.example.com \
  --store-name "Acme Robotics" \
  --mcp-url https://mcp.example.com/mcp \
  --enable-oauth \
  --require-dpop \
  --api-key-file /run/secrets/muse-keys.txt
```

Endpoints served automatically:

| Endpoint | Auth | Purpose |
| --- | --- | --- |
| `GET /.well-known/poppy.json` | Public | Personal Agent Protocol v1.0 discovery manifest |
| `GET /.well-known/oauth-protected-resource` | Public | RFC 9728 OAuth 2.0 metadata |
| `GET /.well-known/oauth-authorization-server` | Public | RFC 8414 Authorization Server metadata (when `--enable-oauth`) |
| `GET /.well-known/jwks.json` | Public | Ed25519 public signing key for verifying access tokens |
| `GET/POST /oauth/authorize` | Operator Key + CSRF | Browser OAuth 2.0 consent & scope approval screen (`X-Frame-Options: DENY`) |
| `POST /oauth/token` · `POST /oauth/revoke` | PKCE + DPoP | Exchange single-use PKCE auth codes for DPoP-bound JWTs / revoke tokens |
| `GET /openapi.json` | Public / Scoped Auth | OpenAPI 3.1 schema for allowlisted tools |
| `GET /v1/tools` | Bearer or DPoP JWT | Tool catalog with preview flags |
| `POST /v1/tools/<name>` | Bearer or DPoP JWT | Execute one allowlisted tool (`Idempotency-Key` required on writes) |

For a single-command production stack running **both** `stateset-muse` and
`stateset-mcp-http` behind automatic Caddy HTTPS on one domain, see
[`cli/deploy/personal-agents/`](../../../cli/deploy/personal-agents/README.md).

## 2b. Audit Any Store for Meta Muse & Instinct Readiness (`stateset-poppy-check`)

Check your own store (or any domain) in 1 second:

```bash
npx -y -p @stateset/cli stateset-poppy-check https://commerce.example.com
# Add --share for a concise scorecard or --self-test to verify locally (100/100 A+)
```

See [Meta Muse Connector](meta-muse-connector.md) and
[`cli/deploy/muse/`](../../../cli/deploy/muse/README.md) for Caddy HTTPS, systemd,
smoke checks, and Muse directory review preparation.

---

## 3. Consumer Shopping Mode — Make Any Storefront Shoppable by Instinct & Muse

Every Next.js storefront scaffolded with `npm create stateset-app@latest` now
ships built-in personal-agent discoverability:

- **`GET /.well-known/poppy.json`** (`app/.well-known/poppy.json/route.ts`) —
  declares the store's domain, signed-out browsing support, catalog API
  (`/api/products`), checkout URL (`/checkout`), optional companion MCP/OpenAPI
  endpoints, and Trust Kernel guarantees (`decimal-128`, `sha256-jcs-v1`).
- **`schema.org/Product` JSON-LD** on every product page (`/products/[slug]`) —
  provides exact decimal prices and SKU availability to personal-agent cloud
  browsers without fragile DOM scraping.
- **Stripe Link support** — set `STATESET_STRIPE_LINK_ENABLED=true` in your
  storefront environment to enable `['card', 'link']` in Stripe Checkout sessions
  for tokenized one-click personal-agent checkout.

### Storefront Environment Variables

```env
NEXT_PUBLIC_SITE_URL=https://store.example.com
NEXT_PUBLIC_STORE_NAME="Acme Robotics"
STATESET_STRIPE_LINK_ENABLED=true
STATESET_MCP_PUBLIC_URL=https://mcp.example.com/mcp
STATESET_OPENAPI_PUBLIC_URL=https://muse.example.com/openapi.json
STATESET_OAUTH_ISSUER=https://auth.example.com
```

---

## Verify Locally

Run the live Meta Muse (OAuth Consent + PKCE + DPoP) + Instinct (Streamable HTTP MCP 2026-07-28) + `stateset-poppy-check` (100/100 A+) end-to-end demo:

```bash
npm run demo:personal-agents
```

Or run the full unit & integration suite (including native Rust `stateset-http`'s `GET /.well-known/poppy.json`):

```bash
node --test \
  cli/test/unit/poppy-protocol.test.js \
  cli/test/unit/oauth-broker.test.js \
  cli/test/unit/stateset-poppy-check.test.js \
  cli/test/unit/studio-poppy-audit.test.js \
  cli/test/integration/poppy-muse-instinct.test.js \
  cli/test/integration/oauth-muse-e2e.test.js \
  cli/test/integration/mcp-http-oauth-dpop.test.js \
  packages/create-stateset-app/test/poppy-discovery.test.js
cargo test -p stateset-http --lib poppy_manifest
```
