#!/usr/bin/env node

/**
 * StateSet Webhooks — Standalone Webhook Receiver
 *
 * Receives webhooks from Shopify, Stripe, Checkout.com, Adyen, and WooCommerce,
 * verifies signatures, and syncs data into the local iCommerce database.
 *
 * Usage:
 *   stateset-webhooks --port 3000
 *   stateset-webhooks --stripe-secret whsec_... --port 3000
 *   stateset-webhooks --checkout-com-secret cko_whsec_... --port 3000
 *   stateset-webhooks --adyen-hmac-key 44782DEF... --port 3000
 *   stateset-webhooks --shopify-secret shpss_... --port 3000
 *   stateset-webhooks --woocommerce-secret wc_... --port 3000
 */

import { parseArgs } from 'node:util';
import http from 'node:http';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = dirname(__filename);

const { values: args } = parseArgs({
  options: {
    port: { type: 'string', short: 'p', default: '3000' },
    'stripe-secret': { type: 'string', default: process.env.STRIPE_WEBHOOK_SECRET || '' },
    'stripe-api-key': { type: 'string', default: process.env.STRIPE_SECRET_KEY || '' },
    'stripe-account-id': { type: 'string', default: process.env.STRIPE_ACCOUNT_ID || '' },
    'checkout-com-secret': {
      type: 'string',
      default: process.env.CHECKOUT_COM_WEBHOOK_SECRET || '',
    },
    'checkout-com-api-key': {
      type: 'string',
      default: process.env.CHECKOUT_COM_SECRET_KEY || '',
    },
    'checkout-com-channel-id': {
      type: 'string',
      default: process.env.CHECKOUT_COM_PROCESSING_CHANNEL_ID || '',
    },
    'adyen-hmac-key': { type: 'string', default: process.env.ADYEN_HMAC_KEY || '' },
    'adyen-api-key': { type: 'string', default: process.env.ADYEN_API_KEY || '' },
    'adyen-merchant-account': {
      type: 'string',
      default: process.env.ADYEN_MERCHANT_ACCOUNT || '',
    },
    'adyen-live-prefix': { type: 'string', default: process.env.ADYEN_LIVE_PREFIX || '' },
    'live-rail': { type: 'boolean', default: false },
    'no-gl-reconcile': { type: 'boolean', default: false },
    'inbox-db': { type: 'string', default: '' },
    'shopify-secret': { type: 'string', default: process.env.SHOPIFY_WEBHOOK_SECRET || '' },
    'woocommerce-secret': {
      type: 'string',
      default: process.env.WOOCOMMERCE_WEBHOOK_SECRET || '',
    },
    'max-body-bytes': { type: 'string', default: String(1024 * 1024) },
    db: { type: 'string', default: './store.db' },
    help: { type: 'boolean', short: 'h', default: false },
    version: { type: 'boolean', short: 'v', default: false },
  },
  strict: false,
  allowPositionals: true,
});

if (args.help) {
  console.log(`
StateSet Webhooks — Standalone Webhook Receiver

Usage:
  stateset-webhooks [options]

Options:
  -p, --port <port>               HTTP port (default: 3000)
  --stripe-secret <secret>        Stripe webhook signing secret (or STRIPE_WEBHOOK_SECRET)
  --stripe-api-key <key>          Stripe API key for --live-rail (or STRIPE_SECRET_KEY)
  --stripe-account-id <acct>      Optional Stripe Connect account ID (or STRIPE_ACCOUNT_ID)
  --checkout-com-secret <secret>  Checkout.com webhook signature key (or CHECKOUT_COM_WEBHOOK_SECRET)
  --checkout-com-api-key <key>    Checkout.com secret key for --live-rail (or CHECKOUT_COM_SECRET_KEY)
  --checkout-com-channel-id <id>  Optional Checkout.com processing channel ID (or CHECKOUT_COM_PROCESSING_CHANNEL_ID)
  --adyen-hmac-key <hex>          Adyen webhook hex HMAC key (or ADYEN_HMAC_KEY)
  --adyen-api-key <key>           Adyen Checkout API key for --live-rail (or ADYEN_API_KEY)
  --adyen-merchant-account <acct> Adyen merchant account for --live-rail (or ADYEN_MERCHANT_ACCOUNT)
  --adyen-live-prefix <prefix>    Adyen live URL prefix for --live-rail (or ADYEN_LIVE_PREFIX)
  --live-rail                     Use durable SQLite inbox + double-entry GL (Stripe, Checkout.com, Adyen)
  --no-gl-reconcile               Disable automatic GL posting when --live-rail is set
  --inbox-db <path>               SQLite path for durable rail inbox (default: <db>.<provider>-inbox.db)
  --shopify-secret <secret>       Shopify webhook signing secret (or SHOPIFY_WEBHOOK_SECRET)
  --woocommerce-secret <secret>   WooCommerce webhook signing secret (or WOOCOMMERCE_WEBHOOK_SECRET)
  --max-body-bytes <bytes>        Max request body size in bytes (default: 1048576)
  --db <path>                     Database path (default: ./store.db)
  -h, --help                      Show this help
  -v, --version                   Show version

Endpoints:
  POST /webhooks/stripe           Stripe webhook events
  GET  /reconcile/stripe          Stripe subledger <-> GL reconciliation (--live-rail only)
  POST /webhooks/checkout-com     Checkout.com webhook events
  GET  /reconcile/checkout-com    Checkout.com subledger <-> GL reconciliation (--live-rail only)
  POST /webhooks/adyen            Adyen webhook notifications
  GET  /reconcile/adyen           Adyen subledger <-> GL reconciliation (--live-rail only)
  POST /webhooks/shopify          Shopify webhook events
  POST /webhooks/woocommerce      WooCommerce webhook events
  GET  /health                    Health check
`);
  process.exit(0);
}

if (args.version) {
  const { createRequire } = await import('node:module');
  const require = createRequire(import.meta.url);
  const pkg = require(join(__dirname, '..', 'package.json'));
  console.log(`stateset-webhooks v${pkg.version}`);
  process.exit(0);
}

const PORT = parseInt(args.port, 10) || 3000;

// Lazy-load adapters and commerce only when needed
let stripeHandlers = null;
let stripeLiveRail = null;
let checkoutComHandlers = null;
let checkoutComLiveRail = null;
let adyenHandlers = null;
let adyenLiveRail = null;
let shopifyHandlers = null;
let woocommerceHandlers = null;

async function initAdapters() {
  if (args['live-rail']) {
    if (!args['stripe-secret'] && !args['checkout-com-secret'] && !args['adyen-hmac-key']) {
      console.error(
        '[webhooks] --live-rail requires at least one of --stripe-secret, --checkout-com-secret, or --adyen-hmac-key (fail-closed)',
      );
      process.exit(2);
    }
    const { Commerce: EmbeddedCommerce } = await import('@stateset/embedded');
    const embedded = new EmbeddedCommerce(args.db);
    const autoReconcileGl = !args['no-gl-reconcile'];

    if (args['stripe-secret']) {
      const { StripeLiveRail } = await import('../src/adapters/stripe/live-rail.js');
      const inboxPath = args['inbox-db'] || `${args.db}.stripe-inbox.db`;
      stripeLiveRail = new StripeLiveRail({
        commerce: embedded,
        config: {
          apiKey: args['stripe-api-key'] || undefined,
          webhookSecret: args['stripe-secret'],
          stripeAccountId: args['stripe-account-id'] || undefined,
        },
        store: inboxPath,
        autoReconcileGl,
      });
      console.log(
        `[webhooks] StripeLiveRail enabled (durable inbox: ${inboxPath}, GL reconcile: ${autoReconcileGl})`,
      );
    }

    if (args['checkout-com-secret']) {
      const { CheckoutComLiveRail } = await import('../src/adapters/checkout-com/live-rail.js');
      const inboxPath = args['inbox-db'] || `${args.db}.checkout-com-inbox.db`;
      checkoutComLiveRail = new CheckoutComLiveRail({
        commerce: embedded,
        config: {
          secretKey: args['checkout-com-api-key'] || undefined,
          webhookSecret: args['checkout-com-secret'],
          processingChannelId: args['checkout-com-channel-id'] || undefined,
        },
        store: inboxPath,
        autoReconcileGl,
      });
      console.log(
        `[webhooks] CheckoutComLiveRail enabled (durable inbox: ${inboxPath}, GL reconcile: ${autoReconcileGl})`,
      );
    }

    if (args['adyen-hmac-key']) {
      const { AdyenLiveRail } = await import('../src/adapters/adyen/live-rail.js');
      const inboxPath = args['inbox-db'] || `${args.db}.adyen-inbox.db`;
      adyenLiveRail = new AdyenLiveRail({
        commerce: embedded,
        config: {
          apiKey: args['adyen-api-key'] || undefined,
          merchantAccount: args['adyen-merchant-account'] || undefined,
          hmacKey: args['adyen-hmac-key'],
          livePrefix: args['adyen-live-prefix'] || undefined,
        },
        store: inboxPath,
        autoReconcileGl,
      });
      console.log(
        `[webhooks] AdyenLiveRail enabled (durable inbox: ${inboxPath}, GL reconcile: ${autoReconcileGl})`,
      );
    }

    return embedded;
  }

  // Import commerce engine
  const Commerce = (await import('../src/commerce.js')).default;
  const { IdMapStore } = await import('../src/adapters/id-map-store.js');

  const commerce = new Commerce({ dbPath: args.db });
  await commerce.init();

  const idMapStore = new IdMapStore(commerce.db);

  // Initialize Stripe handlers
  if (args['stripe-secret']) {
    const { createStripeWebhookHandlers } = await import('../src/adapters/stripe/webhooks.js');
    const { verifyStripeSignature } = await import('../src/adapters/stripe/signature.js');
    stripeHandlers = {
      handlers: createStripeWebhookHandlers(commerce, idMapStore),
      verify: (body, sig) => verifyStripeSignature(body, sig, args['stripe-secret']),
    };
    console.log('[webhooks] Stripe adapter enabled');
  }

  // Initialize Checkout.com handlers
  if (args['checkout-com-secret']) {
    const { createCheckoutComWebhookHandlers } =
      await import('../src/adapters/checkout-com/webhooks.js');
    const { verifyCheckoutComSignature } =
      await import('../src/adapters/checkout-com/signature.js');
    checkoutComHandlers = {
      handlers: createCheckoutComWebhookHandlers(commerce, idMapStore),
      verify: (body, sig) => verifyCheckoutComSignature(body, sig, args['checkout-com-secret']),
    };
    console.log('[webhooks] Checkout.com adapter enabled');
  }

  // Initialize Adyen handlers
  if (args['adyen-hmac-key']) {
    const { createAdyenWebhookHandlers, processAdyenNotificationEnvelope } =
      await import('../src/adapters/adyen/webhooks.js');
    const { verifyAdyenWebhookPayload } = await import('../src/adapters/adyen/signature.js');
    adyenHandlers = {
      handlers: createAdyenWebhookHandlers(commerce, idMapStore),
      processEnvelope: processAdyenNotificationEnvelope,
      verify: (body) => verifyAdyenWebhookPayload(body, args['adyen-hmac-key']),
    };
    console.log('[webhooks] Adyen adapter enabled');
  }

  // Initialize Shopify handlers
  if (args['shopify-secret']) {
    const { createShopifyWebhookHandlers } = await import('../src/adapters/shopify/webhooks.js');
    shopifyHandlers = {
      handlers: createShopifyWebhookHandlers(commerce, idMapStore),
      secret: args['shopify-secret'],
    };
    console.log('[webhooks] Shopify adapter enabled');
  }

  // Initialize WooCommerce handlers
  if (args['woocommerce-secret']) {
    const { createWooCommerceWebhookHandlers, verifyWooCommerceSignature } =
      await import('../src/adapters/woocommerce/webhooks.js');
    woocommerceHandlers = {
      handlers: createWooCommerceWebhookHandlers(commerce, idMapStore),
      verify: (body, sig) => verifyWooCommerceSignature(body, sig, args['woocommerce-secret']),
    };
    console.log('[webhooks] WooCommerce adapter enabled');
  }

  return commerce;
}

const MAX_BODY_BYTES = Math.max(1024, parseInt(args['max-body-bytes'], 10) || 1024 * 1024);

/**
 * Read full request body as string with a strict byte limit.
 */
function readBody(req, maxBytes = MAX_BODY_BYTES) {
  return new Promise((resolve, reject) => {
    const contentLength = Number.parseInt(req.headers?.['content-length'], 10);
    if (Number.isFinite(contentLength) && contentLength > maxBytes) {
      const err = new Error(`Payload too large (limit ${maxBytes} bytes)`);
      err.statusCode = 413;
      req.destroy();
      reject(err);
      return;
    }

    const chunks = [];
    let totalBytes = 0;
    let settled = false;

    req.on('data', (chunk) => {
      if (settled) return;
      const buf = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
      totalBytes += buf.length;
      if (totalBytes > maxBytes) {
        settled = true;
        const err = new Error(`Payload too large (limit ${maxBytes} bytes)`);
        err.statusCode = 413;
        req.destroy();
        reject(err);
        return;
      }
      chunks.push(buf);
    });
    req.on('end', () => {
      if (settled) return;
      settled = true;
      resolve(Buffer.concat(chunks).toString('utf-8'));
    });
    req.on('error', (err) => {
      if (settled) return;
      settled = true;
      reject(err);
    });
  });
}

/**
 * Send JSON response.
 */
function sendJson(res, status, data) {
  res.writeHead(status, { 'Content-Type': 'application/json' });
  res.end(JSON.stringify(data));
}

/**
 * Handle incoming webhook requests.
 */
async function handleRequest(req, res) {
  const url = new URL(req.url, `http://localhost:${PORT}`);

  // Health check
  if (url.pathname === '/health' && req.method === 'GET') {
    return sendJson(res, 200, {
      status: 'ok',
      adapters: {
        stripe: !!(stripeHandlers || stripeLiveRail),
        stripeLiveRail: !!stripeLiveRail,
        checkoutCom: !!(checkoutComHandlers || checkoutComLiveRail),
        checkoutComLiveRail: !!checkoutComLiveRail,
        adyen: !!(adyenHandlers || adyenLiveRail),
        adyenLiveRail: !!adyenLiveRail,
        shopify: !!shopifyHandlers,
        woocommerce: !!woocommerceHandlers,
      },
    });
  }

  // Stripe subledger <-> General Ledger tie-out (--live-rail)
  if (url.pathname === '/reconcile/stripe' && req.method === 'GET') {
    if (!stripeLiveRail) {
      return sendJson(res, 503, { error: 'StripeLiveRail is not enabled (pass --live-rail)' });
    }
    try {
      const asOfDate = url.searchParams.get('asOfDate') || undefined;
      const currency = url.searchParams.get('currency') || 'USD';
      const report = await stripeLiveRail.reconcile({ asOfDate, currency });
      return sendJson(res, 200, report);
    } catch (error) {
      return sendJson(res, 500, { error: error.message });
    }
  }

  // Checkout.com subledger <-> General Ledger tie-out (--live-rail)
  if (url.pathname === '/reconcile/checkout-com' && req.method === 'GET') {
    if (!checkoutComLiveRail) {
      return sendJson(res, 503, {
        error: 'CheckoutComLiveRail is not enabled (pass --live-rail --checkout-com-secret ...)',
      });
    }
    try {
      const asOfDate = url.searchParams.get('asOfDate') || undefined;
      const currency = url.searchParams.get('currency') || 'USD';
      const report = await checkoutComLiveRail.reconcile({ asOfDate, currency });
      return sendJson(res, 200, report);
    } catch (error) {
      return sendJson(res, 500, { error: error.message });
    }
  }

  // Adyen subledger <-> General Ledger tie-out (--live-rail)
  if (url.pathname === '/reconcile/adyen' && req.method === 'GET') {
    if (!adyenLiveRail) {
      return sendJson(res, 503, {
        error: 'AdyenLiveRail is not enabled (pass --live-rail --adyen-hmac-key ...)',
      });
    }
    try {
      const asOfDate = url.searchParams.get('asOfDate') || undefined;
      const currency = url.searchParams.get('currency') || 'EUR';
      const report = await adyenLiveRail.reconcile({ asOfDate, currency });
      return sendJson(res, 200, report);
    } catch (error) {
      return sendJson(res, 500, { error: error.message });
    }
  }

  // Only accept POST to webhook endpoints
  if (req.method !== 'POST') {
    return sendJson(res, 405, { error: 'Method not allowed' });
  }

  let rawBody;
  try {
    rawBody = await readBody(req);
  } catch (error) {
    if (error?.statusCode === 413) {
      return sendJson(res, 413, { error: 'Payload too large', maxBytes: MAX_BODY_BYTES });
    }
    return sendJson(res, 400, { error: 'Failed to read request body' });
  }

  try {
    // Stripe webhooks
    if (url.pathname === '/webhooks/stripe') {
      if (stripeLiveRail) {
        const sig = req.headers['stripe-signature'];
        try {
          const outcome = await stripeLiveRail.processWebhook(rawBody, sig);
          return sendJson(res, 200, { received: true, ...outcome });
        } catch (error) {
          const statusCode = error?.statusCode || 500;
          return sendJson(res, statusCode, { error: error.message });
        }
      }

      if (!stripeHandlers) {
        return sendJson(res, 503, { error: 'Stripe adapter not configured' });
      }

      const sig = req.headers['stripe-signature'];
      const verification = stripeHandlers.verify(rawBody, sig);
      if (!verification.valid) {
        return sendJson(res, 401, { error: 'Invalid signature', detail: verification.error });
      }

      const payload = JSON.parse(rawBody);
      const eventType = payload.type;
      const handler = stripeHandlers.handlers[eventType];

      if (!handler) {
        return sendJson(res, 200, { received: true, action: 'ignored', eventType });
      }

      const result = await handler(payload);
      return sendJson(res, 200, { received: true, ...result });
    }

    // Checkout.com webhooks
    if (url.pathname === '/webhooks/checkout-com') {
      if (checkoutComLiveRail) {
        const sig = req.headers['cko-signature'];
        const auth = req.headers.authorization;
        try {
          const outcome = await checkoutComLiveRail.processWebhook(rawBody, sig, {
            authorizationHeader: auth,
          });
          return sendJson(res, 200, { received: true, ...outcome });
        } catch (error) {
          const statusCode = error?.statusCode || 500;
          return sendJson(res, statusCode, { error: error.message });
        }
      }

      if (!checkoutComHandlers) {
        return sendJson(res, 503, { error: 'Checkout.com adapter not configured' });
      }

      const sig = req.headers['cko-signature'];
      const verification = checkoutComHandlers.verify(rawBody, sig);
      if (!verification.valid) {
        return sendJson(res, 401, { error: 'Invalid signature', detail: verification.error });
      }

      const payload = JSON.parse(rawBody);
      const eventType = payload.type;
      const handler = checkoutComHandlers.handlers[eventType];
      if (!handler) {
        return sendJson(res, 200, { received: true, action: 'ignored', eventType });
      }

      const result = await handler(payload);
      return sendJson(res, 200, { received: true, ...result });
    }

    // Adyen webhooks
    if (url.pathname === '/webhooks/adyen') {
      if (adyenLiveRail) {
        try {
          const outcome = await adyenLiveRail.processWebhook(rawBody);
          return sendJson(res, 200, { received: true, ...outcome });
        } catch (error) {
          const statusCode = error?.statusCode || 500;
          return sendJson(res, statusCode, { error: error.message });
        }
      }

      if (!adyenHandlers) {
        return sendJson(res, 503, { error: 'Adyen adapter not configured' });
      }

      const verification = adyenHandlers.verify(rawBody);
      if (!verification.valid) {
        return sendJson(res, 401, { error: 'Invalid signature', detail: verification.error });
      }

      const payload = JSON.parse(rawBody);
      const outcome = await adyenHandlers.processEnvelope(payload, adyenHandlers.handlers);
      return sendJson(res, 200, { received: true, ...outcome });
    }

    // Shopify webhooks
    if (url.pathname === '/webhooks/shopify') {
      if (!shopifyHandlers) {
        return sendJson(res, 503, { error: 'Shopify adapter not configured' });
      }

      const topic = req.headers['x-shopify-topic'];
      const handler = shopifyHandlers.handlers[topic];

      if (!handler) {
        return sendJson(res, 200, { received: true, action: 'ignored', topic });
      }

      const payload = JSON.parse(rawBody);
      const result = await handler(payload);
      return sendJson(res, 200, { received: true, ...result });
    }

    // WooCommerce webhooks
    if (url.pathname === '/webhooks/woocommerce') {
      if (!woocommerceHandlers) {
        return sendJson(res, 503, { error: 'WooCommerce adapter not configured' });
      }

      const sig = req.headers['x-wc-webhook-signature'];
      const verification = woocommerceHandlers.verify(rawBody, sig);
      if (!verification.valid) {
        return sendJson(res, 401, { error: 'Invalid signature', detail: verification.error });
      }

      const topic = req.headers['x-wc-webhook-topic'];
      const handler = woocommerceHandlers.handlers[topic];

      if (!handler) {
        return sendJson(res, 200, { received: true, action: 'ignored', topic });
      }

      const payload = JSON.parse(rawBody);
      const result = await handler(payload);
      return sendJson(res, 200, { received: true, ...result });
    }

    return sendJson(res, 404, { error: 'Not found' });
  } catch (error) {
    console.error(`[webhooks] Error: ${error.message}`);
    return sendJson(res, 500, { error: 'Internal server error' });
  }
}

// Start server
const commerce = await initAdapters();

const server = http.createServer(handleRequest);

server.listen(PORT, () => {
  console.log(`[webhooks] Listening on port ${PORT}`);
  console.log(`[webhooks] Database: ${args.db}`);
  console.log(`[webhooks] Endpoints:`);
  if (stripeHandlers || stripeLiveRail) {
    console.log(`  POST http://localhost:${PORT}/webhooks/stripe`);
  }
  if (stripeLiveRail) console.log(`  GET  http://localhost:${PORT}/reconcile/stripe`);
  if (checkoutComHandlers || checkoutComLiveRail) {
    console.log(`  POST http://localhost:${PORT}/webhooks/checkout-com`);
  }
  if (checkoutComLiveRail) console.log(`  GET  http://localhost:${PORT}/reconcile/checkout-com`);
  if (adyenHandlers || adyenLiveRail) {
    console.log(`  POST http://localhost:${PORT}/webhooks/adyen`);
  }
  if (adyenLiveRail) console.log(`  GET  http://localhost:${PORT}/reconcile/adyen`);
  if (shopifyHandlers) console.log(`  POST http://localhost:${PORT}/webhooks/shopify`);
  if (woocommerceHandlers) console.log(`  POST http://localhost:${PORT}/webhooks/woocommerce`);
  console.log(`  GET  http://localhost:${PORT}/health`);
});

// Graceful shutdown
function shutdown(signal) {
  console.log(`\n[webhooks] ${signal} received, shutting down...`);
  server.close(() => {
    if (stripeLiveRail) {
      stripeLiveRail.close();
    }
    if (checkoutComLiveRail) {
      checkoutComLiveRail.close();
    }
    if (adyenLiveRail) {
      adyenLiveRail.close();
    }
    if (commerce && typeof commerce.close === 'function') {
      commerce.close();
    }
    process.exit(0);
  });

  // Force exit after 5 seconds
  setTimeout(() => {
    console.error('[webhooks] Forced shutdown after timeout');
    process.exit(1);
  }, 5000).unref();
}

process.on('SIGINT', () => shutdown('SIGINT'));
process.on('SIGTERM', () => shutdown('SIGTERM'));
