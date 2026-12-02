# Zero-Dependency Universal Poppy v1.0 Middleware Pack

Make **any** existing Node.js, Express, Fastify, Hono, Next.js Edge, Deno, Bun, or Cloudflare Worker storefront score **100/100 (Grade A+)** for **Meta Muse** and **Instinct** personal AI agents in 5 lines of code — zero npm dependencies.

## Express / Connect / Node.js

```js
import express from 'express';
import { createNodePoppyMiddleware, renderProductJsonLd } from './poppy-middleware.mjs';

const app = express();
app.use(
  createNodePoppyMiddleware({
    publicUrl: 'https://commerce.example.com',
    storeName: 'Acme Robotics Store',
    mcpUrl: 'https://commerce.example.com/mcp',
    openApiUrl: 'https://commerce.example.com/openapi.json',
  }),
);
```

## Cloudflare Workers / Hono / Deno / Bun (Web Standard Fetch)

```js
import { createFetchPoppyHandler } from './poppy-middleware.mjs';

const handlePoppy = createFetchPoppyHandler({
  publicUrl: 'https://commerce.example.com',
  storeName: 'Acme Robotics Store',
});

export default {
  async fetch(request, env, ctx) {
    const discovery = handlePoppy(request);
    if (discovery) return discovery;
    return new Response('Storefront OK');
  },
};
```

## FastAPI / Starlette (Python ASGI — Zero Dependencies)

```python
from fastapi import FastAPI
from poppy_middleware import PoppyAsgiMiddleware, render_product_json_ld

app = FastAPI()
app.add_middleware(
    PoppyAsgiMiddleware,
    public_url="https://commerce.example.com",
    store_name="Acme Robotics Store",
)
```

## Flask / Django (Python WSGI — Zero Dependencies)

```python
from flask import Flask
from poppy_middleware import PoppyWsgiMiddleware

app = Flask(__name__)
app.wsgi_app = PoppyWsgiMiddleware(
    app.wsgi_app,
    public_url="https://commerce.example.com",
    store_name="Acme Robotics Store",
)
```

## Verify Locally (100/100 A+)

```bash
node examples/poppy-middleware/poppy-middleware.mjs --self-test
python3 examples/poppy-middleware/poppy_middleware.py --self-test
```

Pair with `stateset-mcp-http --enable-oauth --require-dpop` (Instinct) and `stateset-muse --enable-oauth --require-dpop` (Meta Muse) for governed exact-decimal commerce and offline SHA-256 receipts.
