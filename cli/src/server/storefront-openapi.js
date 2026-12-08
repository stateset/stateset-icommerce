/**
 * OpenAPI 3.1.0 Machine-Readable Specification Generator for the Public
 * StateSet iCommerce Headless Storefront & Customer Portal API (`/api/storefront/openapi.json`).
 *
 * Enables AI shopping agents, SDK code generators, and headless storefronts
 * (Next.js, Astro, Remix, Hydrogen, native apps) to discover and type-check
 * every public commerce endpoint automatically.
 */

import crypto from 'node:crypto';

function escapeHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

export function buildStorefrontOpenApiSpec({
  storeName = 'StateSet Store',
  tagline = 'Headless & agentic commerce powered by StateSet iCommerce',
  origin = 'http://127.0.0.1:3847',
  currency = 'USD',
  version = '1.0.0',
} = {}) {
  const cleanOrigin = String(origin || '').replace(/\/+$/, '');
  return {
    openapi: '3.1.0',
    info: {
      title: `${storeName} — StateSet Storefront API`,
      version,
      description: `${tagline}. All monetary fields are exact base-10 decimal strings in ${currency} (never binary floats).`,
    },
    servers: [{ url: cleanOrigin, description: 'Storefront Server' }],
    components: {
      securitySchemes: {
        CustomerSessionHeader: {
          type: 'apiKey',
          in: 'header',
          name: 'X-Customer-Session',
          description: 'Customer session token issued by POST /api/storefront/auth/verify-code',
        },
        CustomerSessionCookie: {
          type: 'apiKey',
          in: 'cookie',
          name: 'stateset_sf_session',
        },
      },
      schemas: {
        CartLineItemInput: {
          type: 'object',
          required: ['sku', 'quantity'],
          properties: {
            sku: { type: 'string', example: 'UJI-30' },
            quantity: { type: 'integer', minimum: 1, maximum: 1000, example: 2 },
          },
        },
        DecimalAmount: {
          type: 'string',
          pattern: '^\\d+(?:\\.\\d{1,4})?$',
          description: 'Exact base-10 decimal monetary amount string',
          example: '49.99',
        },
        QuoteRequest: {
          type: 'object',
          required: ['items'],
          properties: {
            items: {
              type: 'array',
              minItems: 1,
              maxItems: 50,
              items: { $ref: '#/components/schemas/CartLineItemInput' },
            },
            couponCode: { type: 'string', nullable: true },
            giftCardCode: { type: 'string', nullable: true },
            shippingCountry: {
              type: 'string',
              description: 'ISO-2 country code (e.g. US, DE, JP)',
            },
            shippingRegion: { type: 'string', description: 'State/region code (e.g. CA, NY, ON)' },
            shippingMethod: {
              type: 'string',
              description: 'Shipping zone method ID (e.g. standard, express)',
            },
            buyerTaxId: {
              type: 'string',
              description: 'Optional B2B VAT ID (enables EU Reverse Charge) / CPF / GSTIN',
            },
            fulfillmentMethod: {
              type: 'string',
              enum: ['shipping', 'pickup'],
              default: 'shipping',
              description: 'Set "pickup" for Click-and-Collect (BOPIS) with $0.00 shipping',
            },
            inPerson: { type: 'boolean', default: false },
          },
        },
        CheckoutRequest: {
          type: 'object',
          required: ['email', 'firstName', 'lastName', 'items'],
          properties: {
            email: { type: 'string', format: 'email' },
            firstName: { type: 'string' },
            lastName: { type: 'string' },
            phone: { type: 'string' },
            shippingAddress: { type: 'string' },
            shippingCountry: { type: 'string' },
            shippingRegion: { type: 'string' },
            shippingMethod: { type: 'string' },
            fulfillmentMethod: {
              type: 'string',
              enum: ['shipping', 'pickup'],
              default: 'shipping',
              description:
                'Set "pickup" for Click-and-Collect (BOPIS) generating a PK-XXXXXX code & Pickup QR',
            },
            paymentMethod: {
              type: 'string',
              description:
                'Enabled checkout rail: invoice, stripe_checkout, cod, net_invoice, pix_qr, upi_qr, sepa_qr, promptpay_qr, paynow_qr',
            },
            buyerTaxId: {
              type: 'string',
              description: 'Optional B2B VAT ID / CPF / CNPJ / GSTIN / RFC / RUT',
            },
            couponCode: { type: 'string' },
            giftCardCode: { type: 'string' },
            paymentLinkSlug: {
              type: 'string',
              description: 'Optional /pay/:slug payment link attribution slug',
            },
            items: {
              type: 'array',
              minItems: 1,
              maxItems: 50,
              items: { $ref: '#/components/schemas/CartLineItemInput' },
            },
          },
        },
      },
    },
    paths: {
      '/api/storefront/config': {
        get: {
          operationId: 'getStorefrontConfig',
          summary:
            'Fetch public storefront branding, currency, themes, shipping zones, and tax rules',
          responses: { 200: { description: 'Storefront public configuration' } },
        },
      },
      '/api/storefront/products': {
        get: {
          operationId: 'listStorefrontProducts',
          summary:
            'List active storefront products with exact-decimal prices, stock, media, and ratings',
          parameters: [
            { name: 'q', in: 'query', schema: { type: 'string' }, description: 'Search query' },
            {
              name: 'category',
              in: 'query',
              schema: { type: 'string' },
              description: 'Filter products by category/type (case-insensitive)',
            },
            {
              name: 'currency',
              in: 'query',
              schema: { type: 'string' },
              description:
                'Optional configured display FX ISO-4217 currency code (exact BigInt conversion)',
            },
            { name: 'limit', in: 'query', schema: { type: 'integer', default: 100 } },
          ],
          responses: { 200: { description: 'Active product catalog' } },
        },
      },
      '/api/storefront/products/{sku}/reviews': {
        get: {
          operationId: 'listProductReviews',
          summary: 'List approved customer reviews and aggregate rating for a SKU',
          parameters: [{ name: 'sku', in: 'path', required: true, schema: { type: 'string' } }],
          responses: { 200: { description: 'Approved reviews and rating distribution' } },
        },
        post: {
          operationId: 'submitProductReview',
          summary: 'Submit a customer product review (auto-verifies purchase status)',
          parameters: [{ name: 'sku', in: 'path', required: true, schema: { type: 'string' } }],
          responses: { 201: { description: 'Review queued for moderation' } },
        },
      },
      '/api/storefront/quote': {
        post: {
          operationId: 'calculateStorefrontQuote',
          summary:
            'Calculate an exact-decimal BigInt quote with coupons, gift cards, tax-inclusive/exclusive regional VAT/GST, and shipping zones',
          requestBody: {
            required: true,
            content: {
              'application/json': { schema: { $ref: '#/components/schemas/QuoteRequest' } },
            },
          },
          responses: { 200: { description: 'Exact-decimal quote breakdown' } },
        },
      },
      '/api/storefront/checkout': {
        post: {
          operationId: 'submitStorefrontCheckout',
          summary:
            'Place an idempotent storefront order (allocates stock, redeems gift cards, awards loyalty, optionally opens Stripe Checkout)',
          parameters: [
            {
              name: 'Idempotency-Key',
              in: 'header',
              required: false,
              schema: { type: 'string' },
              description: 'Prevents duplicate orders on network retries',
            },
          ],
          requestBody: {
            required: true,
            content: {
              'application/json': { schema: { $ref: '#/components/schemas/CheckoutRequest' } },
            },
          },
          responses: {
            201: { description: 'Order created with SHA-256 verifiable receipt digest' },
            409: { description: 'Insufficient stock or Idempotency-Key payload mismatch' },
          },
        },
      },
      '/api/storefront/carts/sync': {
        post: {
          operationId: 'syncAbandonedCart',
          summary: 'Persist an active shopper bag server-side for abandoned cart recovery',
          responses: { 200: { description: 'Cart synchronized' } },
        },
      },
      '/api/storefront/carts/{cartId}/recover': {
        get: {
          operationId: 'recoverAbandonedCart',
          summary:
            'Fetch privacy-safe line items for an active saved cart to hydrate /shop checkout',
          parameters: [{ name: 'cartId', in: 'path', required: true, schema: { type: 'string' } }],
          responses: {
            200: { description: 'Non-PII cart items available for restoration' },
            404: { description: 'Cart not found or no longer active' },
          },
        },
      },
      '/api/storefront/orders/{orderNumber}': {
        get: {
          operationId: 'trackStorefrontOrder',
          summary:
            'Privacy-safe order status and shipment tracking lookup (requires matching email)',
          parameters: [
            { name: 'orderNumber', in: 'path', required: true, schema: { type: 'string' } },
            {
              name: 'email',
              in: 'query',
              required: true,
              schema: { type: 'string', format: 'email' },
            },
          ],
          responses: { 200: { description: 'Order and shipment tracking details' } },
        },
      },
      '/api/storefront/orders/{orderNumber}/receipt': {
        get: {
          operationId: 'getOrderReceipt',
          summary: 'Retrieve printable HTML or JSON verifiable SHA-256 receipt',
          parameters: [
            { name: 'orderNumber', in: 'path', required: true, schema: { type: 'string' } },
            {
              name: 'email',
              in: 'query',
              required: true,
              schema: { type: 'string', format: 'email' },
            },
            { name: 'format', in: 'query', schema: { type: 'string', enum: ['html', 'json'] } },
          ],
          responses: { 200: { description: 'Tamper-evident receipt with SHA-256 digest' } },
        },
      },
      '/api/storefront/orders/{orderNumber}/return': {
        post: {
          operationId: 'requestOrderReturn',
          summary: 'Submit a customer self-service return request',
          parameters: [
            { name: 'orderNumber', in: 'path', required: true, schema: { type: 'string' } },
          ],
          responses: { 201: { description: 'Return request created and escalated to operator' } },
        },
      },
      '/api/storefront/loyalty': {
        get: {
          operationId: 'getLoyaltyBalance',
          summary: 'Look up verified customer loyalty points balance and tier',
          parameters: [
            { name: 'orderNumber', in: 'query', required: true, schema: { type: 'string' } },
            {
              name: 'email',
              in: 'query',
              required: true,
              schema: { type: 'string', format: 'email' },
            },
          ],
          responses: { 200: { description: 'Loyalty balance and tier' } },
        },
      },
      '/api/storefront/auth/request-code': {
        post: {
          operationId: 'requestCustomerLoginCode',
          summary: 'Send a 6-digit passwordless OTP login code via transactional email',
          responses: { 200: { description: 'One-time code dispatched' } },
        },
      },
      '/api/storefront/auth/verify-code': {
        post: {
          operationId: 'verifyCustomerLoginCode',
          summary: 'Verify a 6-digit OTP code and establish an HttpOnly customer session',
          responses: { 200: { description: 'Customer authenticated' } },
        },
      },
      '/api/storefront/account': {
        get: {
          operationId: 'getCustomerAccount',
          summary:
            'Retrieve authenticated customer orders, receipts, loyalty balance, and subscriptions',
          security: [{ CustomerSessionHeader: [] }, { CustomerSessionCookie: [] }],
          responses: { 200: { description: 'Authenticated customer account profile' } },
        },
      },
      '/api/storefront/account/subscriptions/{subscriptionId}/{action}': {
        post: {
          operationId: 'manageCustomerSubscription',
          summary: 'Self-service pause or resume an owned recurring subscription',
          security: [{ CustomerSessionHeader: [] }, { CustomerSessionCookie: [] }],
          parameters: [
            { name: 'subscriptionId', in: 'path', required: true, schema: { type: 'string' } },
            {
              name: 'action',
              in: 'path',
              required: true,
              schema: { type: 'string', enum: ['pause', 'resume'] },
            },
          ],
          responses: { 200: { description: 'Subscription state updated' } },
        },
      },
      '/api/storefront/plans': {
        get: {
          operationId: 'listStorefrontSubscriptionPlans',
          summary: 'List active storefront membership and recurring subscription plans',
          responses: { 200: { description: 'Active subscription plans' } },
        },
      },
      '/api/storefront/subscriptions': {
        post: {
          operationId: 'subscribeToStorefrontPlan',
          summary:
            'Idempotently enroll a customer into an active subscription plan (manageable via Customer Account OTP portal)',
          parameters: [
            {
              name: 'Idempotency-Key',
              in: 'header',
              required: false,
              schema: { type: 'string', maxLength: 128 },
            },
          ],
          requestBody: {
            required: true,
            content: {
              'application/json': {
                schema: {
                  type: 'object',
                  required: ['planId', 'email'],
                  properties: {
                    planId: { type: 'string' },
                    email: { type: 'string', format: 'email' },
                    firstName: { type: 'string' },
                    lastName: { type: 'string' },
                  },
                },
              },
            },
          },
          responses: {
            201: { description: 'Subscription created' },
            404: { description: 'Active plan not found' },
            409: { description: 'Idempotency-Key conflict' },
          },
        },
      },
      '/api/storefront/gift-cards/balance': {
        post: {
          operationId: 'checkGiftCardBalance',
          summary:
            'Rate-limited, constant-time gift card balance lookup (returns currency, balance, and status without PII)',
          requestBody: {
            required: true,
            content: {
              'application/json': {
                schema: {
                  type: 'object',
                  required: ['code'],
                  properties: {
                    code: { type: 'string', example: 'GIFT-1234-ABCD' },
                  },
                },
              },
            },
          },
          responses: {
            200: { description: 'Gift card balance details' },
            404: { description: 'Gift card not found' },
          },
        },
      },
      '/api/storefront/stock-alerts': {
        post: {
          operationId: 'subscribeBackInStockAlert',
          summary:
            'Subscribe a shopper email to receive an automatic email notification when a sold-out SKU is restocked',
          requestBody: {
            required: true,
            content: {
              'application/json': {
                schema: {
                  type: 'object',
                  required: ['sku', 'email'],
                  properties: {
                    sku: { type: 'string', example: 'UJI-30' },
                    email: { type: 'string', format: 'email', example: 'shopper@example.com' },
                  },
                },
              },
            },
          },
          responses: {
            201: { description: 'Back-in-stock alert registered' },
            404: { description: 'Product SKU not found' },
          },
        },
      },
      '/api/storefront/payment-links/{slug}': {
        get: {
          operationId: 'resolveStorefrontPaymentLink',
          summary:
            'Resolve a shareable /pay/{slug} checkout link into live catalog items, prices, stock status, and optional coupon (zero PII)',
          parameters: [{ name: 'slug', in: 'path', required: true, schema: { type: 'string' } }],
          responses: {
            200: { description: 'Resolved payment link items and metadata' },
            404: { description: 'Payment link not found, expired, or exhausted' },
          },
        },
      },
      '/api/storefront/locations': {
        get: {
          operationId: 'listStorefrontPickupLocations',
          summary: 'List active retail store branches enabled for Click-and-Collect (BOPIS) pickup',
          responses: { 200: { description: 'Pickup-eligible retail locations' } },
        },
      },
      '/api/wholesale/tiers': {
        get: {
          operationId: 'listWholesaleVolumeTiers',
          summary: 'List B2B wholesale quantity discount tiers (store-wide and SKU-specific)',
          responses: { 200: { description: 'Configured or default B2B volume price tiers' } },
        },
      },
      '/api/wholesale/quote-preview': {
        post: {
          operationId: 'previewWholesaleQuote',
          summary:
            'Calculate an exact-BigInt B2B volume-tiered wholesale quote with automatic EU Reverse Charge (0% VAT) and Net-Terms due date',
          responses: { 200: { description: 'Exact-decimal wholesale quote preview' } },
        },
      },
      '/api/wholesale/quotes': {
        post: {
          operationId: 'submitWholesaleQuote',
          summary: 'Submit a B2B Net-Terms Purchase Order / Pro-Forma Quote request',
          responses: {
            201: { description: 'Quote created with SHA-256 digest and printable Pro-Forma URL' },
            403: { description: 'Preview-only mode or checkout disabled' },
          },
        },
      },
      '/api/wholesale/quotes/{ref}/document': {
        get: {
          operationId: 'getWholesaleQuoteDocument',
          summary: 'Render a printable CSP-nonce B2B Pro-Forma Quote / PO sheet (or ?format=json)',
          parameters: [
            { name: 'ref', in: 'path', required: true, schema: { type: 'string' } },
            { name: 'email', in: 'query', schema: { type: 'string', format: 'email' } },
            { name: 'format', in: 'query', schema: { type: 'string', enum: ['html', 'json'] } },
          ],
          responses: {
            200: { description: 'Pro-Forma Quote HTML or JSON' },
            404: { description: 'Quote not found or email mismatch' },
          },
        },
      },
      '/shop/manifest.webmanifest': {
        get: {
          operationId: 'getStorefrontPwaManifest',
          summary: 'W3C Web App Manifest for installable /shop storefront PWA',
          responses: { 200: { description: 'Web App Manifest JSON' } },
        },
      },
      '/pos/manifest.webmanifest': {
        get: {
          operationId: 'getPosPwaManifest',
          summary: 'W3C Web App Manifest for offline-first installable /pos register PWA',
          responses: { 200: { description: 'Web App Manifest JSON' } },
        },
      },
    },
  };
}

/**
 * Render a zero-dependency, CSP-nonce-hardened Interactive Storefront API Explorer
 * (`GET /api/storefront/docs`) backed live by `/api/storefront/openapi.json`.
 */
export function renderStorefrontApiDocsHtml({
  storeName = 'StateSet Store',
  tagline = 'Headless & agentic commerce powered by StateSet iCommerce',
  origin = 'http://127.0.0.1:3847',
  currency = 'USD',
  version = '1.0.0',
} = {}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const safeName = escapeHtml(storeName);
  const safeTagline = escapeHtml(tagline);
  const safeOrigin = escapeHtml(String(origin || '').replace(/\/+$/, ''));
  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width,initial-scale=1" />
  <title>${safeName} — Storefront API Docs (OpenAPI 3.1.0)</title>
  <style nonce="${nonce}">
    :root { --bg:#0b1120; --surface:#111827; --border:#1f2937; --text:#f8fafc; --muted:#94a3b8; --get:#10b981; --post:#38bdf8; }
    * { box-sizing:border-box; }
    body { margin:0; font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif; background:var(--bg); color:var(--text); }
    .wrap { max-width:980px; margin:0 auto; padding:28px 20px 64px; }
    header { display:flex; justify-content:space-between; align-items:flex-start; flex-wrap:wrap; gap:14px; border-bottom:1px solid var(--border); padding-bottom:18px; margin-bottom:24px; }
    h1 { margin:0 0 6px; font-size:1.5rem; }
    .sub { color:var(--muted); font-size:0.9rem; }
    .links { display:flex; gap:8px; flex-wrap:wrap; }
    a.pill, button { display:inline-flex; align-items:center; gap:6px; padding:7px 12px; border-radius:8px; border:1px solid var(--border); background:var(--surface); color:var(--text); text-decoration:none; font-size:0.84rem; font-weight:600; cursor:pointer; }
    a.pill:hover, button:hover { border-color:#475569; }
    .ep { background:var(--surface); border:1px solid var(--border); border-radius:12px; padding:16px; margin-bottom:14px; }
    .ep-head { display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; }
    .ep-left { display:flex; align-items:center; gap:10px; flex-wrap:wrap; }
    .meth { padding:3px 9px; border-radius:6px; font-size:0.75rem; font-weight:800; letter-spacing:0.06em; color:#0b1120; }
    .meth-get { background:var(--get); }
    .meth-post { background:var(--post); }
    .path { font-family:ui-monospace,SFMono-Regular,Menlo,monospace; font-size:0.95rem; font-weight:700; }
    .desc { color:var(--muted); font-size:0.88rem; margin-top:8px; }
    textarea { width:100%; min-height:84px; margin-top:10px; padding:10px; border-radius:8px; border:1px solid var(--border); background:#020617; color:#e2e8f0; font-family:ui-monospace,SFMono-Regular,Menlo,monospace; font-size:0.82rem; }
    pre { margin:10px 0 0; padding:12px; border-radius:8px; background:#020617; border:1px solid var(--border); color:#a7f3d0; font-size:0.8rem; overflow:auto; max-height:280px; }
    .hidden { display:none; }
  </style>
</head>
<body>
  <div class="wrap">
    <header>
      <div>
        <h1>${safeName} — Storefront API</h1>
        <div class="sub">${safeTagline} · OpenAPI 3.1.0 · Exact-decimal ${escapeHtml(currency)} · v${escapeHtml(version)}</div>
        <div class="sub" style="margin-top:4px">Base URL: <code>${safeOrigin}</code></div>
      </div>
      <div class="links">
        <a class="pill" href="/shop">Open /shop</a>
        <a class="pill" href="/wholesale">Open /wholesale</a>
        <a class="pill" href="/pos">Open /pos</a>
        <a class="pill" href="/api/storefront/openapi.json" target="_blank" rel="noopener">Raw OpenAPI JSON</a>
        <a class="pill" href="/.well-known/agent-commerce.json" target="_blank" rel="noopener">Agent Discovery</a>
      </div>
    </header>
    <div id="endpoints">Loading live OpenAPI 3.1.0 specification…</div>
  </div>
  <script nonce="${nonce}">
    (async function () {
      var container = document.getElementById('endpoints');
      var sampleBodies = {
        '/api/storefront/quote': JSON.stringify({ items: [{ sku: 'SKU-01', quantity: 1 }], fulfillmentMethod: 'pickup', shippingCountry: 'US', shippingRegion: 'CA' }, null, 2),
        '/api/wholesale/quote-preview': JSON.stringify({ items: [{ sku: 'SKU-01', quantity: 25 }], buyerCountry: 'FR', buyerTaxId: 'FR12345678901', paymentTerms: 'net_30' }, null, 2),
        '/api/storefront/gift-cards/balance': JSON.stringify({ code: 'GIFT-1234' }, null, 2),
        '/api/storefront/stock-alerts': JSON.stringify({ sku: 'SKU-01', email: 'buyer@example.com' }, null, 2),
        '/api/storefront/subscriptions': JSON.stringify({ planId: 'plan_id', email: 'buyer@example.com' }, null, 2)
      };
      try {
        var spec = await fetch('/api/storefront/openapi.json').then(function (r) { return r.json(); });
        container.textContent = '';
        Object.keys(spec.paths || {}).forEach(function (pathKey) {
          var ops = spec.paths[pathKey] || {};
          Object.keys(ops).forEach(function (method) {
            var op = ops[method] || {};
            var mUp = method.toUpperCase();
            var card = document.createElement('section');
            card.className = 'ep';
            var head = document.createElement('div');
            head.className = 'ep-head';
            var left = document.createElement('div');
            left.className = 'ep-left';
            var badge = document.createElement('span');
            badge.className = 'meth ' + (mUp === 'GET' ? 'meth-get' : 'meth-post');
            badge.textContent = mUp;
            var pathEl = document.createElement('span');
            pathEl.className = 'path';
            pathEl.textContent = pathKey;
            left.appendChild(badge);
            left.appendChild(pathEl);
            head.appendChild(left);

            var out = document.createElement('pre');
            out.className = 'hidden';

            var hasParam = pathKey.indexOf('{') !== -1;
            var bodyEl = null;
            if (!hasParam) {
              var tryBtn = document.createElement('button');
              tryBtn.type = 'button';
              tryBtn.textContent = mUp === 'GET' ? 'Try GET' : 'Run POST';
              if (mUp === 'POST') {
                bodyEl = document.createElement('textarea');
                bodyEl.value = sampleBodies[pathKey] || '{}';
              }
              tryBtn.addEventListener('click', async function () {
                out.classList.remove('hidden');
                out.textContent = 'Sending ' + mUp + ' ' + pathKey + '…';
                try {
                  var opts = { method: mUp };
                  if (mUp === 'POST' && bodyEl) {
                    opts.headers = { 'Content-Type': 'application/json' };
                    opts.body = bodyEl.value;
                  }
                  var res = await fetch(pathKey, opts);
                  var text = await res.text();
                  var formatted = text;
                  try { formatted = JSON.stringify(JSON.parse(text), null, 2); } catch (_e) {}
                  out.textContent = 'HTTP ' + res.status + '\\n' + formatted;
                } catch (err) {
                  out.textContent = 'Error: ' + err.message;
                }
              });
              head.appendChild(tryBtn);
            }

            var desc = document.createElement('div');
            desc.className = 'desc';
            desc.textContent = op.summary || op.operationId || '';

            card.appendChild(head);
            card.appendChild(desc);
            if (bodyEl) card.appendChild(bodyEl);
            card.appendChild(out);
            container.appendChild(card);
          });
        });
      } catch (err) {
        container.textContent = 'Unable to load /api/storefront/openapi.json: ' + err.message;
      }
    })();
  </script>
</body>
</html>`;

  const csp = [
    "default-src 'self'",
    `script-src 'nonce-${nonce}'`,
    `style-src 'nonce-${nonce}'`,
    "connect-src 'self'",
    "frame-ancestors 'none'",
    "base-uri 'self'",
  ].join('; ');

  return { html, csp };
}
