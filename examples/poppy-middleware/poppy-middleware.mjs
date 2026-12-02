#!/usr/bin/env node
/**
 * Zero-Dependency Universal Poppy v1.0 Middleware Pack
 * (Express, Node http, Fastify, Hono, Cloudflare Workers, Deno, Bun, Next.js Edge)
 *
 * Drop into any existing storefront to score 100/100 (Grade A+) on
 * `stateset-poppy-check` for Meta Muse & Instinct personal AI agents.
 *
 * Self-test:
 *   node examples/poppy-middleware/poppy-middleware.mjs --self-test
 */

import assert from 'node:assert/strict';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Build Poppy v1.0, RFC 9728, and RFC 8414 discovery JSON documents for a store.
 */
export function buildStorePoppyDocuments({
  publicUrl,
  storeName = 'StateSet Store',
  openApiUrl = null,
  mcpUrl = null,
  oauthIssuer = null,
  allowWrites = false,
  paymentRails = ['stripe_card', 'stripe_link', 'x402'],
} = {}) {
  const base = new URL(publicUrl);
  const origin = base.origin;
  const resolvedOpenApi = openApiUrl || `${origin}/openapi.json`;
  const resolvedMcp = mcpUrl || `${origin}/mcp`;
  const resolvedIssuer = oauthIssuer || origin;
  const scopes = allowWrites ? ['poppy:read', 'poppy:write'] : ['poppy:read'];

  const poppyManifest = {
    protocol_version: '1.0',
    organization: {
      name: storeName,
      domain: base.hostname,
    },
    auth: {
      signed_out_supported: true,
      dpop_supported: true,
      methods: ['oauth2', 'bearer'],
      issuer: resolvedIssuer,
      scopes,
      scope_hints: {
        'poppy:read':
          'Browse products, check live stock, view orders, and preview write operations.',
        ...(allowWrites
          ? {
              'poppy:write':
                'Submit governed mutations under operator-owned Trust Kernel policies and budgets.',
            }
          : {}),
      },
    },
    web: {
      storefront_url: origin,
      catalog_api: `${origin}/api/products`,
      checkout_url: `${origin}/checkout`,
      structured_data: 'schema.org/Product',
    },
    apis: [
      {
        id: 'stateset-openapi',
        type: 'openapi',
        url: resolvedOpenApi,
        auth: 'oauth2',
        read_only: !allowWrites,
      },
      {
        id: 'stateset-mcp',
        type: 'mcp',
        transport: 'streamable-http',
        protocol_revision: '2026-07-28',
        url: resolvedMcp,
        auth: 'oauth2',
        read_only: !allowWrites,
      },
    ],
    extensions: {
      stateset_trust_kernel: {
        writes_preview_by_default: true,
        writes_enabled: allowWrites,
        money_precision: 'decimal-128',
        audit_contract: 'sha256-jcs-v1',
        idempotency_required_for_writes: true,
        payment_rails: paymentRails,
      },
    },
  };

  const protectedResource = {
    resource: origin,
    authorization_servers: [resolvedIssuer],
    scopes_supported: scopes,
    bearer_methods_supported: ['header'],
    dpop_signing_alg_values_supported: ['ES256', 'EdDSA'],
  };

  const authorizationServer = {
    issuer: resolvedIssuer,
    authorization_endpoint: `${resolvedIssuer}/oauth/authorize`,
    token_endpoint: `${resolvedIssuer}/oauth/token`,
    revocation_endpoint: `${resolvedIssuer}/oauth/revoke`,
    jwks_uri: `${resolvedIssuer}/.well-known/jwks.json`,
    response_types_supported: ['code'],
    grant_types_supported: ['authorization_code'],
    code_challenge_methods_supported: ['S256'],
    token_endpoint_auth_methods_supported: ['none'],
    dpop_signing_alg_values_supported: ['ES256', 'EdDSA'],
    scopes_supported: scopes,
  };

  return { poppyManifest, protectedResource, authorizationServer };
}

/**
 * Render an XSS-safe `schema.org/Product` JSON-LD `<script>` tag for personal-agent browsers.
 * Escapes `<`, `>`, `&`, U+2028, and U+2029 so untrusted catalog strings can never break out.
 */
export function renderProductJsonLd({
  name,
  sku,
  price,
  currency = 'USD',
  inStock = true,
  url = null,
  description = null,
}) {
  const payload = {
    '@context': 'https://schema.org',
    '@type': 'Product',
    name,
    sku,
    ...(description ? { description } : {}),
    ...(url ? { url } : {}),
    offers: {
      '@type': 'Offer',
      priceCurrency: currency,
      price: String(price),
      availability: inStock ? 'https://schema.org/InStock' : 'https://schema.org/OutOfStock',
    },
  };
  const safeJson = JSON.stringify(payload)
    .replace(/</g, '\\u003c')
    .replace(/>/g, '\\u003e')
    .replace(/&/g, '\\u0026')
    .replace(/\u2028/g, '\\u2028')
    .replace(/\u2029/g, '\\u2029');
  return `<script type="application/ld+json">${safeJson}</script>`;
}

/**
 * Node.js / Express / Connect middleware serving `/.well-known/poppy.json`,
 * `/.well-known/oauth-protected-resource`, and `/.well-known/oauth-authorization-server`.
 */
export function createNodePoppyMiddleware(options) {
  const docs = buildStorePoppyDocuments(options);
  const routes = new Map([
    ['/.well-known/poppy.json', JSON.stringify(docs.poppyManifest, null, 2)],
    ['/.well-known/oauth-protected-resource', JSON.stringify(docs.protectedResource, null, 2)],
    ['/.well-known/oauth-authorization-server', JSON.stringify(docs.authorizationServer, null, 2)],
  ]);

  return function poppyMiddleware(req, res, next) {
    if (req.method !== 'GET' && req.method !== 'HEAD') {
      return typeof next === 'function' ? next() : false;
    }
    const pathname = (req.url || '/').split('?')[0];
    const body = routes.get(pathname);
    if (!body) {
      return typeof next === 'function' ? next() : false;
    }
    res.writeHead(200, {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'public, max-age=300',
      'x-content-type-options': 'nosniff',
    });
    res.end(req.method === 'HEAD' ? undefined : body);
    return true;
  };
}

/**
 * Web Standard Fetch handler (`(Request) => Response | null`) for Cloudflare Workers,
 * Hono, Deno, Bun, and Next.js Edge runtimes.
 */
export function createFetchPoppyHandler(options) {
  const docs = buildStorePoppyDocuments(options);
  const routes = new Map([
    ['/.well-known/poppy.json', JSON.stringify(docs.poppyManifest, null, 2)],
    ['/.well-known/oauth-protected-resource', JSON.stringify(docs.protectedResource, null, 2)],
    ['/.well-known/oauth-authorization-server', JSON.stringify(docs.authorizationServer, null, 2)],
  ]);

  return function handlePoppyFetch(request) {
    if (request.method !== 'GET' && request.method !== 'HEAD') return null;
    const { pathname } = new URL(request.url);
    const body = routes.get(pathname);
    if (!body) return null;
    return new Response(request.method === 'HEAD' ? null : body, {
      status: 200,
      headers: {
        'content-type': 'application/json; charset=utf-8',
        'cache-control': 'public, max-age=300',
        'x-content-type-options': 'nosniff',
      },
    });
  };
}

async function runSelfTest() {
  const __dirname = path.dirname(fileURLToPath(import.meta.url));
  const { auditPoppyOrigin } = await import(
    path.resolve(__dirname, '../../cli/bin/stateset-poppy-check.js')
  );

  // 1. Verify XSS-safe JSON-LD escaping
  const tag = renderProductJsonLd({
    name: 'Edge Kit </script><script>alert(1)</script>',
    sku: 'EDGE-01',
    price: '49.99',
  });
  assert.ok(!tag.includes('</script><script>'));
  assert.match(tag, /\\u003c\/script\\u003e/);

  // 2. Verify Web Standard Fetch handler (Cloudflare Workers / Hono / Edge)
  const fetchHandler = createFetchPoppyHandler({
    publicUrl: 'https://edge.store.example',
    storeName: 'Edge Worker Store',
  });
  const workerRes = fetchHandler(new Request('https://edge.store.example/.well-known/poppy.json'));
  assert.ok(workerRes instanceof Response);
  assert.equal(workerRes.status, 200);
  const workerPoppy = await workerRes.json();
  assert.equal(workerPoppy.protocol_version, '1.0');
  assert.equal(workerPoppy.organization.name, 'Edge Worker Store');
  assert.equal(fetchHandler(new Request('https://edge.store.example/unknown')), null);

  // 3. Verify Node/Express middleware achieves 100/100 (Grade A+) on stateset-poppy-check
  const srv = http.createServer();
  await new Promise((resolve) => srv.listen(0, '127.0.0.1', resolve));
  const { port } = srv.address();
  const origin = `http://127.0.0.1:${port}`;
  const middleware = createNodePoppyMiddleware({
    publicUrl: origin,
    storeName: 'Express Middleware Demo Store',
  });

  srv.on('request', (req, res) => {
    middleware(req, res, () => {
      if (req.url === '/openapi.json') {
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(
          JSON.stringify({
            openapi: '3.1.0',
            info: { title: 'Demo', version: '1.0.0' },
            paths: { '/v1/tools/list_products': { post: {} } },
          }),
        );
        return;
      }
      if (req.url === '/') {
        res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
        res.end(`<html><head>${tag}</head><body>Storefront</body></html>`);
        return;
      }
      res.writeHead(404);
      res.end('Not found');
    });
  });

  try {
    const report = await auditPoppyOrigin(origin, { timeoutMs: 3000 });
    assert.equal(report.score, 100, `Expected 100/100 A+, got ${report.score}`);
    assert.equal(report.grade, 'A+');
    assert.equal(report.museReady, true);
    assert.equal(report.instinctReady, true);
    console.log(
      `POPPY MIDDLEWARE SELF-TEST: PASS (score=${report.score}/100 ${report.grade}, Node+Fetch+JSON-LD verified)`,
    );
  } finally {
    await new Promise((resolve) => srv.close(resolve));
  }
}

const isMain =
  process.argv[1] &&
  path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname);

if (isMain && process.argv.includes('--self-test')) {
  await runSelfTest();
}
