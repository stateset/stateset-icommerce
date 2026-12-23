# StateSet iCommerce Server

Run `stateset-icommerce` as an always-on, self-hosted **agentic commerce server** (modeled after Rex's server/client architecture): one local process owns your `store.db`, agent harness, approvals queue, autonomous loops, and MCP tools — while your iPhone (`stateset-console-mobile`), AI agents (Claude Desktop, Cursor, A2A), and CLI attach as clients over private Tailscale HTTPS.

## Architecture

```
  iPhone (StateSet Console Mobile) ──┐
  Browser Operator Dashboard (`GET /`)┼──▶  stateset-server (1 port + optional Unix socket)
  Shoppers (`/shop`, `/shop/p/:sku`) ──┤       ├── /                    Zero-dep Operator Web Dashboard (CSP nonce)
  Retail Cashiers (`GET /pos`)       ──┤       ├── /shop, /shop/p/:sku  Global 8-lang RTL storefront, OTP account, cart recovery
  AI Agents (MCP / OpenAPI 3.1)      ──┤       ├── /pos                 Offline-resilient retail POS + Stripe Terminal
  CLI (`stateset-server -S ...`)     ──┘       ├── /media/*             Content-addressed first-party images (magic-byte verified)
                                               ├── /api/storefront/*    Headless API, OpenAPI 3.1.0, OTP portal, checkout, receipts
                                               ├── /.well-known/agent-commerce.json  AI & OpenAPI discovery manifest
                                               ├── /api/auth/*          Device pairing, rate-limited auth, tokens, /me
                                               ├── /api/ai/agent-chat   SSE streaming + Last-Event-ID resume
                                               ├── /api/chats*          Shared SQLite conversation history
                                               ├── /api/ai/escalation-* Approvals inbox + live tool gates
                                               ├── /api/autonomous/*    Loops, schedules, runs
                                               ├── /api/mobile/*        Attention, search, keyset records
                                               ├── /api/commerce/*      Live store snapshot + governed mutations
                                               ├── /api/webhooks/:src   HMAC-SHA256 verified inbound webhooks
                                               ├── /api/events          Unified server SSE event stream
                                               └── /mcp                 Streamable HTTP MCP server (strict kernel policy)
                                                      ▼
                                               SQLite (`store.db` + `server.db`) + local `/media` store
```

## Quick Start

### 1. Start the Server with Tailscale HTTPS

```bash
# Start a persistent background server exposed privately on your tailnet
stateset-server start --tailscale --apply --name "Studio Store"

# Verify status, local URL, and Tailscale HTTPS URL
stateset-server status
```

Tailscale Serve provisions a real Let's Encrypt certificate at `https://<machine>.<tailnet>.ts.net`, so iOS trusts the connection natively with zero open router ports or self-signed certificates.

### 2. Pair Your iPhone (`stateset-console-mobile`)

```bash
stateset-server pair --label "Dom's iPhone" --role admin
```

This prints:

- A scannable terminal **QR code** encoding `stateset-console://connect?server=https://...&code=...&name=...`
- A one-time **12-character pairing code** (`XXXX-XXXX-XXXX`, valid 10 minutes, single-use)

In **StateSet Console Mobile**:

1. Scan the QR code with the iPhone Camera (or tap **Connect server** on Sign-In or **Settings → Servers** and paste the link/code).
2. Review the verified server URL, latency, and capabilities.
3. Tap **Pair & Connect**.

The app exchanges the one-time code at `POST /api/auth/pair` for a revocable per-device bearer token stored in that server's isolated iOS SecureStore slot. You can switch freely between **StateSet Cloud** and multiple self-hosted iCommerce servers from **Settings → Servers**.

### 3. Attach AI Agents Over MCP

The same server exposes Streamable HTTP MCP at `https://<machine>.<tailnet>.ts.net/mcp` using the same paired principal tokens and `store.db`:

```json
{
  "mcpServers": {
    "stateset-studio": {
      "url": "https://<machine>.<tailnet>.ts.net/mcp",
      "headers": {
        "Authorization": "Bearer ss_srv_..."
      }
    }
  }
}
```

## Rex-Style CLI Reference

```bash
# Lifecycle
stateset-server run [options]              # Foreground server
stateset-server start [options]            # Detached background server
stateset-server stop                       # Stop local server
stateset-server status [--json]            # Health, store, Tailscale, and clients
stateset-server logs [-n 50] [-f]          # View or follow logs
stateset-server install [--tailscale]      # Install Linux systemd or macOS launchd service
stateset-server uninstall                  # Remove systemd or launchd user service
stateset-server doctor [--json]            # Run SQLite, kernel, MCP, Tailscale, & backup checks
stateset-server policy [show | set --maintenance on|off --max-refund 50.00 --max-credit 100.00 --max-gift-card 200.00]
stateset-server push [status | test]       # Inspect push relay health or send test push to paired iPhones
stateset-server metrics [--prometheus]     # Print live server & commerce metrics (JSON or Prometheus)
stateset-server backup [ls]                # Create a consistent hot SQLite backup or list backups
stateset-server restore <backup-id>        # Verify & restore a hot SQLite backup (while stopped)
stateset-server start --backup-interval-hours 6 --backup-retain 14   # Auto hot backups with pruning

# Pairing, Clients & Live Events
stateset-server pair [--label ...] [--role admin|operator|viewer|agent] [--ttl 600]
stateset-server mcp-config [--label "Claude Desktop"] [--role agent|operator]
stateset-server clients [ls | rotate <id> | revoke <id>]
stateset-server events [--session <id>] [--types escalation.created,loop.started] [--json]
stateset-server audit [-n 50] [--json]

# Shared Operations (CLI & iPhone stay live-synced)
stateset-server chat "Show delayed orders" [--chat <id>] [--json]
stateset-server approvals [ls | approve <id> | deny <id>] [--reason "..."]
stateset-server store [summary | analytics [--period last30days|all_time] | orders | shipments | carts | invoices | reviews | loyalty | returns | inventory | customers | products]
stateset-server store moderate-review <review-id> --status approved|rejected|flagged
stateset-server store adjust-points <loyalty-account-id> <delta> [--reason "VIP bonus"]
stateset-server store ship <order-id> [--tracking 1Z...]
stateset-server store create-shipment <order-id> [--carrier ups] [--tracking 1Z...]
stateset-server store deliver-shipment <shipment-id>
stateset-server store [cancel-cart | expire-cart] <cart-id>
stateset-server store create-invoice --customer <id> --name "Wholesale Crate" --price "120.00" --qty 5
stateset-server store [send-invoice | pay-invoice --amount "600.00" | void-invoice] <invoice-id>
stateset-server store cancel <order-id>
stateset-server store approve-return <return-id>
stateset-server store reject-return <return-id> [--reason "..."]
stateset-server store complete-return <return-id> [--disposition restock|damaged|discard]
stateset-server store create-product --name "Travel Mug" --sku "MUG-01" --price "24.99" --qty 50
stateset-server store create-customer --email "ada@example.com" --first "Ada" --last "Lovelace"
stateset-server store create-order --customer <customer-id> --sku "MUG-01" --qty 2 --price "24.99"
stateset-server store payments
stateset-server store record-payment <order-id> --amount "49.98"
stateset-server store refund-payment <payment-id> --amount "10.00" --reason "Partial goodwill credit"
stateset-server store promotions
stateset-server store create-promo --name "Summer 20%" --type percentage_off --value "20" --code "SUMMER20"
stateset-server store gift-cards
stateset-server store issue-gift-card --amount "50.00" --email "ada@example.com"
stateset-server store store-credits
stateset-server store issue-credit --customer <customer-id> --amount "25.00" --reason compensation
stateset-server store subscriptions
stateset-server store [pause-subscription | resume-subscription | cancel-subscription] <sub-id>
stateset-server store export [orders | inventory | customers | returns | payments | shipments | carts | invoices] > export.csv
stateset-server store adjust <sku> <delta> [--reason "Cycle count"]
stateset-server store activate-product <product-id>
stateset-server store archive-product <product-id>
stateset-server events [--recent] [--types commerce,escalation]
stateset-server webhooks [ls | add <source> [--secret <sec>] [--auto-task "..."] [--reconcile] | remove <source>]
stateset-server outbound [ls | add <name> <https-url> [--events commerce.*] | test <id> | replay <dlv-id> | remove <id>]
stateset-server playbooks [ls | enable <id> [--interval 360] | disable <id> | run <id>]
stateset-server storefront [show | set --name "Roasters Co" --currency EUR --locale de-DE --tax-bps 1900 --shipping 6.50 --free-shipping 75.00]
stateset-server email [show | set --provider resend|postmark|webhook|capture --from orders@brand.com --api-key ... | recover-carts [--apply]]
stateset-server tax [ls | preset us-top-states|eu-vat|uk-jp-ca]
stateset-server shipping [ls | preset global-standard]
stateset-server import [products | customers] <file.csv> [--format auto|shopify|generic] [--on-conflict skip|update] [--apply]

# 60-Second Turnkey Global Store Setup (branding + strict kernel + Shopify CSV migration + iPhone pairing)
stateset-server setup \
  --name "Tokyo Roasters" --currency JPY --locale ja-JP --tax-bps 1000 --shipping 500 --free-shipping 5000 \
  --import-products ./shopify-products.csv --import-customers ./shopify-customers.csv --apply

# Governed Strict Mode (Kernel Policy on /mcp)
# 1) Bootstrap operator-owned mode-0600 kernel policy, principal, and optional spend caps:
stateset-server init --strict --kernel-store-id store:production --max-refund 250.00
# 2) Start in strict mode (auto-loads <state-dir>/kernel/ files and fails closed if missing):
stateset-server start --strict --apply --tailscale

# Or supply custom external kernel files explicitly:
stateset-server start --tailscale --apply --strict \
  --kernel-policy ./kernel/examples/strict-policy.json \
  --kernel-principal ./kernel/examples/strict-principal.json \
  --kernel-store-id store:production

# Production Self-Hosting (Docker + Automatic-TLS Caddy, Tailscale Sidecar, or Fly.io)
cd deploy/icommerce-server
cp .env.example .env
docker compose --profile public-https up -d --build  # Zero-trust Caddy HTTPS (/shop, /media/*, /api/storefront/* public; admin private)
docker compose --profile tailscale up -d --build   # Private Tailscale sidecar HTTPS
fly launch --config deploy/icommerce-server/fly.toml --no-deploy  # 1-command Fly.io volume deploy
docker compose exec icommerce-server stateset-server pair --label "iPhone Console"

# Tailscale & Remote Hosts
stateset-server tailscale [on | off | status]
stateset-server hosts add studio https://studio.tailnet.ts.net --token ss_srv_...
stateset-server hosts ls
stateset-server hosts check
stateset-server -S studio status
stateset-server -S studio pair
```

## Security Model

- **No long-lived secrets in QR codes or URLs:** Pairing links carry only a single-use, 10-minute code. Redeeming it atomically mints a hashed per-device token (`ss_srv_...`) that can be revoked immediately via `stateset-server clients revoke <id>`. Unauthenticated auth routes (`/api/auth/pair`, `/api/auth/login`) enforce per-IP sliding-window rate limiting (`429 Too Many Requests` + `Retry-After`).
- **Built-in Global Public Storefront (`/shop`, `/shop/p/:sku`), SEO, Headless API (`/api/storefront/*`) & OpenAPI 3.1.0 (`GET /api/storefront/openapi.json`):** Every server optionally serves a responsive, CSP-nonce-hardened public storefront localized into **8 languages** (`en`, `es`, `fr`, `de`, `ja`, `pt`, `zh`, and `ar` with automatic RTL) with grouped multi-variant product pages (`/shop/p/:sku`), catalog sorting & `In Stock Only` filtering, server-rendered **Schema.org JSON-LD** (including `AggregateRating` star rich snippets), OpenGraph cards, `/sitemap.xml`, `/robots.txt`, verified buyer product reviews (`/api/storefront/products/:sku/reviews`), automatic loyalty points earn & privacy-safe balance lookup (`/api/storefront/loyalty`), live catalog search, real-time stock badges, promo/coupon & exact-decimal Gift Card redemption, pure `BigInt` regional tax tables and zone-based shipping presets (`us-top-states`, `eu-vat`, `uk-jp-ca`, `global-standard`) across currencies (`USD`, `EUR`, `GBP`, `JPY`, `KWD`, etc.), optional zero-dependency Stripe Checkout Sessions (`--payment-mode stripe_checkout` + `STATESET_STRIPE_SECRET_KEY`, auto-reconciled by inbound webhooks), atomic `Idempotency-Key` checkout protection, oversell protection (`409`), privacy-safe email-verified order tracking, printable SHA-256 verifiable receipts, machine-readable OpenAPI 3.1.0 + `/.well-known/agent-commerce.json` discovery, and customer self-service Return Requests (`POST /api/storefront/orders/:ref/return`) that escalate live to iPhone & Dashboard.
- **Passwordless Customer Account & Self-Service Subscriptions Portal (`/api/storefront/auth/*`, `/api/storefront/account/*`):** Customers sign in directly on `/shop` via 6-digit one-time email codes (`timingSafeEqual` verification, 5-attempt lockout, revocable session tokens) to view order & loyalty history and pause or resume their own subscriptions with strict IDOR ownership checks.
- **Transactional Email & Privacy-Safe 1-Click Abandoned Cart Recovery (`stateset-server email ...`):** Built-in zero-dependency mailer supporting Resend, Postmark, signed HMAC webhooks (with SSRF protection), and SQLite sandbox capture for order confirmations, shipping notices, return updates, OTP sign-in codes, and deduplicated abandoned cart recovery emails. Recovery links hydrate `/shop?recoverCart=<id>` via `GET /api/storefront/carts/:cartId/recover` (active carts only; exposes non-PII line items with zero customer email/PII leakage).
- **First-Party Binary Media Uploads (`/media/<hash>.<ext>`):** Upload product photos directly from `/dashboard` or `POST /api/commerce/products/:sku/image` (or import Shopify `Image Src` columns via CSV). Every upload verifies raster magic bytes (JPEG, PNG, WebP, GIF), blocks SVG/XSS payloads and path traversal, and serves immutable content-addressed URLs with zero S3/CDN dependencies.
- **Offline-First Retail Point-of-Sale (`GET /pos`, `POST /api/pos/checkout`, `/api/pos/terminal/*`):** Authenticated cashier register sharing the exact same live SQLite inventory & orders DB as `/shop` and `/mcp` — with USB/Bluetooth barcode/SKU scanning, touch product tiles, pure `BigInt` cash tender & change-due calculation, offline-resilient `Idempotency-Key` replay queue, card-present Stripe Terminal connection-token & payment-intent APIs, zero-shipping in-person quotes, and printable SHA-256 receipts (works completely offline at pop-ups, cafes, and boutiques).
- **Zero-dependency Operator Web Dashboard (`GET /`):** Opening your local or Tailscale HTTPS URL in a browser renders an embedded dark control plane with per-response cryptographic CSP nonces, XSS-safe DOM updates, live `/api/events` streaming, approvals resolution, interactive `--apply`-gated order shipping/cancelling, return approve/complete, promotion toggle, Autonomous Ops Playbooks, built-in preview-first Shopify/CSV catalog & customer migration (`POST /api/commerce/import/csv`), live Global Storefront Studio with 1-click Regional Tax/Shipping Presets and OpenAPI 3.1 launch, Quick Product/Photo Upload/Coupon Studio, Transactional Email & Cart Recovery controls, Server Doctor, Operator Audit Trail, and one-click pairing / MCP minting / backups / `/shop` & `/pos` launch.
- **Prometheus Observability & Disk-Safe Auto-Backups:** Scrape `GET /metrics` (or `GET /api/server/metrics` for JSON) with any `viewer`+ token, and enable unattended hot SQLite snapshots with automatic retention pruning (`--backup-interval-hours <n> --backup-retain <n>`, forwarded into `systemd` and `launchd` units).
- **Role-based principals:** Each paired device/agent carries a role (`viewer < agent < operator < admin`).
- **Loopback-only Tailscale identity trust:** When `--tailscale-auth` is enabled, `Tailscale-User-Login` headers are accepted _only_ over loopback (`127.0.0.1` / `::1`) where Tailscale Serve proxies authenticated tailnet traffic.
- **Mobile TLS pinning preserved:** Production mobile builds keep certificate pinning enforced for StateSet Cloud hosts while allowing HTTPS requests to explicitly user-paired server origins.
- **Optional stateless push relay:** Pass `--push-relay-url <url>` (or `STATESET_PUSH_RELAY_URL`) to forward approval-escalation wake notifications to your push relay when the iPhone is locked.
- **Verified inbound webhooks with replay protection & governed payment reconciliation:** Register webhook sources (`stateset-server webhooks add stripe --reconcile`) and point external platforms at `POST /api/webhooks/<source>`. Payloads are verified with constant-time HMAC-SHA256 (`X-StateSet-Signature-256`, `X-Hub-Signature-256`, `X-Shopify-Hmac-Sha256`, `Cko-Signature`, or `Stripe-Signature` with a ±300s timestamp replay window), deduplicated atomically by external delivery/event ID, recorded in SQLite, and broadcast over `/api/events`. When `--reconcile` is opted in alongside `--apply`, Stripe/Checkout.com/generic payment captures and refunds reconcile into the embedded store using exact BigInt minor-unit decimal math while honoring maintenance mode and exact-decimal spend caps (blocking and escalating over-cap refunds or payment failures to iPhone).
- **Preview-first governed writes & operator guardrails:** Commerce mutation endpoints require both `operator` role and `--apply`, respect runtime maintenance mode (`PUT /api/server/policy` returns `503` when paused), and enforce exact non-float decimal spend caps on refunds, store credits, and gift cards (`403 policyBlocked`). Strict kernel policy files (`--kernel-policy`, `--kernel-principal`, `--kernel-store-id`) govern MCP tool execution without accepting policy or identity from model arguments.
- **Native Superlogical Rex Blocks integration:** When `stateset-server run` executes inside a [Superlogical Rex](integrations/rex-blocks.md) terminal block, it automatically emits hierarchical **OSC 7501** status updates (active turns, pending Trust Kernel approvals as `state=blocked:kind=permission`, and dead-lettered outbox alerts as `state=error`) and secret-sanitized **OSC 7577** resume records. Install the companion `stateset.lua` Command Palette actions and multi-block layouts with `stateset-rex init --apply`.
