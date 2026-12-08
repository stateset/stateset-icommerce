/**
 * Canonical StateSet iCommerce Server (Rex-style persistent commerce server).
 *
 * Exposes a single unified HTTP / Unix-socket server combining:
 *   - Mobile Console API (`/api/auth/*`, `/api/ai/*`, `/api/chats*`,
 *     `/api/autonomous/*`, `/api/mobile/*`, `/api/integrations/*`,
 *     `/api/analytics/*`, `/api/notifications/*`)
 *   - Rex-style device pairing (`POST /api/auth/pair`, `/api/server/pairings`,
 *     `/api/server/clients`)
 *   - Live unified event stream (`GET /api/events`, SSE with `Last-Event-ID`)
 *   - Streamable HTTP MCP endpoint (`POST /mcp`, sharing the same `Commerce`
 *     database and paired principal auth)
 *   - Live `@stateset/embedded` commerce store (`store.db`)
 */

import http from 'node:http';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { CLI_VERSION } from '../config.js';
import { openSqliteDatabase } from './sqlite.js';
import { ServerStateStore, compareDecimalStrings } from './store.js';
import { ServerEventBus } from './event-bus.js';
import { AgentTurnManager } from './turn-manager.js';
import { ServerAutonomousRunner } from './loop-runner.js';
import { buildMcpServerCatalog } from './mcp-catalog.js';
import {
  buildAuthProfile,
  buildClearSessionCookies,
  buildSessionCookie,
  extractPresentedToken,
  extractTailscaleIdentity,
  hasRole,
  isLoopbackRemoteAddress,
} from './auth.js';
import { buildPairingDeepLink } from './qr.js';
import { renderOperatorDashboard } from './dashboard.js';
import { OutboundWebhookDispatcher } from './outbound-webhooks.js';
import { PushNotificationDispatcher } from './push-relay.js';
import {
  calculateStorefrontQuote,
  currencyMinorDecimals,
  formatScaledDecimal,
  parseDecimalToScaled,
} from './storefront.js';
import { TransactionalEmailService } from './email-mailer.js';
import { ProductMediaStorage } from './media-storage.js';
import { resolveRegionalTaxRule, resolveZoneShippingOptions } from './shipping-tax.js';
import { handleCommerceRoutes } from './routes/commerce.js';
import { handleCustomerAccountRoutes } from './routes/customer-account.js';
import { handleEmailShippingTaxRoutes } from './routes/email-shipping-tax.js';
import { handleMediaRoutes } from './routes/media.js';
import { handlePosRoutes } from './routes/pos.js';
import { handleStorefrontRoutes } from './routes/storefront.js';
import { handleWebhookRoutes } from './routes/webhooks.js';
import { handleOpsRoutes } from './routes/ops.js';

export const DEFAULT_SERVER_PORT = 3847;
export const DEFAULT_SERVER_HOST = '127.0.0.1';

const MAX_JSON_BODY_BYTES = 12 * 1024 * 1024; // Allow photo attachments in chat

const SECURITY_HEADERS = Object.freeze({
  'X-Content-Type-Options': 'nosniff',
  'X-Frame-Options': 'DENY',
  'Referrer-Policy': 'strict-origin-when-cross-origin',
});

function sendJson(res, status, data, extraHeaders = {}) {
  if (res.writableEnded) return;
  const payload = JSON.stringify(data);
  res.writeHead(status, {
    'Content-Type': 'application/json; charset=utf-8',
    'Cache-Control': 'no-store',
    ...SECURITY_HEADERS,
    ...extraHeaders,
  });
  res.end(payload);
}

async function readRawBody(req, maxBytes = MAX_JSON_BODY_BYTES) {
  const chunks = [];
  let bytes = 0;
  for await (const chunk of req) {
    const buf = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk, 'utf8');
    bytes += buf.byteLength;
    if (bytes > maxBytes) {
      const err = new Error('Request payload exceeds maximum size');
      err.statusCode = 413;
      throw err;
    }
    chunks.push(buf);
  }
  return Buffer.concat(chunks);
}

async function readJsonBody(req, maxBytes = MAX_JSON_BODY_BYTES) {
  const rawBuf = await readRawBody(req, maxBytes);
  const raw = rawBuf.toString('utf8');
  if (!raw.trim()) return {};
  try {
    const parsed = JSON.parse(raw);
    if (parsed === null || typeof parsed !== 'object') {
      const err = new Error('Expected JSON object body');
      err.statusCode = 400;
      throw err;
    }
    return parsed;
  } catch (err) {
    if (err.statusCode) throw err;
    const parseErr = new Error('Invalid JSON body');
    parseErr.statusCode = 400;
    throw parseErr;
  }
}

function isRequestHttps(req) {
  const proto = String(req.headers['x-forwarded-proto'] || '')
    .split(',')[0]
    .trim()
    .toLowerCase();
  return proto === 'https' || Boolean(req.socket?.encrypted);
}

function parseIntParam(raw, fallback, { min = 0, max = 500 } = {}) {
  if (raw === null || raw === undefined || raw === '') return fallback;
  const n = Number.parseInt(String(raw), 10);
  if (!Number.isFinite(n)) return fallback;
  return Math.max(min, Math.min(n, max));
}

function parseOffsetCursor(cursor) {
  if (!cursor) return 0;
  const n = Number.parseInt(String(cursor), 10);
  return Number.isFinite(n) && n >= 0 ? n : 0;
}

function paginateArray(items, { limit = 50, cursor = null } = {}) {
  const offset = parseOffsetCursor(cursor);
  const clampedLimit = Math.max(1, Math.min(limit, 200));
  const slice = items.slice(offset, offset + clampedLimit);
  const hasMore = offset + clampedLimit < items.length;
  return {
    items: slice,
    total: items.length,
    nextCursor: hasMore ? String(offset + clampedLimit) : null,
    hasMore,
    complete: !hasMore,
  };
}

function sanitizeSearchQuery(raw) {
  if (typeof raw !== 'string') return '';
  return raw.trim().toLowerCase();
}

function safeCommerceList(fn) {
  return Promise.resolve()
    .then(fn)
    .then((rows) => (Array.isArray(rows) ? rows : []))
    .catch(() => []);
}

function safeCommerceCall(fn, fallback = null) {
  return Promise.resolve()
    .then(fn)
    .then((value) => (value === undefined ? fallback : value))
    .catch(() => fallback);
}

function getPromotionsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.promotions === 'function') return commerce.promotions();
  if (commerce.promotions && typeof commerce.promotions === 'object') return commerce.promotions;
  return null;
}

function getShipmentsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.shipments === 'function') return commerce.shipments();
  if (commerce.shipments && typeof commerce.shipments === 'object') return commerce.shipments;
  return null;
}

function getCartsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.carts === 'function') return commerce.carts();
  if (commerce.carts && typeof commerce.carts === 'object') return commerce.carts;
  return null;
}

function getInvoicesApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.invoices === 'function') return commerce.invoices();
  if (commerce.invoices && typeof commerce.invoices === 'object') return commerce.invoices;
  return null;
}

/**
 * Create a unified StateSet iCommerce Server instance.
 *
 * @param {Object} [options]
 * @param {string} [options.host='127.0.0.1']
 * @param {number} [options.port=3847]
 * @param {string | null} [options.socketPath=null] - Optional Unix domain socket path
 * @param {string} [options.dbPath=':memory:'] - Path to commerce store.db
 * @param {string} [options.stateDbPath=':memory:'] - Path to server state SQLite DB
 * @param {string} [options.serverName] - Human-friendly server label
 * @param {boolean} [options.allowApply=false] - Allow mutating commerce tools
 * @param {boolean} [options.seedDemo=false] - Seed demo commerce data on empty ephemeral store
 * @param {boolean} [options.enableMcp=true] - Mount Streamable HTTP MCP at /mcp
 * @param {string} [options.toolProfile='core'] - MCP tool profile
 * @param {string[]} [options.toolDomains=[]] - Extra MCP tool domains
 * @param {boolean} [options.trustTailscaleHeaders=false] - Trust Tailscale-User-Login on loopback
 * @param {string[]} [options.allowedTailscaleUsers=[]] - Optional allowlist of Tailscale logins
 * @param {boolean} [options.allowAnonymousLoopback=false] - Allow unauthenticated loopback calls (dev only)
 * @param {string | null} [options.publicUrl=null] - Public/Tailscale HTTPS URL advertised in pairing links
 * @param {string | null} [options.pushRelayUrl=null] - Optional stateless push relay endpoint
 * @param {string} [options.model] - Default LLM model for agent turns
 * @param {any} [options.commerce=null] - Optional pre-created Commerce instance
 * @param {Function | null} [options.turnExecutor=null] - Optional custom agent turn executor
 * @param {Function | null} [options.agentStreamFn=null] - Optional runAgentStream override
 * @param {Array<{ name?: string, token: string, role?: string }>} [options.bootstrapPrincipals=[]]
 */
export async function createIcommerceServer(options = {}) {
  const {
    host = DEFAULT_SERVER_HOST,
    port = DEFAULT_SERVER_PORT,
    socketPath = null,
    dbPath = ':memory:',
    stateDbPath = ':memory:',
    serverName = null,
    allowApply = false,
    seedDemo = false,
    enableMcp = true,
    toolProfile = 'core',
    toolDomains = [],
    kernel = null,
    trustTailscaleHeaders = false,
    allowedTailscaleUsers = [],
    allowAnonymousLoopback = false,
    publicUrl = null,
    pushRelayUrl = null,
    backupDir = null,
    backupIntervalMs = 0,
    backupRetainCount = 14,
    model = undefined,
    useLlm = null,
    commerce: providedCommerce = null,
    turnExecutor = null,
    loopExecutor = null,
    agentStreamFn = null,
    enableSchedulerTicker = true,
    scheduleTickMs = 30_000,
    authRateLimitMax = 20,
    authRateLimitWindowMs = 5 * 60_000,
    stripeSecretKey = process.env.STATESET_STRIPE_SECRET_KEY || null,
    stripeApiBaseUrl = 'https://api.stripe.com',
    stripeFetch = null,
    mediaDir = null,
    emailConfig = {},
    emailFetch = fetch,
    bootstrapPrincipals = [],
  } = options;

  const startedAt = Date.now();
  const store = new ServerStateStore({ dbPath: stateDbPath, serverName });
  const eventBus = new ServerEventBus({ store });
  const outboundWebhooks = new OutboundWebhookDispatcher({ store, eventBus });
  const resolvedMediaDir =
    mediaDir ||
    (stateDbPath && stateDbPath !== ':memory:'
      ? path.join(path.dirname(path.resolve(stateDbPath)), 'media')
      : null);
  const mediaStorage = new ProductMediaStorage({ mediaDir: resolvedMediaDir });
  const emailService = new TransactionalEmailService({
    store,
    eventBus,
    envDefaults: emailConfig,
    fetchImpl: emailFetch,
  });

  // Bootstrap any explicitly supplied tokens (idempotent by token hash).
  for (const entry of bootstrapPrincipals) {
    if (!entry?.token) continue;
    if (!store.findPrincipalByToken(entry.token)) {
      store.createPrincipal({
        name: entry.name || 'Bootstrap Admin',
        role: entry.role || 'admin',
        clientType: entry.clientType || 'cli',
        token: entry.token,
      });
    }
  }

  // Open or reuse the @stateset/embedded Commerce store.
  let commerce = providedCommerce;
  let ephemeralDir = null;
  let resolvedDbPath = dbPath;

  if (!commerce) {
    try {
      const [{ Commerce }, demoMod] = await Promise.all([
        import('@stateset/embedded'),
        seedDemo ? import('../seeds/demo.js') : Promise.resolve(null),
      ]);
      if (dbPath === ':memory:') {
        ephemeralDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-icommerce-server-'));
        resolvedDbPath = path.join(ephemeralDir, 'store.db');
      } else {
        fs.mkdirSync(path.dirname(path.resolve(dbPath)), { recursive: true });
      }
      commerce = new Commerce(resolvedDbPath);
      if (seedDemo && demoMod?.seedDemoData) {
        await demoMod.seedDemoData(commerce, { quiet: true });
        // Ensure seeded demo products are active and starter orders exist for live inspection.
        try {
          const existingOrders = await safeCommerceList(() => commerce.orders.list());
          if (existingOrders.length === 0) {
            const [products, customers] = await Promise.all([
              safeCommerceList(() => commerce.products.list()),
              safeCommerceList(() => commerce.customers.list()),
            ]);
            for (const prod of products) {
              if (
                prod?.id &&
                prod.status !== 'active' &&
                typeof commerce.products.activate === 'function'
              ) {
                await commerce.products.activate(prod.id).catch(() => undefined);
              }
            }
            const starterOrders = [
              {
                sku: 'WBH-001',
                name: 'Wireless Bluetooth Headphones',
                quantity: 1,
                unitPrice: 79.99,
              },
              { sku: 'MK-001', name: 'Mechanical Keyboard', quantity: 2, unitPrice: 89.99 },
              { sku: 'SLB-4PK', name: 'Smart LED Bulb 4-Pack', quantity: 3, unitPrice: 34.99 },
            ];
            const createdOrders = [];
            for (let i = 0; i < Math.min(starterOrders.length, customers.length); i += 1) {
              const customer = customers[i];
              const item = starterOrders[i];
              if (customer?.id) {
                const ord = await commerce.orders
                  .create({ customerId: customer.id, items: [item], currency: 'USD' })
                  .catch(() => null);
                if (ord) createdOrders.push(ord);
              }
            }
            // Seed one completed payment on the first starter order so Payments UI has live data.
            const payOrder = createdOrders[0];
            if (payOrder?.id && commerce.payments) {
              const payAmt = String(payOrder.totalAmountExact ?? payOrder.totalAmount ?? '79.99');
              const createdPay =
                typeof commerce.payments.createExact === 'function'
                  ? await commerce.payments
                      .createExact({
                        orderId: payOrder.id,
                        amount: payAmt,
                        currency: payOrder.currency || 'USD',
                        paymentMethod: 'credit_card',
                      })
                      .catch(() => null)
                  : await commerce.payments
                      .create({
                        orderId: payOrder.id,
                        amount: Number(payAmt),
                        currency: payOrder.currency || 'USD',
                        method: 'credit_card',
                      })
                      .catch(() => null);
              if (createdPay?.id && typeof commerce.payments.markCompleted === 'function') {
                await commerce.payments.markCompleted(createdPay.id).catch(() => undefined);
              }
            }
            // Ship the third demo order and open one sample pending return so Returns UI has live data.
            const shipCandidate = createdOrders[2];
            if (shipCandidate?.id && shipCandidate.items?.[0]?.id && commerce.returns?.create) {
              await commerce.orders.ship(shipCandidate.id, '1ZDEMO987654').catch(() => undefined);
              await commerce.returns
                .create({
                  orderId: shipCandidate.id,
                  reason: 'damaged',
                  reasonDetails: 'Outer box damaged in transit',
                  items: [{ orderItemId: shipCandidate.items[0].id, quantity: 1 }],
                })
                .catch(() => undefined);
            }
          }
        } catch {
          // Non-fatal demo enrichment failure.
        }
      }
    } catch {
      commerce = null;
    }
  }

  // Optionally mount live MCP Streamable HTTP handler on /mcp sharing the same store.
  let mcpNodeHandler = null;
  if (enableMcp && commerce) {
    try {
      const [
        { createMcpHandler },
        { toNodeHandler },
        { createStatesetMcpServer },
        { createStatesetV2McpServer },
      ] = await Promise.all([
        import('@modelcontextprotocol/server'),
        import('@modelcontextprotocol/node'),
        import('../mcp-server.js'),
        import('../mcp/v2-server.js'),
      ]);
      const mcpHandler = createMcpHandler(
        () =>
          createStatesetV2McpServer({
            commerce,
            dbPath: resolvedDbPath,
            allowApply,
            kernel,
            toolProfile,
            toolDomains,
            createServer: createStatesetMcpServer,
          }),
        { legacy: 'stateless' },
      );
      mcpNodeHandler = toNodeHandler(mcpHandler);
    } catch {
      mcpNodeHandler = null;
    }
  }

  let duplicateWebhooksCount = 0;
  const storefrontRateBuckets = new Map();

  function checkPublicStorefrontRateLimit(req, res, bucket, maxRequests = 60, windowMs = 60_000) {
    const ip = String(req.socket?.remoteAddress || 'unknown');
    const key = `${bucket}:${ip}`;
    const now = Date.now();
    const prev = storefrontRateBuckets.get(key) || [];
    const fresh = prev.filter((ts) => now - ts < windowMs);
    if (fresh.length >= maxRequests) {
      const retryAfterSec = Math.max(1, Math.ceil((windowMs - (now - fresh[0])) / 1000));
      res.setHeader('Retry-After', String(retryAfterSec));
      sendJson(res, 429, { error: 'Too many requests. Please slow down.', retryAfterSec });
      return false;
    }
    fresh.push(now);
    storefrontRateBuckets.set(key, fresh);
    if (storefrontRateBuckets.size > 2000) {
      const oldestKey = storefrontRateBuckets.keys().next().value;
      if (oldestKey) storefrontRateBuckets.delete(oldestKey);
    }
    return true;
  }

  async function listPublicStorefrontProducts({ query = '' } = {}) {
    if (!commerce?.products) return [];
    const sf = store.getStorefrontConfig();
    const decimals = currencyMinorDecimals(sf.currency);
    const activeProducts =
      typeof commerce.products.listActive === 'function'
        ? await safeCommerceList(() => commerce.products.listActive())
        : (await safeCommerceList(() => commerce.products.list())).filter(
            (p) => String(p?.status || '').toLowerCase() === 'active',
          );
    const q = String(query || '')
      .trim()
      .toLowerCase();
    const mediaMap = store.getProductMediaMap();
    const catalog = [];
    for (const prod of activeProducts) {
      let averageRating = null;
      let reviewCount = 0;
      if (typeof commerce.reviews?.getSummary === 'function') {
        try {
          const summary = await commerce.reviews.getSummary(prod.id);
          if (summary && Number(summary.totalReviews) > 0) {
            reviewCount = Number(summary.totalReviews) || 0;
            averageRating = Number(summary.averageRating) || 0;
          }
        } catch {
          // Ignore if reviews table is unavailable.
        }
      }
      const variants =
        typeof commerce.products.getVariants === 'function'
          ? await safeCommerceList(() => commerce.products.getVariants(prod.id))
          : Array.isArray(prod.variants)
            ? prod.variants
            : [];
      for (const variant of variants) {
        if (!variant?.sku) continue;
        const rawPrice = variant.priceExact ?? variant.price ?? '0.00';
        let price = '0.00';
        try {
          price = formatScaledDecimal(parseDecimalToScaled(rawPrice, 'price'), decimals);
        } catch {
          price = formatScaledDecimal(0n, decimals);
        }
        let availableQty = null;
        let inStock = true;
        if (typeof commerce.inventory?.getStock === 'function') {
          try {
            const stock = await commerce.inventory.getStock(variant.sku);
            if (stock && stock.totalAvailable !== undefined && stock.totalAvailable !== null) {
              const avail = Number.parseInt(String(stock.totalAvailable), 10);
              if (Number.isFinite(avail)) {
                availableQty = Math.max(0, avail);
                inStock = availableQty > 0;
              }
            }
          } catch {
            // Untracked SKU defaults to inStock = true.
          }
        }
        const media = mediaMap.get(String(variant.sku)) || null;
        const variantLabel =
          variant.name && variant.name !== prod.name ? String(variant.name) : null;
        const entry = {
          productId: prod.id,
          variantId: variant.id || null,
          sku: String(variant.sku),
          slug: prod.slug || null,
          productName: prod.name,
          variantName: variantLabel,
          name: variantLabel ? `${prod.name} — ${variantLabel}` : prod.name,
          description: prod.description || '',
          imageUrl: media?.imageUrl || null,
          imageAlt: media?.altText || prod.name,
          price,
          currency: sf.currency,
          availableQty,
          inStock,
          averageRating,
          reviewCount,
        };
        if (q) {
          const hay =
            `${entry.name} ${entry.sku} ${entry.description} ${entry.slug || ''}`.toLowerCase();
          if (!hay.includes(q)) continue;
        }
        catalog.push(entry);
      }
    }
    return catalog;
  }

  async function resolveStorefrontQuote({
    items,
    couponCode = null,
    giftCardCode = null,
    shippingCountry = null,
    shippingRegion = null,
    shippingMethod = null,
    inPerson = false,
  } = {}) {
    if (!commerce?.products) {
      const err = new Error('Commerce store unavailable.');
      err.statusCode = 503;
      throw err;
    }
    if (!Array.isArray(items) || items.length === 0 || items.length > 50) {
      const err = new Error('Provide between 1 and 50 cart items.');
      err.statusCode = 400;
      throw err;
    }

    const sf = store.getStorefrontConfig();
    const resolvedItems = [];
    const outOfStock = [];
    const mergedBySku = new Map();

    for (const raw of items) {
      const sku = typeof raw?.sku === 'string' ? raw.sku.trim() : '';
      const qty = Number.parseInt(String(raw?.quantity ?? 0), 10);
      if (!sku || !Number.isInteger(qty) || qty <= 0 || qty > 1000) {
        const err = new Error('Each item must specify a valid sku and integer quantity (1..1000).');
        err.statusCode = 400;
        throw err;
      }
      mergedBySku.set(sku, (mergedBySku.get(sku) || 0) + qty);
    }

    for (const [sku, quantity] of mergedBySku.entries()) {
      let variant = null;
      if (typeof commerce.products.getVariantBySku === 'function') {
        try {
          variant = await commerce.products.getVariantBySku(sku);
        } catch {
          variant = null;
        }
      }
      if (!variant) {
        const err = new Error(`Product SKU not found: ${sku}`);
        err.statusCode = 404;
        throw err;
      }
      const parent =
        variant.productId && typeof commerce.products.get === 'function'
          ? await commerce.products.get(variant.productId).catch(() => null)
          : null;
      if (parent && String(parent.status || '').toLowerCase() !== 'active') {
        const err = new Error(`Product SKU is not available: ${sku}`);
        err.statusCode = 400;
        throw err;
      }
      let tracked = false;
      if (typeof commerce.inventory?.getStock === 'function') {
        try {
          const stock = await commerce.inventory.getStock(sku);
          if (stock && stock.totalAvailable !== undefined && stock.totalAvailable !== null) {
            const avail = Math.max(0, Number.parseInt(String(stock.totalAvailable), 10) || 0);
            tracked = true;
            if (avail < quantity) {
              outOfStock.push({ sku, requested: quantity, available: avail });
            }
          }
        } catch {
          // Untracked SKU.
        }
      }
      resolvedItems.push({
        sku,
        name: variant.name || parent?.name || sku,
        quantity,
        unitPrice: String(variant.priceExact ?? variant.price ?? '0.00'),
        tracked,
      });
    }

    let promotion = null;
    let couponWarning = null;
    const cleanCode =
      typeof couponCode === 'string' && couponCode.trim() ? couponCode.trim().toUpperCase() : null;
    if (cleanCode) {
      const promosApi = getPromotionsApi(commerce);
      try {
        const coupon =
          typeof promosApi?.validateCoupon === 'function'
            ? await promosApi.validateCoupon(cleanCode)
            : typeof promosApi?.getCouponByCode === 'function'
              ? await promosApi.getCouponByCode(cleanCode)
              : null;
        if (coupon?.promotionId && typeof promosApi?.get === 'function') {
          const foundPromo = await promosApi.get(coupon.promotionId);
          if (foundPromo && String(foundPromo.status || '').toLowerCase() === 'active') {
            promotion = foundPromo;
          } else {
            couponWarning = `Coupon ${cleanCode} is inactive.`;
          }
        } else {
          couponWarning = `Coupon ${cleanCode} is invalid or expired.`;
        }
      } catch {
        couponWarning = `Coupon ${cleanCode} is invalid or expired.`;
      }
    }

    let giftCard = null;
    let giftCardWarning = null;
    const cleanGiftCode =
      typeof giftCardCode === 'string' && giftCardCode.trim()
        ? giftCardCode.trim().toUpperCase()
        : null;
    if (cleanGiftCode) {
      try {
        const foundCard =
          typeof commerce.giftCards?.getByCode === 'function'
            ? await commerce.giftCards.getByCode(cleanGiftCode)
            : null;
        if (!foundCard) {
          giftCardWarning = `Gift card ${cleanGiftCode} was not found.`;
        } else if (String(foundCard.status || '').toLowerCase() !== 'active') {
          giftCardWarning = `Gift card ${cleanGiftCode} is ${foundCard.status || 'inactive'}.`;
        } else if (
          foundCard.currency &&
          String(foundCard.currency).trim().toUpperCase() !== String(sf.currency).toUpperCase()
        ) {
          giftCardWarning = `Gift card currency (${foundCard.currency}) does not match store currency (${sf.currency}).`;
        } else {
          const balScaled = parseDecimalToScaled(
            foundCard.currentBalance ?? '0',
            'giftCardBalance',
          );
          if (balScaled <= 0n) {
            giftCardWarning = `Gift card ${cleanGiftCode} has zero remaining balance.`;
          } else {
            giftCard = foundCard;
          }
        }
      } catch {
        giftCardWarning = `Gift card ${cleanGiftCode} could not be verified.`;
      }
    }

    // Resolve regional jurisdiction tax & shipping zone rules (pure BigInt)
    const taxRule = resolveRegionalTaxRule({
      taxRules: store.listTaxRules(),
      countryCode: shippingCountry,
      regionCode: shippingRegion,
      defaultTaxRateBps: sf.taxRateBps,
    });
    const prelim = calculateStorefrontQuote({
      lineItems: resolvedItems,
      currency: sf.currency,
      taxRateBps: 0,
      shippingFlatRate: '0',
      promotion,
      couponCode: cleanCode,
    });
    const discountedSubtotalScaled =
      parseDecimalToScaled(prelim.subtotal, 'subtotal') -
      parseDecimalToScaled(prelim.discountAmount, 'discount');
    const totalItemQty = resolvedItems.reduce((sum, it) => sum + it.quantity, 0);
    const shippingZones = store.listShippingZones();
    const hasConfiguredZones = shippingZones.length > 0;
    const zoneResult = resolveZoneShippingOptions({
      shippingZones,
      countryCode: shippingCountry,
      shippingMethodId: shippingMethod,
      storefrontConfig: sf,
      discountedSubtotalScaled,
      totalItemQty,
      currency: sf.currency,
      inPerson,
    });
    const matchedZoneDef =
      hasConfiguredZones && !inPerson
        ? shippingZones.find((z) => z.id === zoneResult.zoneId) || null
        : null;
    const matchedMethodDef =
      matchedZoneDef?.methods?.find((m) => m.id === zoneResult.selectedMethod?.id) || null;

    const quote = calculateStorefrontQuote({
      lineItems: resolvedItems,
      currency: sf.currency,
      taxRateBps: taxRule.rateBps,
      taxLabel: taxRule.matched !== 'store_default' ? taxRule.label : null,
      taxShipping: Boolean(taxRule.taxShipping),
      taxJurisdiction:
        taxRule.matched !== 'store_default'
          ? { countryCode: taxRule.countryCode, regionCode: taxRule.regionCode }
          : null,
      shippingFlatRate: inPerson
        ? '0.00'
        : matchedMethodDef
          ? matchedMethodDef.flatRate
          : sf.shippingFlatRate,
      shippingPerItemRate: inPerson
        ? '0.00'
        : matchedMethodDef
          ? matchedMethodDef.perItemRate
          : '0.00',
      freeShippingThreshold: inPerson
        ? null
        : matchedMethodDef
          ? matchedMethodDef.freeShippingThreshold
          : sf.freeShippingThreshold,
      shippingZone:
        hasConfiguredZones && !inPerson
          ? { id: zoneResult.zoneId, name: zoneResult.zoneName }
          : null,
      shippingMethod:
        hasConfiguredZones && !inPerson && zoneResult.selectedMethod
          ? {
              id: zoneResult.selectedMethod.id,
              name: zoneResult.selectedMethod.name,
              estimatedDays: zoneResult.selectedMethod.estimatedDays || null,
            }
          : null,
      availableShippingMethods:
        hasConfiguredZones && !inPerson ? zoneResult.availableMethods : null,
      promotion,
      couponCode: cleanCode,
      giftCard,
    });

    return {
      quote,
      resolvedItems,
      outOfStock,
      couponCode: cleanCode,
      couponWarning,
      giftCard,
      giftCardCode: cleanGiftCode,
      giftCardWarning,
      storefront: sf,
    };
  }

  const turnManager = new AgentTurnManager({
    store,
    eventBus,
    commerce,
    dbPath: resolvedDbPath,
    allowApply,
    model,
    useLlm,
    turnExecutor,
    agentStreamFn,
  });

  const loopRunner = new ServerAutonomousRunner({
    store,
    eventBus,
    commerce,
    dbPath: resolvedDbPath,
    allowApply,
    model,
    useLlm,
    loopExecutor,
    agentStreamFn,
    enableSchedulerTicker,
    scheduleTickMs,
  });

  const pushDispatcher = new PushNotificationDispatcher({
    store,
    eventBus,
    relayUrl: pushRelayUrl,
  });

  function resolveBackupRoot() {
    if (backupDir) return path.resolve(backupDir);
    if (stateDbPath && stateDbPath !== ':memory:') {
      return path.join(path.dirname(path.resolve(stateDbPath)), 'backups');
    }
    if (!ephemeralDir) {
      ephemeralDir = fs.mkdtempSync(path.join(os.tmpdir(), 'stateset-icommerce-server-'));
    }
    return path.join(ephemeralDir, 'backups');
  }

  function createHotBackup(actorName = 'admin') {
    const root = resolveBackupRoot();
    fs.mkdirSync(root, { recursive: true, mode: 0o700 });
    const stamp = new Date().toISOString().replace(/[:.]/g, '-');
    const id = `bkp_${stamp}_${crypto.randomBytes(3).toString('hex')}`;
    const snapDir = path.join(root, id);
    fs.mkdirSync(snapDir, { recursive: true, mode: 0o700 });

    const files = [];
    const stateResult = store.backupToFile(path.join(snapDir, 'server.db'));
    files.push({ name: 'server.db', bytes: stateResult.bytes });

    if (resolvedDbPath && resolvedDbPath !== ':memory:' && fs.existsSync(resolvedDbPath)) {
      const storeDest = path.join(snapDir, 'store.db');
      const escapedDest = storeDest.replace(/'/g, "''");
      let storeDbHandle = null;
      try {
        storeDbHandle = openSqliteDatabase(resolvedDbPath, { skipWalInit: true });
        storeDbHandle.exec(`VACUUM INTO '${escapedDest}'`);
      } finally {
        storeDbHandle?.close();
      }
      try {
        fs.chmodSync(storeDest, 0o600);
      } catch {
        // Best effort.
      }
      files.push({ name: 'store.db', bytes: fs.statSync(storeDest).size });
    }

    const totalBytes = files.reduce((sum, f) => sum + f.bytes, 0);
    const meta = store.getServerMeta();
    const manifest = {
      id,
      serverId: meta.serverId,
      serverName: meta.serverName,
      version: CLI_VERSION,
      createdAt: new Date().toISOString(),
      createdBy: actorName,
      files,
      totalBytes,
    };
    fs.writeFileSync(
      path.join(snapDir, 'manifest.json'),
      JSON.stringify(manifest, null, 2) + '\n',
      {
        mode: 0o600,
      },
    );
    const pruned = pruneOldBackups(backupRetainCount);
    return { ...manifest, dir: snapDir, pruned };
  }

  function pruneOldBackups(retainCount) {
    const keep = Number(retainCount);
    if (!Number.isFinite(keep) || keep <= 0) return [];
    const root = resolveBackupRoot();
    const backups = listHotBackups();
    if (backups.length <= keep) return [];
    const removed = [];
    for (const old of backups.slice(keep)) {
      if (!old?.id || !old.id.startsWith('bkp_') || old.id.includes('..') || old.id.includes('/')) {
        continue;
      }
      const targetDir = path.join(root, old.id);
      if (!targetDir.startsWith(`${root}${path.sep}`)) continue;
      try {
        fs.rmSync(targetDir, { recursive: true, force: true });
        removed.push(old.id);
      } catch {
        // Best-effort pruning.
      }
    }
    return removed;
  }

  async function collectServerMetrics() {
    const meta = store.getServerMeta();
    const policy = store.getOperatorPolicy();
    const [
      orders,
      customers,
      products,
      inventory,
      reorder,
      pendingReturns,
      payments,
      promotions,
      shipments,
      abandonedCarts,
      overdueInvoices,
    ] = commerce
      ? await Promise.all([
          safeCommerceList(() => commerce.orders.list()),
          safeCommerceList(() => commerce.customers.list()),
          safeCommerceList(() => commerce.products.list()),
          safeCommerceList(() => commerce.inventory.list()),
          safeCommerceList(() => commerce.inventory.getReorderNeeded()),
          safeCommerceList(() => commerce.returns.listPending()),
          safeCommerceList(() => commerce.payments?.list?.()),
          safeCommerceList(() => getPromotionsApi(commerce)?.list?.({})),
          safeCommerceList(() => getShipmentsApi(commerce)?.list?.()),
          safeCommerceList(() => getCartsApi(commerce)?.getAbandoned?.()),
          safeCommerceList(() => getInvoicesApi(commerce)?.getOverdue?.()),
        ])
      : [[], [], [], [], [], [], [], [], [], [], []];
    const activePromotions = promotions.filter(
      (p) => String(p?.status || '').toLowerCase() === 'active',
    ).length;
    const pendingEscalations = store.listEscalations({ status: 'pending', limit: 250 }).total;
    const backups = listHotBackups();

    return {
      serverId: meta.serverId,
      serverName: meta.serverName,
      version: CLI_VERSION,
      observedAt: new Date().toISOString(),
      uptimeSec: Math.floor((Date.now() - startedAt) / 1000),
      allowApply,
      kernelEnabled: Boolean(kernel),
      maintenanceMode: Boolean(policy.maintenanceMode),
      principals: store.countActivePrincipals(),
      liveStreams: eventBus.listConnectedClients().length,
      pendingEscalations,
      webhookSources: store.listWebhookSources().length,
      webhooksReconciled: store.countReconciledWebhooks(),
      webhooksDuplicates: duplicateWebhooksCount,
      outboundWebhooks: store.listOutboundWebhooks().length,
      failedOutboundDeliveries: store.countFailedOutboundDeliveries(),
      pushTokensRegistered: pushDispatcher.getStatus().registeredTokens,
      failedPushDeliveries: pushDispatcher.failedCount,
      backups: backups.length,
      backupRetainCount,
      autoBackupIntervalMs: backupIntervalMs > 0 ? backupIntervalMs : 0,
      commerce: {
        orders: orders.length,
        customers: customers.length,
        products: products.length,
        inventoryItems: inventory.length,
        reorderNeeded: reorder.length,
        pendingReturns: pendingReturns.length,
        payments: payments.length,
        activePromotions,
        shipments: shipments.length,
        abandonedCarts: abandonedCarts.length,
        overdueInvoices: overdueInvoices.length,
      },
    };
  }

  function formatPrometheusMetrics(m) {
    const lines = [
      '# HELP stateset_server_uptime_seconds Server uptime in seconds',
      '# TYPE stateset_server_uptime_seconds gauge',
      `stateset_server_uptime_seconds ${m.uptimeSec}`,
      '# HELP stateset_server_principals_active Active paired principals',
      '# TYPE stateset_server_principals_active gauge',
      `stateset_server_principals_active ${m.principals}`,
      '# HELP stateset_server_sse_streams_active Active /api/events SSE streams',
      '# TYPE stateset_server_sse_streams_active gauge',
      `stateset_server_sse_streams_active ${m.liveStreams}`,
      '# HELP stateset_server_escalations_pending Pending agent approval escalations',
      '# TYPE stateset_server_escalations_pending gauge',
      `stateset_server_escalations_pending ${m.pendingEscalations}`,
      '# HELP stateset_server_webhook_sources Configured HMAC webhook sources',
      '# TYPE stateset_server_webhook_sources gauge',
      `stateset_server_webhook_sources ${m.webhookSources}`,
      '# HELP stateset_server_webhooks_reconciled_total Inbound webhooks reconciled into embedded commerce state',
      '# TYPE stateset_server_webhooks_reconciled_total gauge',
      `stateset_server_webhooks_reconciled_total ${m.webhooksReconciled}`,
      '# HELP stateset_server_webhooks_duplicates_total Duplicate inbound webhook deliveries skipped via idempotency',
      '# TYPE stateset_server_webhooks_duplicates_total counter',
      `stateset_server_webhooks_duplicates_total ${m.webhooksDuplicates}`,
      '# HELP stateset_server_outbound_webhooks_total Registered signed outbound webhook targets',
      '# TYPE stateset_server_outbound_webhooks_total gauge',
      `stateset_server_outbound_webhooks_total ${m.outboundWebhooks}`,
      '# HELP stateset_server_outbound_deliveries_failed_total Failed outbound webhook deliveries',
      '# TYPE stateset_server_outbound_deliveries_failed_total gauge',
      `stateset_server_outbound_deliveries_failed_total ${m.failedOutboundDeliveries}`,
      '# HELP stateset_server_push_tokens_registered Registered mobile push notification tokens',
      '# TYPE stateset_server_push_tokens_registered gauge',
      `stateset_server_push_tokens_registered ${m.pushTokensRegistered}`,
      '# HELP stateset_server_push_deliveries_failed_total Failed push relay deliveries',
      '# TYPE stateset_server_push_deliveries_failed_total gauge',
      `stateset_server_push_deliveries_failed_total ${m.failedPushDeliveries}`,
      '# HELP stateset_server_backups_total Stored hot SQLite backups',
      '# TYPE stateset_server_backups_total gauge',
      `stateset_server_backups_total ${m.backups}`,
      '# HELP stateset_server_allow_apply Whether write mode (--apply) is enabled',
      '# TYPE stateset_server_allow_apply gauge',
      `stateset_server_allow_apply ${m.allowApply ? 1 : 0}`,
      '# HELP stateset_server_kernel_strict Whether strict kernel policy is active',
      '# TYPE stateset_server_kernel_strict gauge',
      `stateset_server_kernel_strict ${m.kernelEnabled ? 1 : 0}`,
      '# HELP stateset_server_maintenance_mode Whether operator maintenance mode is active',
      '# TYPE stateset_server_maintenance_mode gauge',
      `stateset_server_maintenance_mode ${m.maintenanceMode ? 1 : 0}`,
      '# HELP stateset_commerce_orders_total Total commerce orders',
      '# TYPE stateset_commerce_orders_total gauge',
      `stateset_commerce_orders_total ${m.commerce.orders}`,
      '# HELP stateset_commerce_pending_returns Pending customer returns',
      '# TYPE stateset_commerce_pending_returns gauge',
      `stateset_commerce_pending_returns ${m.commerce.pendingReturns}`,
      '# HELP stateset_commerce_inventory_skus Total inventory SKUs',
      '# TYPE stateset_commerce_inventory_skus gauge',
      `stateset_commerce_inventory_skus ${m.commerce.inventoryItems}`,
      '# HELP stateset_commerce_inventory_reorder_needed SKUs below reorder point',
      '# TYPE stateset_commerce_inventory_reorder_needed gauge',
      `stateset_commerce_inventory_reorder_needed ${m.commerce.reorderNeeded}`,
      '# HELP stateset_commerce_customers_total Total customers',
      '# TYPE stateset_commerce_customers_total gauge',
      `stateset_commerce_customers_total ${m.commerce.customers}`,
      '# HELP stateset_commerce_products_total Total products',
      '# TYPE stateset_commerce_products_total gauge',
      `stateset_commerce_products_total ${m.commerce.products}`,
      '# HELP stateset_commerce_payments_total Total recorded payments',
      '# TYPE stateset_commerce_payments_total gauge',
      `stateset_commerce_payments_total ${m.commerce.payments}`,
      '# HELP stateset_commerce_promotions_active Active promotions',
      '# TYPE stateset_commerce_promotions_active gauge',
      `stateset_commerce_promotions_active ${m.commerce.activePromotions}`,
      '# HELP stateset_commerce_shipments_total Total shipments',
      '# TYPE stateset_commerce_shipments_total gauge',
      `stateset_commerce_shipments_total ${m.commerce.shipments}`,
      '# HELP stateset_commerce_abandoned_carts Abandoned shopping carts',
      '# TYPE stateset_commerce_abandoned_carts gauge',
      `stateset_commerce_abandoned_carts ${m.commerce.abandonedCarts}`,
      '# HELP stateset_commerce_overdue_invoices Overdue B2B invoices',
      '# TYPE stateset_commerce_overdue_invoices gauge',
      `stateset_commerce_overdue_invoices ${m.commerce.overdueInvoices}`,
    ];
    return `${lines.join('\n')}\n`;
  }

  function listHotBackups() {
    const root = resolveBackupRoot();
    if (!fs.existsSync(root)) return [];
    const entries = fs.readdirSync(root, { withFileTypes: true }).filter((d) => d.isDirectory());
    const out = [];
    for (const entry of entries) {
      const manifestPath = path.join(root, entry.name, 'manifest.json');
      if (!fs.existsSync(manifestPath)) continue;
      try {
        const parsed = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
        out.push({
          id: parsed.id || entry.name,
          createdAt: parsed.createdAt || null,
          createdBy: parsed.createdBy || null,
          totalBytes: Number(parsed.totalBytes) || 0,
          files: Array.isArray(parsed.files) ? parsed.files : [],
        });
      } catch {
        // Ignore corrupt manifest.
      }
    }
    return out.sort((a, b) => String(b.createdAt || '').localeCompare(String(a.createdAt || '')));
  }

  // ============================================================================
  // Authentication helper
  // ============================================================================

  function authenticate(req) {
    const presented = extractPresentedToken(req);
    if (presented) {
      const principal = store.findPrincipalByToken(presented.token);
      if (principal) {
        return { authenticated: true, principal, authSource: presented.source };
      }
      return { authenticated: false, principal: null, authSource: 'invalid_token' };
    }

    const tsIdentity = extractTailscaleIdentity(req, {
      trustTailscaleHeaders,
      allowedTailscaleUsers,
    });
    if (tsIdentity) {
      const principal = store.ensureTailscalePrincipal({
        login: tsIdentity.login,
        displayName: tsIdentity.displayName,
        defaultRole: 'admin',
      });
      return { authenticated: true, principal, authSource: 'tailscale' };
    }

    if (allowAnonymousLoopback && isLoopbackRemoteAddress(req)) {
      return {
        authenticated: true,
        principal: {
          id: 'prn_local_dev',
          name: 'Local Developer',
          role: 'admin',
          scopes: ['*'],
          clientType: 'local',
          deviceLabel: 'localhost',
          tailscaleLogin: null,
        },
        authSource: 'loopback_anonymous',
      };
    }

    return { authenticated: false, principal: null, authSource: 'none' };
  }

  function requireAuth(req, res, minRole = 'viewer') {
    const auth = authenticate(req);
    if (!auth.authenticated || !auth.principal) {
      sendJson(res, 401, { error: 'Authentication required' });
      return null;
    }
    if (!hasRole(auth.principal.role, minRole)) {
      sendJson(res, 403, { error: `Requires ${minRole} role` });
      return null;
    }
    return auth;
  }

  function checkCommerceWriteGuards(res) {
    if (!allowApply) {
      sendJson(res, 403, {
        error:
          'Server is running in preview/read-only mode. Restart with --apply to enable mutations.',
        previewOnly: true,
      });
      return false;
    }
    const policy = store.getOperatorPolicy();
    if (policy.maintenanceMode) {
      sendJson(res, 503, {
        error: 'Store is currently in operator maintenance mode. Commerce writes are paused.',
        maintenanceMode: true,
      });
      return false;
    }
    return true;
  }

  function checkSpendCap(res, amountStr, capStr, label) {
    if (!capStr) return true;
    if (compareDecimalStrings(amountStr, capStr) > 0) {
      sendJson(res, 403, {
        error: `${label} amount ${amountStr} exceeds operator policy cap (${capStr}).`,
        policyBlocked: true,
        cap: capStr,
      });
      return false;
    }
    return true;
  }

  // Sliding-window brute-force limiter for unauthenticated auth endpoints (/api/auth/pair, /api/auth/login).
  const authAttemptsByClient = new Map();
  function checkAuthRateLimit(req, res) {
    if (!authRateLimitMax || authRateLimitMax <= 0) return true;
    const now = Date.now();
    const key = String(req.socket?.remoteAddress || 'unknown');
    const cutoff = now - authRateLimitWindowMs;
    const prev = authAttemptsByClient.get(key) || [];
    const recent = prev.filter((ts) => ts > cutoff);
    if (recent.length >= authRateLimitMax) {
      const oldest = recent[0] || now;
      const retryAfterSec = Math.max(1, Math.ceil((oldest + authRateLimitWindowMs - now) / 1000));
      authAttemptsByClient.set(key, recent);
      sendJson(
        res,
        429,
        {
          success: false,
          error: `Too many authentication attempts. Try again in ${retryAfterSec}s.`,
          retryAfterSec,
        },
        { 'Retry-After': String(retryAfterSec) },
      );
      return false;
    }
    recent.push(now);
    authAttemptsByClient.set(key, recent);
    if (authAttemptsByClient.size > 1000) {
      for (const [entryKey, timestamps] of authAttemptsByClient.entries()) {
        if (!timestamps.some((ts) => ts > cutoff)) {
          authAttemptsByClient.delete(entryKey);
        }
      }
    }
    return true;
  }

  // ============================================================================
  // Workspace data helpers (Attention, Search, Records)
  // ============================================================================

  async function buildAttentionPage(source, { limit, cursor }) {
    const observedAt = new Date().toISOString();
    const items = [];

    if (source === 'approvals') {
      const { items: pending } = store.listEscalations({ status: 'pending', limit: 250 });
      for (const esc of pending) {
        items.push({
          id: esc.id,
          source: 'approvals',
          title: esc.title,
          summary: esc.description || esc.tool_name || 'Pending approval',
          severity: esc.severity || 'medium',
          status: esc.status,
          loopId: esc.loop_id,
          chatId: esc.chat_id,
          toolName: esc.tool_name,
          toolInput: esc.tool_input,
          createdAt: esc.created_at,
          updatedAt: esc.created_at,
        });
      }
    } else if (source === 'loops' || source === 'sessions') {
      const loops = store.listLoops({ limit: 200 });
      for (const loop of loops) {
        if (!['running', 'paused', 'needs_review', 'failed'].includes(loop.status)) continue;
        items.push({
          id: loop.loop_id,
          source,
          title: loop.task,
          status: loop.status,
          progress: loop.progress,
          updatedAt: loop.updated_at,
          createdAt: loop.created_at,
        });
      }
    } else if (source === 'chats') {
      const chats = store.listChatSessions({ limit: 100 });
      for (const chat of chats) {
        if (
          chat.status === 'running' ||
          chat.status === 'waiting_approval' ||
          chat.status === 'error'
        ) {
          items.push({
            id: chat.chat_id,
            source: 'chats',
            title: chat.name || 'Chat session',
            status: chat.status,
            updatedAt: chat.updated_at,
            createdAt: chat.created_at,
          });
        }
      }
    } else if (source === 'integrations' && commerce) {
      const reorder = await safeCommerceList(() => commerce.inventory.getReorderNeeded());
      for (const sku of reorder.slice(0, 50)) {
        items.push({
          id: `reorder_${sku.sku || sku.id}`,
          source: 'integrations',
          title: `Low stock: ${sku.sku || sku.name || 'Item'}`,
          summary: `On hand: ${sku.quantityOnHand ?? sku.quantity_on_hand ?? 0}`,
          status: 'needs_attention',
          updatedAt: observedAt,
        });
      }
    }

    const page = paginateArray(items, { limit, cursor });
    return {
      items: page.items,
      total: page.total,
      nextCursor: page.nextCursor,
      complete: page.complete,
      source,
      observedAt,
    };
  }

  async function buildSearchPage(source, { q, limit, cursor }) {
    const observedAt = new Date().toISOString();
    const query = sanitizeSearchQuery(q);
    let items = [];

    if (source === 'chats') {
      items = store.listChatSessions({ limit: 200, query }).map((chat) => ({
        id: chat.chat_id,
        chat_id: chat.chat_id,
        title: chat.name || 'Chat session',
        name: chat.name || 'Chat session',
        status: chat.status,
        updatedAt: chat.updated_at,
        createdAt: chat.created_at,
      }));
    } else if (source === 'loops' || source === 'sessions') {
      items = store.listLoops({ limit: 200, query }).map((loop) => ({
        id: loop.loop_id,
        loop_id: loop.loop_id,
        title: loop.task,
        task: loop.task,
        status: loop.status,
        updatedAt: loop.updated_at,
      }));
    } else if (source === 'schedules') {
      items = store
        .listSchedules({ limit: 200 })
        .filter(
          (s) =>
            !query || s.name.toLowerCase().includes(query) || s.task.toLowerCase().includes(query),
        )
        .map((s) => ({
          id: s.id,
          title: s.name,
          task: s.task,
          isActive: s.is_active,
          updatedAt: s.updated_at,
        }));
    } else if (source === 'approvals') {
      const { items: allEsc } = store.listEscalations({ limit: 250 });
      items = allEsc
        .filter(
          (e) =>
            !query ||
            e.title.toLowerCase().includes(query) ||
            String(e.description || '')
              .toLowerCase()
              .includes(query) ||
            String(e.tool_name || '')
              .toLowerCase()
              .includes(query),
        )
        .map((e) => ({
          id: e.id,
          loopId: e.loop_id,
          title: e.title,
          status: e.status,
          createdAt: e.created_at,
        }));
    } else if (source === 'integrations') {
      const catalog = buildMcpServerCatalog({ allowApply });
      items = catalog
        .filter(
          (s) =>
            !query ||
            s.label.toLowerCase().includes(query) ||
            s.description.toLowerCase().includes(query) ||
            s.id.toLowerCase().includes(query),
        )
        .map((s) => ({
          id: s.id,
          title: s.label,
          description: s.description,
          status: 'connected',
        }));
    }

    const page = paginateArray(items, { limit, cursor });
    return {
      items: page.items,
      total: page.total,
      nextCursor: page.nextCursor,
      complete: page.complete,
      source,
      observedAt,
    };
  }

  function buildRecordsPage(source, { limit, cursor }) {
    const observedAt = new Date().toISOString();
    let items = [];
    if (source === 'loops') {
      items = store.listLoops({ limit: 200 });
    } else if (source === 'schedules') {
      items = store.listSchedules({ limit: 500 });
    }
    const page = paginateArray(items, { limit, cursor });
    return {
      items: page.items,
      total: page.total,
      nextCursor: page.nextCursor,
      complete: page.complete,
      source,
      observedAt,
    };
  }

  // ============================================================================
  // Request Router
  // ============================================================================

  async function handleRequest(req, res) {
    const method = (req.method || 'GET').toUpperCase();
    const url = new URL(req.url || '/', `http://${req.headers.host || 'localhost'}`);
    const pathname = url.pathname.replace(/\/+$/, '') || '/';
    const meta = store.getServerMeta();

    // CORS preflight for Expo web / dev tooling
    const reqOrigin = req.headers.origin;
    if (method === 'OPTIONS') {
      const corsHeaders = reqOrigin
        ? {
            'Access-Control-Allow-Origin': reqOrigin,
            'Access-Control-Allow-Credentials': 'true',
            'Access-Control-Allow-Headers':
              'Authorization, Content-Type, X-API-Key, Last-Event-ID, Idempotency-Key',
            'Access-Control-Allow-Methods': 'GET, POST, PUT, PATCH, DELETE, OPTIONS',
          }
        : {};
      res.writeHead(204, { ...SECURITY_HEADERS, ...corsHeaders });
      res.end();
      return;
    }

    try {
      // ------------------------------------------------------------------------
      // Operator Web Dashboard (`GET /`, `GET /dashboard`)
      // ------------------------------------------------------------------------
      if (method === 'GET' && (pathname === '/' || pathname === '/dashboard')) {
        const { html, csp } = renderOperatorDashboard({
          serverName: meta.serverName,
          serverId: meta.serverId,
          version: CLI_VERSION,
          allowApply,
          kernelEnabled: Boolean(kernel),
        });
        res.writeHead(200, {
          'Content-Type': 'text/html; charset=utf-8',
          'Cache-Control': 'no-store',
          'Content-Security-Policy': csp,
          ...SECURITY_HEADERS,
        });
        res.end(html);
        return;
      }

      // ------------------------------------------------------------------------
      // Modular Domain Routes (Media, POS, Storefront, Email/Shipping/Tax)
      // ------------------------------------------------------------------------
      const getOrigin = (request) =>
        (
          publicUrl ||
          `${isRequestHttps(request) ? 'https' : 'http'}://${request.headers.host || `${host}:${port}`}`
        ).replace(/\/+$/, '');

      const routeCtx = {
        store,
        commerce,
        eventBus,
        loopRunner,
        outboundWebhooks,
        pushDispatcher,
        emailService,
        mediaStorage,
        meta,
        host,
        port,
        publicUrl,
        allowApply,
        kernel,
        mcpNodeHandler,
        toolProfile,
        backupIntervalMs,
        backupRetainCount,
        stripeSecretKey,
        stripeApiBaseUrl,
        stripeFetch,
        requireAuth,
        checkPublicStorefrontRateLimit,
        checkCommerceWriteGuards,
        checkSpendCap,
        listPublicStorefrontProducts,
        resolveStorefrontQuote,
        readRawBody,
        readJsonBody,
        sendJson,
        parseIntParam,
        safeCommerceList,
        safeCommerceCall,
        getPromotionsApi,
        getShipmentsApi,
        getCartsApi,
        getInvoicesApi,
        collectServerMetrics,
        formatPrometheusMetrics,
        listHotBackups,
        createHotBackup,
        isRequestHttps,
        incrementDuplicateWebhooks: () => {
          duplicateWebhooksCount += 1;
        },
        getOrigin,
        SECURITY_HEADERS,
      };

      if (await handleMediaRoutes(req, res, pathname, method, routeCtx)) return;
      if (await handlePosRoutes(req, res, pathname, method, routeCtx)) return;
      if (await handleCustomerAccountRoutes(req, res, pathname, method, routeCtx)) return;
      if (await handleStorefrontRoutes(req, res, pathname, method, url, routeCtx)) return;
      if (await handleEmailShippingTaxRoutes(req, res, pathname, method, routeCtx)) return;

      // ------------------------------------------------------------------------
      // Public liveness & discovery
      // ------------------------------------------------------------------------
      if (method === 'GET' && (pathname === '/health' || pathname === '/ready')) {
        return sendJson(res, 200, {
          status: 'ok',
          service: 'stateset-icommerce-server',
          version: CLI_VERSION,
          serverId: meta.serverId,
          serverName: meta.serverName,
          uptimeSec: Math.floor((Date.now() - startedAt) / 1000),
          store: {
            attached: Boolean(commerce),
            allowApply,
          },
          kernel: kernel
            ? {
                enabled: true,
                strict: Boolean(kernel.strict),
                storeId: kernel.storeId,
                principalId: kernel.principal?.id || null,
              }
            : { enabled: false },
          capabilities: {
            chat: true,
            approvals: true,
            autonomous: true,
            events: true,
            pairing: true,
            webhooks: true,
            storefront: Boolean(store.getStorefrontConfig().enabled),
            pos: true,
            mcp: Boolean(mcpNodeHandler),
            tailscaleAuth: Boolean(trustTailscaleHeaders),
          },
        });
      }

      if (method === 'GET' && pathname === '/api/server/info') {
        const auth = authenticate(req);
        return sendJson(res, 200, {
          service: 'stateset-icommerce-server',
          version: CLI_VERSION,
          serverId: meta.serverId,
          serverName: meta.serverName,
          serverSlug: meta.serverSlug,
          publicUrl: publicUrl || null,
          authenticated: auth.authenticated,
          capabilities: {
            chat: true,
            approvals: true,
            autonomous: true,
            events: true,
            pairing: true,
            mcp: Boolean(mcpNodeHandler),
            tailscaleAuth: Boolean(trustTailscaleHeaders),
          },
          ...(auth.authenticated
            ? {
                store: {
                  dbPath:
                    resolvedDbPath === ':memory:' ? ':memory:' : path.basename(resolvedDbPath),
                  allowApply,
                  toolProfile,
                },
                clients: {
                  pairedPrincipals: store.countActivePrincipals(),
                  liveStreams: eventBus.listConnectedClients().length,
                },
              }
            : {}),
        });
      }

      if (method === 'GET' && pathname === '/api/auth/workos/status') {
        return sendJson(res, 200, { enabled: false, mode: 'icommerce_server' });
      }

      // ------------------------------------------------------------------------
      // Authentication & Pairing
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/api/auth/me') {
        const auth = authenticate(req);
        if (!auth.authenticated || !auth.principal) {
          // Required contract by stateset-console-mobile/scripts/check-mobile-backend.js:
          // anonymous GET /api/auth/me returns HTTP 200 with { authenticated: false }.
          return sendJson(res, 200, { authenticated: false });
        }
        return sendJson(res, 200, buildAuthProfile(auth.principal, meta));
      }

      if (method === 'POST' && pathname === '/api/auth/pair') {
        if (!checkAuthRateLimit(req, res)) return;
        const body = await readJsonBody(req);
        const code = typeof body.code === 'string' ? body.code : '';
        const deviceName = typeof body.deviceName === 'string' ? body.deviceName : body.device_name;
        const clientType =
          typeof body.clientType === 'string' ? body.clientType : body.client_type || 'ios';
        const redeemed = store.redeemPairingCode(code, { deviceName, clientType });
        if (!redeemed.ok) {
          return sendJson(res, 401, { success: false, error: redeemed.error });
        }
        eventBus.publish('client.paired', {
          principal_id: redeemed.principal.id,
          name: redeemed.principal.name,
          role: redeemed.principal.role,
          client_type: redeemed.principal.clientType,
        });
        const profile = buildAuthProfile(redeemed.principal, meta);
        return sendJson(
          res,
          200,
          {
            success: true,
            token: redeemed.token,
            principal: redeemed.principal,
            server: {
              id: meta.serverId,
              name: meta.serverName,
              slug: meta.serverSlug,
              version: CLI_VERSION,
              publicUrl: publicUrl || null,
            },
            ...profile,
          },
          {
            'Set-Cookie': buildSessionCookie(redeemed.token, { secure: isRequestHttps(req) }),
          },
        );
      }

      if (method === 'POST' && pathname === '/api/auth/login') {
        if (!checkAuthRateLimit(req, res)) return;
        const body = await readJsonBody(req);
        const rawToken = typeof body.token === 'string' ? body.token.trim() : '';
        const rawCode = typeof body.code === 'string' ? body.code.trim() : '';

        if (rawCode && !rawToken) {
          const redeemed = store.redeemPairingCode(rawCode, {
            deviceName: body.deviceName || 'Mobile Device',
            clientType: body.clientType || 'ios',
          });
          if (!redeemed.ok) {
            return sendJson(res, 401, { success: false, error: redeemed.error });
          }
          const profile = buildAuthProfile(redeemed.principal, meta);
          return sendJson(
            res,
            200,
            { success: true, token: redeemed.token, ...profile },
            { 'Set-Cookie': buildSessionCookie(redeemed.token, { secure: isRequestHttps(req) }) },
          );
        }

        if (!rawToken) {
          return sendJson(res, 401, {
            success: false,
            error:
              'Sign in with a paired access token or pairing code from `stateset-server pair`.',
          });
        }

        const principal = store.findPrincipalByToken(rawToken);
        if (!principal) {
          return sendJson(res, 401, { success: false, error: 'Invalid or revoked access token.' });
        }

        const profile = buildAuthProfile(principal, meta);
        return sendJson(
          res,
          200,
          { success: true, ...profile },
          { 'Set-Cookie': buildSessionCookie(rawToken, { secure: isRequestHttps(req) }) },
        );
      }

      if (method === 'POST' && pathname === '/api/auth/logout') {
        return sendJson(res, 200, { success: true }, { 'Set-Cookie': buildClearSessionCookies() });
      }

      // ------------------------------------------------------------------------
      // Streamable HTTP MCP Endpoint (/mcp) — shares auth + live Commerce store
      // ------------------------------------------------------------------------
      if (pathname === '/mcp') {
        const auth = requireAuth(req, res, 'agent');
        if (!auth) return;
        if (!mcpNodeHandler) {
          return sendJson(res, 503, { error: 'MCP endpoint is disabled on this server.' });
        }
        const out = await mcpNodeHandler(req, res);
        if (method === 'POST') {
          eventBus.publish('commerce.mcp.request', {
            principal_id: auth.principal.id,
            principal_name: auth.principal.name,
          });
        }
        return out;
      }

      // ------------------------------------------------------------------------
      // Modular Domain Routes (Webhooks & Server Ops / Control Plane)
      // ------------------------------------------------------------------------
      if (await handleWebhookRoutes(req, res, pathname, method, routeCtx)) return;
      if (await handleOpsRoutes(req, res, pathname, method, url, routeCtx)) return;

      // ------------------------------------------------------------------------
      // Streaming Chat & Threads
      // ------------------------------------------------------------------------
      if (
        method === 'POST' &&
        (pathname === '/api/ai/agent-chat' ||
          pathname === '/api/ai/nsr-chat' ||
          pathname === '/api/ai/orchestration-agent-chat')
      ) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const body = await readJsonBody(req);
        await turnManager.handleChatStream(req, res, body, auth.principal);
        return;
      }

      if (method === 'GET' && pathname === '/api/ai/runtime-backend') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        return sendJson(res, 200, {
          backend: 'durable',
          mode: 'durable',
          server_kind: 'icommerce',
          chat_computer_available: false,
          computer_teams_available: false,
          icommerce: {
            server_id: meta.serverId,
            server_name: meta.serverName,
            version: CLI_VERSION,
            allow_apply: allowApply,
            tool_profile: toolProfile,
            mcp_enabled: Boolean(mcpNodeHandler),
          },
        });
      }

      if (method === 'GET' && pathname === '/api/ai/session-status') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const chatId = url.searchParams.get('chat_id');
        const session = chatId ? store.getChatSession(chatId) : null;
        if (!session) {
          return sendJson(res, 200, {
            mode: 'durable',
            status: 'no_session',
            message: `Ready on ${meta.serverName}`,
          });
        }
        return sendJson(res, 200, {
          mode: 'durable',
          status: 'active',
          session_id: session.session_id || session.chat_id,
          created_at: session.created_at,
          updated_at: session.updated_at,
          message: `Connected to ${meta.serverName}`,
        });
      }

      if (method === 'GET' && pathname === '/api/chats') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const limit = parseIntParam(url.searchParams.get('limit'), 30, { min: 1, max: 100 });
        const offset = parseIntParam(url.searchParams.get('offset'), 0, { min: 0, max: 10000 });
        return sendJson(res, 200, {
          sessions: store.listChatSessions({ limit, offset }),
        });
      }

      const chatMessagesMatch = pathname.match(/^\/api\/chats\/([^/]+)\/messages$/);
      if (method === 'GET' && chatMessagesMatch) {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const chatId = decodeURIComponent(chatMessagesMatch[1]);
        const limit = parseIntParam(url.searchParams.get('limit'), 200, { min: 1, max: 500 });
        return sendJson(res, 200, {
          messages: store.listChatMessages(chatId, { limit }),
        });
      }

      const chatStopMatch = pathname.match(/^\/api\/chats\/([^/]+)\/stop$/);
      if (method === 'POST' && chatStopMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const chatId = decodeURIComponent(chatStopMatch[1]);
        const stopped = turnManager.cancelChatTurn(chatId);
        return sendJson(res, 200, { success: true, stopped });
      }

      const chatDeleteMatch = pathname.match(/^\/api\/chats\/([^/]+)$/);
      if (method === 'DELETE' && chatDeleteMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const chatId = decodeURIComponent(chatDeleteMatch[1]);
        turnManager.cancelChatTurn(chatId);
        store.deleteChatSession(chatId);
        return sendJson(res, 200, { success: true });
      }

      if (method === 'POST' && pathname === '/api/ai/message-feedback') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const body = await readJsonBody(req);
        if (!body.messageId && !body.message_id) {
          return sendJson(res, 400, { error: 'messageId is required' });
        }
        const saved = store.saveMessageFeedback({
          chatId: body.chatId || body.chat_id || null,
          messageId: body.messageId || body.message_id,
          principalId: auth.principal.id,
          rating: body.rating || body.feedback || 'up',
          comment: body.comment || null,
        });
        return sendJson(res, 200, { success: true, feedback: saved });
      }

      // ------------------------------------------------------------------------
      // Approvals & Escalations
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/api/ai/escalation-queue') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 250 });
        const offset = parseOffsetCursor(url.searchParams.get('cursor'));
        const { items, total } = store.listEscalations({ status: 'pending', limit, offset });
        const hasMore = offset + items.length < total;
        return sendJson(res, 200, {
          items,
          total,
          has_more: hasMore,
          next_cursor: hasMore ? String(offset + items.length) : null,
          coverage_complete: offset === 0 && !hasMore,
        });
      }

      if (method === 'GET' && pathname === '/api/ai/loop-escalation') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const loopId = url.searchParams.get('loop_id');
        if (!loopId) {
          return sendJson(res, 400, { error: 'loop_id query parameter is required' });
        }
        const { items } = store.listEscalations({ loopId, limit: 100 });
        return sendJson(res, 200, { escalations: items });
      }

      if (method === 'POST' && pathname === '/api/ai/loop-escalation') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const body = await readJsonBody(req);
        const escalationId = typeof body.escalation_id === 'string' ? body.escalation_id : '';
        const action = typeof body.action === 'string' ? body.action : '';
        const validActions = new Set(['approve', 'deny', 'modify', 'abort', 'dismiss']);
        if (!escalationId || !validActions.has(action)) {
          return sendJson(res, 400, { error: 'Valid escalation_id and action are required.' });
        }

        const existing = store.getEscalation(escalationId);
        if (!existing) {
          return sendJson(res, 404, { error: 'Escalation not found.' });
        }

        const resolved = store.resolveEscalation(escalationId, {
          action,
          resolution: typeof body.resolution === 'string' ? body.resolution : null,
          modifiedApproach:
            typeof body.modified_approach === 'string' ? body.modified_approach : null,
          resolvedBy: auth.principal.name || auth.principal.id,
        });

        const shouldResume = action === 'approve' || action === 'modify';
        // Unblock any live tool confirmation waiting in TurnManager.
        const unblockedTurn = turnManager.resolvePendingConfirmation({
          escalationId,
          confirmed: shouldResume,
        });

        let loopStatus = shouldResume ? 'running' : action === 'abort' ? 'cancelled' : 'paused';
        let resumeDispatched = Boolean(unblockedTurn);
        const loop = store.getLoop(existing.loop_id);
        if (loop) {
          if (shouldResume) {
            const updated = store.updateLoop(existing.loop_id, {
              status: 'running',
              paused_at: null,
            });
            loopStatus = updated?.status || 'running';
            loopRunner.dispatchLoop(existing.loop_id, {
              guidance: resolved?.modified_approach || resolved?.resolution || null,
            });
            resumeDispatched = true;
          } else if (action === 'abort') {
            const updated = loopRunner.cancelLoop(existing.loop_id);
            loopStatus = updated?.status || 'cancelled';
          } else {
            const updated = loopRunner.pauseLoop(existing.loop_id);
            loopStatus = updated?.status || 'paused';
          }
        }

        eventBus.publish(
          'escalation.resolved',
          {
            escalation_id: escalationId,
            loop_id: existing.loop_id,
            action,
            resolved_by: auth.principal.name || auth.principal.id,
            loop_status: loopStatus,
          },
          { sessionId: existing.loop_id },
        );

        return sendJson(res, 200, {
          success: true,
          escalation_id: escalationId,
          loop_id: existing.loop_id,
          action,
          loop_status: loopStatus,
          should_resume: shouldResume,
          resume_dispatched: resumeDispatched || shouldResume,
          resume_error: null,
          modified_approach: resolved?.modified_approach ?? null,
        });
      }

      // ------------------------------------------------------------------------
      // Mobile Workspace APIs (Attention, Search, Records, Orchestration)
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/api/mobile/attention') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const source = url.searchParams.get('source') || 'approvals';
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const cursor = url.searchParams.get('cursor');
        return sendJson(res, 200, await buildAttentionPage(source, { limit, cursor }));
      }

      if (method === 'GET' && pathname === '/api/mobile/search') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const source = url.searchParams.get('source') || 'chats';
        const q = url.searchParams.get('q') || '';
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const cursor = url.searchParams.get('cursor');
        return sendJson(res, 200, await buildSearchPage(source, { q, limit, cursor }));
      }

      if (method === 'GET' && pathname === '/api/mobile/records') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const source = url.searchParams.get('source') || 'loops';
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const cursor = url.searchParams.get('cursor');
        return sendJson(res, 200, buildRecordsPage(source, { limit, cursor }));
      }

      if (method === 'GET' && pathname === '/api/mobile/orchestration') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        return sendJson(res, 200, {
          tenantId: meta.serverId,
          brandId: meta.serverId,
          brandSlug: meta.serverSlug,
          access: 'console_session',
        });
      }

      // ------------------------------------------------------------------------
      // Autonomous Loops & Sessions
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/api/autonomous/sessions') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const limit = parseIntParam(url.searchParams.get('limit'), 100, { min: 1, max: 200 });
        return sendJson(res, 200, {
          sessions: store.listLoops({ limit }),
        });
      }

      const sessionControlMatch = pathname.match(
        /^\/api\/autonomous\/sessions\/([^/]+)\/(pause|resume|cancel)$/,
      );
      if (method === 'POST' && sessionControlMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const loopId = decodeURIComponent(sessionControlMatch[1]);
        const action = sessionControlMatch[2];
        const loop = store.getLoop(loopId);
        if (!loop) {
          return sendJson(res, 404, { error: 'Autonomous session not found.' });
        }
        let updated = loop;
        if (action === 'pause') {
          updated = loopRunner.pauseLoop(loopId) || loop;
        } else if (action === 'cancel') {
          updated = loopRunner.cancelLoop(loopId) || loop;
        } else if (action === 'resume') {
          updated = store.updateLoop(loopId, { status: 'running', paused_at: null }) || loop;
          eventBus.publish(
            'loop.resumed',
            { loop_id: loopId, status: updated.status },
            { sessionId: loopId },
          );
          loopRunner.dispatchLoop(loopId);
        }
        return sendJson(res, 200, { success: true, session: updated });
      }

      if (method === 'GET' && pathname === '/api/ai/loop-resume') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        return sendJson(res, 200, { loops: store.listLoops({ limit: 50 }) });
      }

      if (method === 'POST' && pathname === '/api/ai/loop-resume') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const body = await readJsonBody(req);
        const loopId = typeof body.loop_id === 'string' ? body.loop_id : '';
        const loop = store.getLoop(loopId);
        if (!loop) return sendJson(res, 404, { error: 'Loop not found' });
        const updated = store.updateLoop(loopId, { status: 'running', paused_at: null });
        eventBus.publish('loop.resumed', { loop_id: loopId }, { sessionId: loopId });
        loopRunner.dispatchLoop(loopId);
        return sendJson(res, 200, {
          success: true,
          loop_id: loopId,
          status: updated.status,
          resumed_from_iteration: updated.current_iteration,
          checkpoint_id: updated.last_checkpoint_id,
        });
      }

      if (method === 'POST' && pathname === '/api/ai/loop-start') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const body = await readJsonBody(req);
        const task = typeof body.task === 'string' ? body.task.trim() : '';
        if (!task) return sendJson(res, 400, { error: 'task is required' });
        const idempotencyKey =
          (typeof req.headers['idempotency-key'] === 'string' && req.headers['idempotency-key']) ||
          body.idempotency_key ||
          null;
        const created = store.createLoop({
          chatId: body.chat_id || body.chatId || null,
          task,
          idempotencyKey,
          budgetCents: body.budget_cents ?? body.budgetCents ?? null,
        });
        if (created.conflict) {
          return sendJson(res, 409, {
            error:
              created.conflict === 'ended'
                ? 'Workflow start request has already ended'
                : 'Workflow idempotency key already used',
            reason: created.conflict,
            loop_id: created.loop.loop_id,
          });
        }
        eventBus.publish(
          'loop.started',
          { loop_id: created.loop.loop_id, task: created.loop.task },
          { sessionId: created.loop.loop_id },
        );
        if (created.created) {
          loopRunner.dispatchLoop(created.loop.loop_id);
        }
        return sendJson(res, 200, {
          success: true,
          loop_id: created.loop.loop_id,
          chat_id: created.loop.chat_id,
          status: created.loop.status,
        });
      }

      if (method === 'POST' && pathname === '/api/ai/loop-cancel') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const body = await readJsonBody(req);
        const loopId = typeof body.loop_id === 'string' ? body.loop_id : '';
        const updated = loopRunner.cancelLoop(loopId);
        if (!updated) return sendJson(res, 404, { error: 'Loop not found' });
        return sendJson(res, 200, { success: true, status: updated.status });
      }

      if (method === 'GET' && pathname === '/api/ai/loop-status') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const loopId = url.searchParams.get('loop_id');
        const loop = loopId ? store.getLoop(loopId) : null;
        if (!loop) return sendJson(res, 200, { active: false });
        return sendJson(res, 200, {
          active: loop.status === 'running' || loop.status === 'pending',
          loop_id: loop.loop_id,
          status: loop.status,
          current_iteration: loop.current_iteration,
          max_iterations: loop.max_iterations,
        });
      }

      if (method === 'GET' && pathname === '/api/ai/loop-history') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const loopId = url.searchParams.get('loop_id');
        if (!loopId) return sendJson(res, 400, { error: 'loop_id query parameter is required' });
        const iterationsLimit = parseIntParam(url.searchParams.get('iterations_limit'), 50, {
          min: 1,
          max: 200,
        });
        const detail = store.getLoopDetail(loopId, { iterationsLimit });
        if (!detail) return sendJson(res, 404, { error: 'Loop not found' });
        const { items: escalations } = store.listEscalations({ loopId, limit: 50 });
        return sendJson(res, 200, {
          ...detail,
          escalations,
          events: eventBus.getEventsSince(0, { sessionId: loopId, limit: 100 }),
        });
      }

      // ------------------------------------------------------------------------
      // Schedules
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/api/autonomous/schedules') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const limit = parseIntParam(url.searchParams.get('limit'), 100, { min: 1, max: 500 });
        return sendJson(res, 200, { schedules: store.listSchedules({ limit }) });
      }

      if (method === 'POST' && pathname === '/api/autonomous/schedules') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const body = await readJsonBody(req);
        if (!body.name || !body.task) {
          return sendJson(res, 400, { error: 'name and task are required' });
        }
        const schedule = store.createSchedule({
          name: body.name,
          task: body.task,
          intervalMinutes: body.interval_minutes ?? body.intervalMinutes ?? 60,
          timezone: body.timezone || 'UTC',
          isActive: body.is_active ?? body.isActive ?? true,
          budgetCents: body.budget_cents ?? body.budgetCents ?? null,
        });
        return sendJson(res, 201, { success: true, schedule });
      }

      if (method === 'GET' && pathname === '/api/autonomous/schedules/runs') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const scheduleId = url.searchParams.get('schedule_id') || null;
        const limit = parseIntParam(url.searchParams.get('limit'), 20, { min: 1, max: 50 });
        const offset = parseOffsetCursor(url.searchParams.get('cursor'));
        return sendJson(res, 200, store.listScheduleRuns(scheduleId, { limit, offset }));
      }

      const scheduleRunMatch = pathname.match(/^\/api\/autonomous\/schedules\/([^/]+)\/run$/);
      if (method === 'POST' && scheduleRunMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const scheduleId = decodeURIComponent(scheduleRunMatch[1]);
        const run = await loopRunner.runSchedule(scheduleId, { trigger: 'manual' });
        if (!run) return sendJson(res, 404, { error: 'Schedule not found' });
        return sendJson(res, 200, { success: true, run });
      }

      const scheduleIdMatch = pathname.match(/^\/api\/autonomous\/schedules\/([^/]+)$/);
      if (scheduleIdMatch && (method === 'PATCH' || method === 'PUT')) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const scheduleId = decodeURIComponent(scheduleIdMatch[1]);
        const body = await readJsonBody(req);
        const updated = store.updateSchedule(scheduleId, body);
        if (!updated) return sendJson(res, 404, { error: 'Schedule not found' });
        return sendJson(res, 200, { success: true, schedule: updated });
      }

      if (scheduleIdMatch && method === 'DELETE') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const scheduleId = decodeURIComponent(scheduleIdMatch[1]);
        if (!store.deleteSchedule(scheduleId)) {
          return sendJson(res, 404, { error: 'Schedule not found' });
        }
        return sendJson(res, 200, { success: true });
      }

      // ------------------------------------------------------------------------
      // MCP Config & Integrations
      // ------------------------------------------------------------------------
      if (pathname === '/api/ai/mcp-config') {
        if (method === 'GET') {
          const auth = requireAuth(req, res, 'viewer');
          if (!auth) return;
          return sendJson(res, 200, {
            config: store.getMcpConfig(),
            servers: buildMcpServerCatalog({ allowApply }),
          });
        }
        if (method === 'PUT') {
          const auth = requireAuth(req, res, 'operator');
          if (!auth) return;
          const body = await readJsonBody(req);
          const catalog = buildMcpServerCatalog({ allowApply });
          const validIds = new Set(catalog.map((s) => s.id));
          if (
            body.enabledServers !== undefined &&
            body.enabledServers !== null &&
            (!Array.isArray(body.enabledServers) ||
              body.enabledServers.some((id) => typeof id !== 'string' || !validIds.has(id)))
          ) {
            return sendJson(res, 400, { error: 'Invalid enabledServers list' });
          }
          const saved = store.saveMcpConfig(body, auth.principal.name || auth.principal.id);
          return sendJson(res, 200, {
            config: saved,
            servers: catalog,
          });
        }
      }

      if (method === 'GET' && pathname === '/api/integrations/status') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        return sendJson(res, 200, {
          statuses: {
            'stateset-commerce': commerce ? 'connected' : 'error',
            ...(process.env.STRIPE_API_KEY ? { stripe: 'connected' } : {}),
            ...(process.env.SHOPIFY_ACCESS_TOKEN ? { shopify: 'connected' } : {}),
          },
        });
      }

      if (method === 'GET' && pathname === '/api/integrations/credentials') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        return sendJson(res, 200, {
          credentials: {
            'stateset-commerce': {
              service: 'stateset-commerce',
              connected: Boolean(commerce),
              status: commerce ? 'connected' : 'error',
              last_sync: new Date().toISOString(),
            },
          },
        });
      }

      // ------------------------------------------------------------------------
      // Direct Commerce Store Inspection & Governed CRUD (`/api/commerce/*`)
      // ------------------------------------------------------------------------
      if (await handleCommerceRoutes(req, res, pathname, method, url, routeCtx)) return;

      // ------------------------------------------------------------------------
      // Analytics & Notifications
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/api/analytics/summary') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const range = url.searchParams.get('range') || '7d';
        return sendJson(res, 200, store.getAnalyticsSummary({ range }).chat);
      }

      if (method === 'GET' && pathname === '/api/ai/org-analytics') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const range = url.searchParams.get('range') || '7d';
        return sendJson(res, 200, store.getAnalyticsSummary({ range }).org);
      }

      if (method === 'GET' && pathname === '/api/analytics/messages-over-time') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const range = url.searchParams.get('range') || '7d';
        return sendJson(res, 200, store.getMessagesOverTime({ range }));
      }

      if (method === 'GET' && pathname === '/api/analytics/tool-usage') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const range = url.searchParams.get('range') || '7d';
        return sendJson(res, 200, store.getToolUsage({ range }));
      }

      if (method === 'POST' && pathname === '/api/chat-analytics/events') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        return sendJson(res, 200, { success: true });
      }

      if (pathname === '/api/notifications/register') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const body = await readJsonBody(req);
        const token = typeof body.token === 'string' ? body.token.trim() : '';
        if (!token) return sendJson(res, 400, { error: 'Push token is required' });
        if (method === 'POST') {
          store.registerPushToken({
            token,
            principalId: auth.principal.id,
            platform: body.platform || null,
            deviceLabel: auth.principal.deviceLabel || auth.principal.name,
          });
          return sendJson(res, 200, { success: true });
        }
        if (method === 'DELETE') {
          store.unregisterPushToken(token);
          return sendJson(res, 200, { success: true });
        }
      }

      return sendJson(res, 404, { error: 'Not found', path: pathname });
    } catch (err) {
      const status = Number.isInteger(err?.statusCode) ? err.statusCode : 500;
      return sendJson(res, status, {
        error: status >= 500 ? 'Internal server error' : err?.message || 'Bad request',
      });
    }
  }

  const httpServer = http.createServer((req, res) => {
    void handleRequest(req, res);
  });
  let unixServer = null;
  let listenAddress = null;
  let backupTimer = null;

  return {
    store,
    eventBus,
    turnManager,
    loopRunner,
    outboundWebhooks,
    pushDispatcher,
    emailService,
    mediaStorage,
    commerce,
    httpServer,

    async start() {
      await new Promise((resolve, reject) => {
        httpServer.once('error', reject);
        httpServer.listen(port, host, () => {
          httpServer.off('error', reject);
          listenAddress = httpServer.address();
          resolve();
        });
      });

      if (socketPath) {
        fs.mkdirSync(path.dirname(path.resolve(socketPath)), { recursive: true });
        if (fs.existsSync(socketPath)) {
          fs.unlinkSync(socketPath);
        }
        unixServer = http.createServer((req, res) => {
          void handleRequest(req, res);
        });
        await new Promise((resolve, reject) => {
          unixServer.once('error', reject);
          unixServer.listen(socketPath, () => {
            unixServer.off('error', reject);
            try {
              fs.chmodSync(socketPath, 0o600);
            } catch {
              // Best effort on platforms that ignore socket chmod.
            }
            resolve();
          });
        });
      }

      loopRunner.startScheduler();

      if (backupIntervalMs > 0 && !backupTimer) {
        backupTimer = setInterval(() => {
          try {
            const snap = createHotBackup('scheduler');
            eventBus.publish('server.backup.created', {
              backup_id: snap.id,
              total_bytes: snap.totalBytes,
              pruned: snap.pruned?.length || 0,
              actor: 'scheduler',
            });
          } catch {
            // Best-effort scheduled backup.
          }
        }, backupIntervalMs);
        backupTimer.unref?.();
      }

      eventBus.publish('server.ready', {
        server_id: store.getServerMeta().serverId,
        url: this.getUrl(),
        mcp: Boolean(mcpNodeHandler),
      });

      return this.getInfo();
    },

    getUrl() {
      const addr = listenAddress || httpServer.address();
      if (!addr || typeof addr === 'string') return `http://${host}:${port}`;
      const displayHost =
        addr.address === '::' || addr.address === '0.0.0.0' ? '127.0.0.1' : addr.address;
      return `http://${displayHost}:${addr.port}`;
    },

    getInfo() {
      const meta = store.getServerMeta();
      const addr = listenAddress || httpServer.address();
      return {
        ...meta,
        version: CLI_VERSION,
        host: typeof addr === 'object' && addr ? addr.address : host,
        port: typeof addr === 'object' && addr ? addr.port : port,
        url: this.getUrl(),
        publicUrl: publicUrl || null,
        socketPath: socketPath || null,
        dbPath: resolvedDbPath,
        allowApply,
        mcpEnabled: Boolean(mcpNodeHandler),
      };
    },

    createPairing({
      label = 'iPhone Console',
      role = 'admin',
      ttlSeconds = 600,
      serverUrl = null,
    } = {}) {
      const meta = store.getServerMeta();
      const pairing = store.createPairingCode({ label, role, ttlSeconds });
      const targetUrl = serverUrl || publicUrl || this.getUrl();
      return {
        ...pairing,
        serverUrl: targetUrl,
        deepLink: buildPairingDeepLink({
          serverUrl: targetUrl,
          code: pairing.code,
          serverName: meta.serverName,
          serverId: meta.serverId,
        }),
      };
    },

    async close() {
      if (backupTimer) {
        clearInterval(backupTimer);
        backupTimer = null;
      }
      outboundWebhooks.close();
      pushDispatcher.close();
      loopRunner.closeAll();
      turnManager.closeAll();
      eventBus.closeAll();

      const closeServer = (srv) =>
        new Promise((resolve) => {
          if (!srv || !srv.listening) return resolve();
          srv.close(() => resolve());
        });

      await Promise.all([closeServer(httpServer), closeServer(unixServer)]);

      if (socketPath && fs.existsSync(socketPath)) {
        try {
          fs.unlinkSync(socketPath);
        } catch {
          // Ignore cleanup errors.
        }
      }

      store.close();

      if (ephemeralDir) {
        try {
          fs.rmSync(ephemeralDir, { recursive: true, force: true });
        } catch {
          // Ignore temp cleanup errors.
        }
      }
    },
  };
}
