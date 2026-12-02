# Unified Personal Agent Deployment Kit (Meta Muse + Instinct + Poppy v1.0)

Deploy **one HTTPS domain** that serves **Meta Muse** (OpenAPI 3.1 + embedded OAuth 2.0 PKCE/DPoP + Poppy v1.0), **Instinct** (Stateless Streamable HTTP MCP 2026-07-28), and `schema.org/Product` JSON-LD over a shared embedded SQLite store — scoring **100/100 (Grade A+)** on `stateset-poppy-check` out of the box.

> **Safety default:** Writes are preview-only until you mount operator-owned `kernel-policy.json` and `kernel-principal.json` and opt into `--apply`, `--kernel-policy`, `--kernel-principal`, and `--kernel-store-id`.

---

## Option A — 1-Click Single-Port Cloud Deploy (Fly.io, Render, Cloud Run, Docker)

[`sandbox-gateway.mjs`](sandbox-gateway.mjs) supervises `stateset-mcp-http` + `stateset-muse` on internal loopback ports behind a single public `$PORT` (default `8080`) and serves a JSON-LD storefront landing page at `/`.

### Verify Locally First (Zero Docker Needed)

```bash
node cli/deploy/personal-agents/sandbox-gateway.mjs --self-test
# -> SANDBOX GATEWAY SELF-TEST: PASS (score=100/100 A+, mcpTools=210, openapi=3.1.0)
```

### Deploy on Fly.io

```bash
cd cli/deploy/personal-agents
fly launch --copy-config --no-deploy
fly secrets set SANDBOX_API_KEY="$(openssl rand -hex 24)"
# Update PUBLIC_URL in fly.toml to https://<your-app>.fly.dev, then:
fly deploy
```

### Deploy on Render

Point Render Blueprints at [`render.yaml`](render.yaml) (it auto-generates `SANDBOX_API_KEY` and builds [`Dockerfile`](Dockerfile)). Set `PUBLIC_URL` to your `https://<service>.onrender.com` URL.

### Run Locally with Docker

```bash
cd cli/deploy/personal-agents
docker build -t stateset-personal-agent-sandbox .
docker run --rm -p 8080:8080 \
  -e SANDBOX_API_KEY="$(openssl rand -hex 24)" \
  stateset-personal-agent-sandbox
```

---

## Option B — Self-Hosted VPS with Automatic Caddy HTTPS (`docker-compose.yml`)

### 1. Create Private API Key Files (Never Commit)

```bash
mkdir -p secrets
node -e "const c=require('crypto'),f=require('fs'); for (const n of ['muse-keys.txt','mcp-keys.txt']) f.writeFileSync('secrets/'+n, c.randomBytes(32).toString('hex')+'\n', {mode:0o600});"
```

### 2. Configure Your Domain & Launch

Edit [`Caddyfile`](Caddyfile) to replace `commerce.example.com` with your real domain, then launch:

```bash
PUBLIC_URL=https://commerce.yourdomain.com \
STORE_HOST=commerce.yourdomain.com \
STORE_NAME="Your Store Name" \
docker compose up -d
```

---

## Verify Your Live Endpoint & Generate a README Badge

```bash
npx -y -p @stateset/cli stateset-poppy-check https://commerce.yourdomain.com \
  --min-score 95 \
  --badge ./poppy-badge.svg \
  --share
```

Verified endpoints on one origin:
- `GET /` — Landing summary + `schema.org/Product` JSON-LD
- `GET /.well-known/poppy.json` — Personal Agent Protocol v1.0 manifest advertising both `openapi` and `mcp`
- `GET /.well-known/oauth-authorization-server` · `/.well-known/oauth-protected-resource` · `/.well-known/jwks.json` — RFC 8414 / RFC 9728 / Ed25519 JWKS
- `POST /mcp` — Stateless Streamable HTTP MCP (2026-07-28) for Instinct (`app.instinct.com/workspace`)
- `GET /openapi.json` · `/oauth/authorize` · `/oauth/token` · `/v1/tools/*` — Meta Muse (`muse.ai/platform`) with PKCE S256 + RFC 9449 DPoP
