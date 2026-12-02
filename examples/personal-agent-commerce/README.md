# Meta Muse + Instinct Personal Agent Commerce Live Proof

End-to-end live HTTP proof demonstrating both **Meta Muse** and **Instinct**
operating over the same embedded SQLite store:

1. **Meta Muse** discovers `/.well-known/poppy.json`, completes browser OAuth 2.0
   Consent (`GET/POST /oauth/authorize`), exchanges a PKCE S256 code with an
   EdDSA RFC 9449 DPoP proof (`POST /oauth/token`), and executes authenticated
   OpenAPI tool reads (`POST /v1/tools/list_products`).
2. **Instinct** discovers the store's Streamable HTTP MCP channel (`2026-07-28`)
   via `/.well-known/poppy.json` and calls `get_stock` on the same SQLite DB.
3. **`stateset-poppy-check`** audits the live stack and confirms **100/100 (A+)**.

## Run

```bash
npm run demo:personal-agents
```
