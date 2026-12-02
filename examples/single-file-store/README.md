# Complete E-Commerce Storefront in 1 File + 1 SQLite DB

Zero web frameworks. Zero Docker. Zero API keys.

[`server.mjs`](server.mjs) runs a real embedded Rust + SQLite store with:
- Live product catalog & real-time stock UI (`GET /`, `GET /api/products`)
- Atomic inventory reservation (oversells fail cleanly with HTTP 400)
- Operator-governed Trust Kernel payment with exact decimal totals (`POST /api/checkout`)
- Live offline-verifiable `sha256-jcs-v1` audit bundle endpoint (`GET /api/audit`)

## Run

```bash
npm run demo:single-file-store
# Open http://127.0.0.1:4175
```

## Run Automated Self-Test

```bash
npm run test:single-file-store
```
