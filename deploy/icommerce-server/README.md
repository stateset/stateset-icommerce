# Self-Hosted StateSet iCommerce Server (Docker + Tailscale)

Deploy an always-on StateSet iCommerce server on any Linux VPS, Hetzner box,
Fly.io machine, or home NAS with persistent SQLite storage, strict kernel
governance, automated hot SQLite backups, and optional private Tailscale HTTPS
(zero open public firewall ports).

## 1. Configure

```bash
cd deploy/icommerce-server
cp .env.example .env
# Review `.env` and set `STATESET_APPLY=true` when ready to allow governed writes.
```

## 2. Start

Local loopback only (`http://127.0.0.1:3847`):

```bash
docker compose up -d --build
```

With private Tailscale HTTPS (`https://stateset-store.<tailnet>.ts.net`):

```bash
# Set TS_AUTHKEY and STATESET_PUBLIC_URL in `.env`, then:
docker compose --profile tailscale up -d --build
```

With **both** private Tailscale HTTPS (Dashboard `/`, Retail POS `/pos`, iPhone Console, MCP `/mcp`) **and** a public custom-domain storefront (`https://shop.yourbrand.com` via automatic Caddy Let's Encrypt TLS):

```bash
# Set TS_AUTHKEY, STATESET_PUBLIC_URL, and STOREFRONT_DOMAIN=shop.yourbrand.com in `.env`:
docker compose --profile tailscale --profile public-https up -d --build
```

Caddy (`Caddyfile`) enforces a strict public allowlist: only `/shop`, `/shop/p/*`, `/media/*`, `/api/storefront/*`, `/api/webhooks/*`, `/sitemap.xml`, `/robots.txt`, `/.well-known/agent-commerce.json`, and `/health` are reachable publicly; all admin, POS, and MCP endpoints return `403` on the public domain and remain private to your tailnet.

### 1-Click Cloud / VPS Launch

- **Fly.io** (set `STATESET_REGION=dach|india|latam|japan|mena|...` or `STATESET_DEMO_GLOBAL=true`):
  ```bash
  fly launch --config deploy/icommerce-server/fly.toml --no-deploy
  fly volumes create icommerce_data --size 5 --region iad
  fly secrets set STATESET_SERVER_TOKEN="$(openssl rand -hex 24)"
  fly deploy --config deploy/icommerce-server/fly.toml
  ```
- **Railway**: Point Railway at this repository — `deploy/icommerce-server/railway.json` configures the Dockerfile build and `/health` check automatically. Attach a volume mounted at `/data` and set `STATESET_REGION` (e.g. `latam`, `india`, `dach`, `japan`, `mena`).
- **Render**: Import `deploy/icommerce-server/render.yaml` as a Blueprint (includes a 5 GB persistent `/data` disk, `/health` check, `STATESET_REGION`, and auto-generated `STATESET_SERVER_TOKEN`).
- **Linux VPS bootstrapper** (Docker + Caddy Let's Encrypt):
  ```bash
  STORE_NAME="My Store" STOREFRONT_DOMAIN="shop.yourbrand.com" bash deploy/icommerce-server/install.sh
  ```

On first boot with `STATESET_STRICT=true`, the entrypoint automatically runs
`stateset-server init --strict` to create operator-owned mode-`0600` kernel
policy and principal files under `/data/state/kernel/` and applies your
exact-decimal spend caps.

## 3. Pair Your iPhone & Inspect Health

```bash
# Print a one-time QR code + deep link for StateSet Console Mobile
docker compose exec icommerce-server stateset-server pair --label "iPhone Console"

# Verify SQLite, strict kernel governance, MCP, backups, and policy caps
docker compose exec icommerce-server stateset-server doctor

# Take an on-demand hot SQLite backup
docker compose exec icommerce-server stateset-server backup
```

## 4. Security Posture

- Runs as non-root `node` with a read-only root filesystem, `cap_drop: [ALL]`,
  and `no-new-privileges:true`.
- Writes stay preview-only (`STATESET_APPLY=false`) until explicitly enabled.
- Strict kernel governance (`STATESET_STRICT=true`) restricts `/mcp` agents to
  policy-authorized governed writes with refund approval enabled by default.
- Tailscale Serve keeps `AllowFunnel: false` so your store stays private to your
  tailnet with real Let's Encrypt TLS trusted by iOS.
