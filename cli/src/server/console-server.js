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
  normalizeRole,
} from './auth.js';
import { buildPairingDeepLink } from './qr.js';
import { renderOperatorDashboard } from './dashboard.js';
import { OutboundWebhookDispatcher, validateOutboundWebhookUrl } from './outbound-webhooks.js';
import { PushNotificationDispatcher } from './push-relay.js';
import {
  extractInboundWebhookEventId,
  reconcileInboundWebhookEvent,
  verifyInboundWebhookSignature,
} from './inbound-webhooks.js';
import {
  disablePlaybook,
  enablePlaybook,
  getPlaybookById,
  listPlaybooksWithState,
} from './playbooks.js';
import {
  buildAgentCommerceManifest,
  calculateStorefrontQuote,
  currencyMinorDecimals,
  formatScaledDecimal,
  parseDecimalToScaled,
} from './storefront.js';
import { renderPublicStorefront } from './storefront-html.js';
import { calculateCashChange, renderPosRegister } from './pos-html.js';
import { buildRobotsTxt, buildSitemapXml, renderProductDetailPage } from './storefront-seo.js';
import { MAX_CSV_BYTES, importCsvIntoCommerce } from './csv-import.js';
import {
  computeOrderReceiptDigest,
  createStripeCheckoutSession,
  renderPrintableOrderReceiptHtml,
} from './payment-checkout.js';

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

function getGiftCardsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.giftCards === 'function') return commerce.giftCards();
  if (commerce.giftCards && typeof commerce.giftCards === 'object') return commerce.giftCards;
  return null;
}

function getStoreCreditsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.storeCredits === 'function') return commerce.storeCredits();
  if (commerce.storeCredits && typeof commerce.storeCredits === 'object')
    return commerce.storeCredits;
  return null;
}

function getSubscriptionsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.subscriptions === 'function') return commerce.subscriptions();
  if (commerce.subscriptions && typeof commerce.subscriptions === 'object')
    return commerce.subscriptions;
  return null;
}

function getShipmentsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.shipments === 'function') return commerce.shipments();
  if (commerce.shipments && typeof commerce.shipments === 'object') return commerce.shipments;
  return null;
}

function getAnalyticsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.analytics === 'function') return commerce.analytics();
  if (commerce.analytics && typeof commerce.analytics === 'object') return commerce.analytics;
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

function getReviewsApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.reviews === 'function') return commerce.reviews();
  if (commerce.reviews && typeof commerce.reviews === 'object') return commerce.reviews;
  return null;
}

function getLoyaltyApi(commerce) {
  if (!commerce) return null;
  if (typeof commerce.loyalty === 'function') return commerce.loyalty();
  if (commerce.loyalty && typeof commerce.loyalty === 'object') return commerce.loyalty;
  return null;
}

function escapeCsvCell(value) {
  const str = value === null || value === undefined ? '' : String(value);
  const safe = /^[=+\-@\t\r]/.test(str) ? `'${str}` : str;
  if (/[",\n\r]/.test(safe)) {
    return `"${safe.replace(/"/g, '""')}"`;
  }
  return safe;
}

function toFormulaSafeCsv(headers, rows) {
  const lines = [headers.map(escapeCsvCell).join(',')];
  for (const row of rows) {
    lines.push(row.map(escapeCsvCell).join(','));
  }
  return `${lines.join('\r\n')}\r\n`;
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
    bootstrapPrincipals = [],
  } = options;

  const startedAt = Date.now();
  const store = new ServerStateStore({ dbPath: stateDbPath, serverName });
  const eventBus = new ServerEventBus({ store });
  const outboundWebhooks = new OutboundWebhookDispatcher({ store, eventBus });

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
        const entry = {
          productId: prod.id,
          variantId: variant.id || null,
          sku: String(variant.sku),
          slug: prod.slug || null,
          name:
            variant.name && variant.name !== prod.name
              ? `${prod.name} — ${variant.name}`
              : prod.name,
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

    const quote = calculateStorefrontQuote({
      lineItems: resolvedItems,
      currency: sf.currency,
      taxRateBps: sf.taxRateBps,
      shippingFlatRate: inPerson ? '0.00' : sf.shippingFlatRate,
      freeShippingThreshold: inPerson ? null : sf.freeShippingThreshold,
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
      // Offline-First Retail Point-of-Sale (`GET /pos`, `POST /api/pos/checkout`)
      // ------------------------------------------------------------------------
      if (method === 'GET' && (pathname === '/pos' || pathname === '/pos/')) {
        const sf = store.getStorefrontConfig();
        const { html, csp } = renderPosRegister({
          serverName: sf.storeName || meta.serverName,
          currency: sf.currency,
          locale: sf.locale,
          accentColor: sf.accentColor,
          allowApply,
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

      if (method === 'POST' && pathname === '/api/pos/checkout') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!checkCommerceWriteGuards(res)) return;
        if (!commerce?.orders) {
          return sendJson(res, 503, { error: 'Commerce store unavailable.' });
        }
        const body = await readJsonBody(req);
        const paymentMethodRaw = String(body.paymentMethod || 'cash')
          .trim()
          .toLowerCase();
        if (!['cash', 'card', 'gift_card', 'other'].includes(paymentMethodRaw)) {
          return sendJson(res, 400, {
            error: 'paymentMethod must be one of: cash, card, gift_card, other.',
          });
        }
        const customerEmail =
          typeof body.customerEmail === 'string' && body.customerEmail.trim()
            ? body.customerEmail.trim().toLowerCase()
            : 'pos-walkin@store.local';

        try {
          const resolved = await resolveStorefrontQuote({
            items: body.items,
            couponCode: body.couponCode ?? null,
            giftCardCode: body.giftCardCode ?? null,
            inPerson: true,
          });
          if (resolved.outOfStock.length > 0) {
            return sendJson(res, 409, {
              error: 'Insufficient inventory for one or more scanned items.',
              outOfStock: resolved.outOfStock,
            });
          }

          let cash = null;
          const dueScaled = parseDecimalToScaled(resolved.quote.amountDue, 'amountDue');
          if (paymentMethodRaw === 'cash' && dueScaled > 0n) {
            const tenderedStr =
              body.tenderedAmount !== undefined && body.tenderedAmount !== null
                ? String(body.tenderedAmount)
                : resolved.quote.amountDue;
            cash = calculateCashChange(
              resolved.quote.amountDue,
              tenderedStr,
              resolved.quote.currency,
            );
            if (!cash.sufficient) {
              return sendJson(res, 400, {
                error: `Insufficient cash tendered (short by ${cash.shortfall} ${cash.currency}).`,
                cash,
              });
            }
          }

          let customer = null;
          if (typeof commerce.customers?.getByEmail === 'function') {
            customer = await commerce.customers.getByEmail(customerEmail).catch(() => null);
          }
          if (!customer) {
            const allCust = await safeCommerceList(() => commerce.customers?.list?.());
            customer =
              allCust.find(
                (c) =>
                  String(c?.email || '')
                    .trim()
                    .toLowerCase() === customerEmail,
              ) || null;
          }
          if (!customer) {
            customer = await commerce.customers.create({
              email: customerEmail,
              firstName: customerEmail === 'pos-walkin@store.local' ? 'Walk-In' : 'POS',
              lastName: 'Customer',
            });
          }

          const orderItems = resolved.quote.items.map((it) => ({
            sku: it.sku,
            name: it.name,
            quantity: it.quantity,
            unitPrice: it.unitPrice,
          }));
          const order =
            typeof commerce.orders.createExact === 'function'
              ? await commerce.orders.createExact({
                  customerId: customer.id,
                  items: orderItems,
                  currency: resolved.quote.currency,
                })
              : await commerce.orders.create({
                  customerId: customer.id,
                  items: orderItems.map((it) => ({ ...it, unitPrice: Number(it.unitPrice) })),
                  currency: resolved.quote.currency,
                });
          const orderRef = order.orderNumber || order.id;

          let giftCardRedemption = null;
          if (
            resolved.giftCard &&
            resolved.quote.appliedGiftCard &&
            parseDecimalToScaled(resolved.quote.appliedGiftCard.appliedAmount, 'giftCard') > 0n &&
            typeof commerce.giftCards?.charge === 'function'
          ) {
            const tx = await commerce.giftCards.charge(
              resolved.giftCard.id,
              resolved.quote.appliedGiftCard.appliedAmount,
              order.id,
              `POS sale ${orderRef}`,
            );
            giftCardRedemption = {
              code: resolved.giftCard.code,
              amountApplied: resolved.quote.appliedGiftCard.appliedAmount,
              balanceAfter: String(
                tx?.balanceAfter ?? resolved.quote.appliedGiftCard.remainingBalance,
              ),
            };
          }

          // Record settled payment in the commerce ledger (capped to order ledger total so tax never overflows invariant)
          let paymentRecord = null;
          if (dueScaled > 0n && commerce.payments) {
            const orderTotalScaled = parseDecimalToScaled(
              String(order.totalAmountExact ?? order.totalAmount ?? resolved.quote.amountDue),
              'orderTotal',
            );
            const recordScaled = dueScaled <= orderTotalScaled ? dueScaled : orderTotalScaled;
            if (recordScaled > 0n) {
              const decimals = currencyMinorDecimals(resolved.quote.currency);
              const recordAmt = formatScaledDecimal(recordScaled, decimals);
              const ledgerMethod = paymentMethodRaw === 'card' ? 'credit_card' : 'other';
              let pay =
                typeof commerce.payments.createExact === 'function'
                  ? await commerce.payments.createExact({
                      orderId: order.id,
                      amount: recordAmt,
                      currency: resolved.quote.currency,
                      paymentMethod: ledgerMethod,
                    })
                  : await commerce.payments.create({
                      orderId: order.id,
                      amount: Number(recordAmt),
                      currency: resolved.quote.currency,
                      method: ledgerMethod,
                    });
              if (pay?.id && typeof commerce.payments.markCompleted === 'function') {
                pay = await commerce.payments.markCompleted(pay.id).catch(() => pay);
              }
              paymentRecord = pay;
            }
          }

          const createdAt = order.createdAt || new Date().toISOString();
          const receiptDigest = computeOrderReceiptDigest({
            orderId: order.id,
            orderNumber: orderRef,
            currency: resolved.quote.currency,
            totalAmount: resolved.quote.total,
            amountDue: resolved.quote.amountDue,
            giftCardApplied: resolved.quote.giftCardApplied,
            items: resolved.quote.items,
            createdAt,
          });
          const receiptUrl = `/api/storefront/orders/${encodeURIComponent(orderRef)}/receipt?email=${encodeURIComponent(customerEmail)}`;

          eventBus.publish('commerce.pos.sale_completed', {
            order_id: order.id,
            order_number: orderRef,
            payment_method: paymentMethodRaw,
            total: resolved.quote.total,
            currency: resolved.quote.currency,
            change_due: cash?.changeDue || '0.00',
            cashier: auth.principal.name,
            receipt_digest: receiptDigest,
          });
          eventBus.publish('commerce.order.created', {
            order_id: order.id,
            order_number: orderRef,
            source: 'pos',
            total: resolved.quote.total,
            currency: resolved.quote.currency,
            actor: auth.principal.name,
          });

          return sendJson(res, 201, {
            success: true,
            order: {
              id: order.id,
              orderNumber: orderRef,
              status: order.status || 'pending',
              currency: resolved.quote.currency,
              totalAmount: resolved.quote.total,
              amountDue: resolved.quote.amountDue,
              items: resolved.quote.items,
              createdAt,
            },
            quote: resolved.quote,
            paymentMethod: paymentMethodRaw,
            paymentRecord,
            cash,
            giftCard: giftCardRedemption,
            receiptDigest,
            receiptUrl,
          });
        } catch (err) {
          return sendJson(res, err.statusCode || 400, {
            error: err instanceof Error ? err.message : String(err),
          });
        }
      }

      // ------------------------------------------------------------------------
      // Public Storefront Web App (`GET /shop`, `/shop/p/:sku`), SEO, & API
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/robots.txt') {
        const sf = store.getStorefrontConfig();
        const origin =
          publicUrl ||
          `${isRequestHttps(req) ? 'https' : 'http'}://${req.headers.host || `${host}:${port}`}`;
        res.writeHead(200, {
          'Content-Type': 'text/plain; charset=utf-8',
          'Cache-Control': 'public, max-age=300',
          ...SECURITY_HEADERS,
        });
        res.end(buildRobotsTxt({ origin, storefrontEnabled: Boolean(sf.enabled) }));
        return;
      }

      if (method === 'GET' && pathname === '/sitemap.xml') {
        const sf = store.getStorefrontConfig();
        const origin =
          publicUrl ||
          `${isRequestHttps(req) ? 'https' : 'http'}://${req.headers.host || `${host}:${port}`}`;
        const products = sf.enabled ? await listPublicStorefrontProducts() : [];
        res.writeHead(200, {
          'Content-Type': 'application/xml; charset=utf-8',
          'Cache-Control': 'public, max-age=300',
          ...SECURITY_HEADERS,
        });
        res.end(
          buildSitemapXml({
            origin,
            storefrontEnabled: Boolean(sf.enabled),
            products,
          }),
        );
        return;
      }

      if (method === 'GET' && (pathname === '/shop' || pathname === '/shop/')) {
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        const origin =
          publicUrl ||
          `${isRequestHttps(req) ? 'https' : 'http'}://${req.headers.host || `${host}:${port}`}`;
        const products = await listPublicStorefrontProducts();
        const { html, csp } = renderPublicStorefront({
          storeName: sf.storeName || meta.serverName,
          tagline: sf.tagline,
          theme: sf.theme,
          logoUrl: sf.logoUrl,
          announcementText: sf.announcementText,
          accentColor: sf.accentColor,
          supportEmail: sf.supportEmail,
          locale: sf.locale,
          lang: url.searchParams.get('lang'),
          origin,
          currency: sf.currency,
          products,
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

      const productPageMatch = pathname.match(/^\/shop\/p\/([^/]+)$/);
      if (method === 'GET' && productPageMatch) {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        const sku = decodeURIComponent(productPageMatch[1]).trim();
        const products = await listPublicStorefrontProducts();
        const found = products.find((p) => p.sku === sku) || null;
        if (!found) {
          return sendJson(res, 404, { error: 'Product not found.' });
        }
        let approvedReviews = [];
        if (typeof commerce?.reviews?.list === 'function' && found.productId) {
          const allRevs = await safeCommerceList(() => commerce.reviews.list());
          approvedReviews = allRevs
            .filter(
              (r) =>
                r?.productId === found.productId &&
                String(r?.status || '').toLowerCase() === 'approved',
            )
            .map((r) => ({
              id: r.id,
              rating: r.rating,
              title: r.title || '',
              body: r.body || '',
              verifiedPurchase: Boolean(r.verifiedPurchase),
              helpfulCount: Number(r.helpfulCount || 0),
              createdAt: r.createdAt || null,
            }));
        }
        const origin =
          publicUrl ||
          `${isRequestHttps(req) ? 'https' : 'http'}://${req.headers.host || `${host}:${port}`}`;
        const { html, csp } = renderProductDetailPage({
          storeName: sf.storeName || meta.serverName,
          accentColor: sf.accentColor,
          supportEmail: sf.supportEmail,
          locale: sf.locale,
          lang: url.searchParams.get('lang'),
          origin,
          currency: sf.currency,
          product: found,
          reviews: approvedReviews,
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

      if (method === 'GET' && pathname === '/.well-known/agent-commerce.json') {
        const sf = store.getStorefrontConfig();
        const policy = store.getOperatorPolicy();
        const products = sf.enabled ? await listPublicStorefrontProducts() : [];
        const base =
          publicUrl ||
          `${isRequestHttps(req) ? 'https' : 'http'}://${req.headers.host || `${host}:${port}`}`;
        return sendJson(
          res,
          200,
          buildAgentCommerceManifest({
            serverMeta: meta,
            storefront: sf,
            baseUrl: base,
            allowApply,
            maintenanceMode: Boolean(policy.maintenanceMode),
            kernel,
            mcpEnabled: Boolean(mcpNodeHandler),
            productCount: products.length,
          }),
        );
      }

      if (method === 'GET' && pathname === '/api/storefront/config') {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        const policy = store.getOperatorPolicy();
        return sendJson(res, 200, {
          enabled: sf.enabled,
          storeName: sf.storeName || meta.serverName,
          tagline: sf.tagline,
          theme: sf.theme || 'modern',
          logoUrl: sf.logoUrl || null,
          announcementText: sf.announcementText || null,
          currency: sf.currency,
          locale: sf.locale,
          accentColor: sf.accentColor,
          supportEmail: sf.supportEmail,
          taxRateBps: sf.taxRateBps,
          shippingFlatRate: sf.shippingFlatRate,
          freeShippingThreshold: sf.freeShippingThreshold,
          paymentMode: sf.paymentMode || 'invoice',
          stripeCheckoutReady: Boolean(sf.paymentMode === 'stripe_checkout' && stripeSecretKey),
          maintenanceMode: Boolean(policy.maintenanceMode),
          checkoutAvailable: Boolean(sf.checkoutEnabled && allowApply && !policy.maintenanceMode),
        });
      }

      if (method === 'GET' && pathname === '/api/storefront/products') {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        const q = url.searchParams.get('q') || '';
        const limit = parseIntParam(url.searchParams.get('limit'), 100, { min: 1, max: 250 });
        const products = await listPublicStorefrontProducts({ query: q });
        return sendJson(res, 200, {
          products: products.slice(0, limit),
          total: products.length,
          currency: sf.currency,
        });
      }

      const storefrontReviewsMatch = pathname.match(
        /^\/api\/storefront\/products\/([^/]+)\/reviews$/,
      );
      if (method === 'GET' && storefrontReviewsMatch) {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        const sku = decodeURIComponent(storefrontReviewsMatch[1]).trim();
        const products = await listPublicStorefrontProducts();
        const found = products.find((p) => p.sku === sku) || null;
        if (!found) {
          return sendJson(res, 404, { error: 'Product not found.' });
        }
        const summary =
          typeof commerce?.reviews?.getSummary === 'function'
            ? await commerce.reviews.getSummary(found.productId).catch(() => null)
            : null;
        const allRevs =
          typeof commerce?.reviews?.list === 'function'
            ? await safeCommerceList(() => commerce.reviews.list())
            : [];
        const reviews = allRevs
          .filter(
            (r) =>
              r?.productId === found.productId &&
              String(r?.status || '').toLowerCase() === 'approved',
          )
          .map((r) => ({
            id: r.id,
            rating: r.rating,
            title: r.title || '',
            body: r.body || '',
            verifiedPurchase: Boolean(r.verifiedPurchase),
            helpfulCount: Number(r.helpfulCount || 0),
            createdAt: r.createdAt || null,
          }));
        return sendJson(res, 200, {
          sku: found.sku,
          productId: found.productId,
          averageRating: Number(summary?.averageRating || 0),
          totalReviews: Number(summary?.totalReviews || reviews.length),
          ratingDistribution: summary?.ratingDistribution || [0, 0, 0, 0, 0],
          reviews,
        });
      }

      if (method === 'POST' && storefrontReviewsMatch) {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-checkout', 10)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        if (!checkCommerceWriteGuards(res)) return;
        if (!commerce?.reviews || !commerce?.customers) {
          return sendJson(res, 503, { error: 'Commerce reviews unavailable.' });
        }
        const sku = decodeURIComponent(storefrontReviewsMatch[1]).trim();
        const products = await listPublicStorefrontProducts();
        const found = products.find((p) => p.sku === sku) || null;
        if (!found) {
          return sendJson(res, 404, { error: 'Product not found.' });
        }
        const body = await readJsonBody(req);
        const email = typeof body.email === 'string' ? body.email.trim().toLowerCase() : '';
        const rating = Number.parseInt(String(body.rating ?? 0), 10);
        const title = typeof body.title === 'string' ? body.title.trim().slice(0, 120) : '';
        const reviewBody = typeof body.body === 'string' ? body.body.trim().slice(0, 2000) : '';
        if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
          return sendJson(res, 400, { error: 'A valid reviewer email is required.' });
        }
        if (!Number.isInteger(rating) || rating < 1 || rating > 5) {
          return sendJson(res, 400, { error: 'Rating must be an integer between 1 and 5.' });
        }
        if (!title) {
          return sendJson(res, 400, { error: 'Review title is required.' });
        }

        let customer = null;
        if (typeof commerce.customers.getByEmail === 'function') {
          customer = await commerce.customers.getByEmail(email).catch(() => null);
        }
        if (!customer) {
          const allCustomers = await safeCommerceList(() => commerce.customers.list());
          customer =
            allCustomers.find(
              (c) =>
                String(c?.email || '')
                  .trim()
                  .toLowerCase() === email,
            ) || null;
        }
        if (!customer) {
          customer = await commerce.customers.create({
            email,
            firstName: email.split('@')[0] || 'Reviewer',
            lastName: '-',
          });
        }

        // Automatically verify if customer previously purchased this SKU
        let verifiedPurchase = false;
        const allOrders = await safeCommerceList(() => commerce.orders?.list?.());
        for (const ord of allOrders) {
          if (ord?.customerId !== customer.id) continue;
          if (Array.isArray(ord.items) && ord.items.some((it) => it?.sku === found.sku)) {
            verifiedPurchase = true;
            break;
          }
        }

        const created = await commerce.reviews.create({
          productId: found.productId,
          customerId: customer.id,
          rating,
          title,
          ...(reviewBody ? { body: reviewBody } : {}),
          verifiedPurchase,
        });
        const esc = store.createEscalation({
          loopId: 'storefront-reviews',
          type: 'review_moderation',
          severity: 'low',
          title: `New ${rating}★ review for ${found.name} (${found.sku})`,
          description: `${verifiedPurchase ? '[Verified Buyer] ' : ''}"${title}" by ${email}`,
          toolName: 'reviews.moderate',
          toolInput: { reviewId: created.id, sku: found.sku, rating, verifiedPurchase },
        });
        eventBus.publish('commerce.review.submitted', {
          review_id: created.id,
          product_id: found.productId,
          sku: found.sku,
          rating,
          verified_purchase: verifiedPurchase,
          escalation_id: esc.id,
          source: 'storefront',
        });
        eventBus.publish('escalation.created', {
          escalation_id: esc.id,
          title: esc.title,
          severity: esc.severity,
          type: esc.type,
        });
        return sendJson(res, 201, {
          success: true,
          review: {
            id: created.id,
            sku: found.sku,
            rating: created.rating,
            title: created.title,
            body: created.body || '',
            status: created.status,
            verifiedPurchase: Boolean(created.verifiedPurchase),
            createdAt: created.createdAt || null,
          },
          escalationId: esc.id,
        });
      }

      if (method === 'GET' && pathname === '/api/storefront/loyalty') {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        const ref = String(url.searchParams.get('orderNumber') || '').trim();
        const emailParam = String(url.searchParams.get('email') || '')
          .trim()
          .toLowerCase();
        if (!ref || !emailParam) {
          return sendJson(res, 400, {
            error: 'Both orderNumber and email query parameters are required.',
          });
        }
        const allOrders = await safeCommerceList(() => commerce?.orders?.list?.());
        const order = allOrders.find((o) => o?.orderNumber === ref || o?.id === ref) || null;
        if (!order || !order.customerId) {
          return sendJson(res, 404, { error: 'Order not found.' });
        }
        const customer =
          typeof commerce?.customers?.get === 'function'
            ? await commerce.customers.get(order.customerId).catch(() => null)
            : null;
        const ownerEmail = String(customer?.email || '')
          .trim()
          .toLowerCase();
        const bufA = Buffer.from(emailParam, 'utf8');
        const bufB = Buffer.from(ownerEmail, 'utf8');
        if (
          bufA.length === 0 ||
          bufA.length !== bufB.length ||
          !crypto.timingSafeEqual(bufA, bufB)
        ) {
          return sendJson(res, 404, { error: 'Order not found.' });
        }

        const programs = await safeCommerceList(() => commerce?.loyalty?.listPrograms?.());
        const activeProg =
          programs.find((p) => String(p?.status || '').toLowerCase() === 'active') || null;
        if (!activeProg || typeof commerce?.loyalty?.getAccountByCustomer !== 'function') {
          return sendJson(res, 200, { enrolled: false, programName: null, pointsBalance: 0 });
        }
        const acct = await commerce.loyalty
          .getAccountByCustomer(customer.id, activeProg.id)
          .catch(() => null);
        if (!acct) {
          return sendJson(res, 200, {
            enrolled: false,
            programName: activeProg.name,
            pointsBalance: 0,
            lifetimePoints: 0,
            tier: null,
          });
        }
        return sendJson(res, 200, {
          enrolled: true,
          programName: activeProg.name,
          pointsPerDollar: Number(activeProg.pointsPerDollar || 0),
          pointsBalance: Number(acct.pointsBalance || 0),
          lifetimePoints: Number(acct.lifetimePoints || 0),
          tier: acct.tier || 'bronze',
        });
      }

      if (method === 'POST' && pathname === '/api/storefront/carts/sync') {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 40)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        if (!checkCommerceWriteGuards(res)) return;
        if (!commerce?.carts) {
          return sendJson(res, 503, { error: 'Commerce carts unavailable.' });
        }
        const body = await readJsonBody(req);
        const email = typeof body.email === 'string' ? body.email.trim().toLowerCase() : '';
        if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email) || email.length > 160) {
          return sendJson(res, 400, { error: 'A valid customer email is required to sync cart.' });
        }
        try {
          const resolved = await resolveStorefrontQuote({ items: body.items });
          const allCarts = await safeCommerceList(() => commerce.carts.list());
          let cart =
            allCarts.find(
              (c) =>
                String(c?.customerEmail || '')
                  .trim()
                  .toLowerCase() === email && String(c?.status || '').toLowerCase() === 'active',
            ) || null;
          if (!cart) {
            cart = await commerce.carts.create({
              customerEmail: email,
              currency: resolved.quote.currency,
            });
          } else if (typeof commerce.carts.clearItems === 'function') {
            await commerce.carts.clearItems(cart.id).catch(() => undefined);
          }

          for (const it of resolved.quote.items) {
            if (typeof commerce.carts.addItemExact === 'function') {
              await commerce.carts.addItemExact(cart.id, {
                sku: it.sku,
                name: it.name,
                quantity: it.quantity,
                unitPrice: it.unitPrice,
              });
            } else if (typeof commerce.carts.addItem === 'function') {
              await commerce.carts.addItem(cart.id, {
                sku: it.sku,
                name: it.name,
                quantity: it.quantity,
                unitPrice: Number(it.unitPrice),
              });
            }
          }
          const updatedCart =
            typeof commerce.carts.get === 'function'
              ? await commerce.carts.get(cart.id).catch(() => cart)
              : cart;
          eventBus.publish('commerce.cart.synced', {
            cart_id: updatedCart.id,
            cart_number: updatedCart.cartNumber || null,
            customer_email: email,
            item_count: updatedCart.itemCount ?? resolved.quote.items.length,
            subtotal: String(updatedCart.subtotalExact ?? resolved.quote.subtotal),
            currency: resolved.quote.currency,
            source: 'storefront',
          });
          return sendJson(res, 200, {
            success: true,
            cartId: updatedCart.id,
            cartNumber: updatedCart.cartNumber || null,
            itemCount: updatedCart.itemCount ?? resolved.quote.items.length,
            subtotal: String(updatedCart.subtotalExact ?? resolved.quote.subtotal),
            currency: resolved.quote.currency,
          });
        } catch (err) {
          return sendJson(res, err.statusCode || 400, {
            error: err instanceof Error ? err.message : String(err),
          });
        }
      }

      if (method === 'POST' && pathname === '/api/storefront/quote') {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        const body = await readJsonBody(req);
        try {
          const resolved = await resolveStorefrontQuote({
            items: body.items,
            couponCode: body.couponCode ?? body.coupon_code ?? null,
            giftCardCode: body.giftCardCode ?? body.gift_card_code ?? null,
            inPerson: Boolean(body.inPerson),
          });
          return sendJson(res, 200, {
            quote: resolved.quote,
            outOfStock: resolved.outOfStock,
            couponWarning: resolved.couponWarning,
            giftCardWarning: resolved.giftCardWarning,
          });
        } catch (err) {
          return sendJson(res, err.statusCode || 400, {
            error: err instanceof Error ? err.message : String(err),
          });
        }
      }

      if (method === 'POST' && pathname === '/api/storefront/checkout') {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-checkout', 15)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        if (!sf.checkoutEnabled) {
          return sendJson(res, 403, { error: 'Public checkout is currently disabled.' });
        }
        if (!allowApply) {
          return sendJson(res, 403, {
            error: 'Server is running in preview-only mode. Restart with --apply to accept orders.',
            previewOnly: true,
          });
        }
        if (store.getOperatorPolicy().maintenanceMode) {
          return sendJson(res, 503, {
            error: 'Store is temporarily in maintenance mode. Please try again shortly.',
            maintenanceMode: true,
          });
        }
        if (!commerce) {
          return sendJson(res, 503, { error: 'Commerce store unavailable.' });
        }

        const body = await readJsonBody(req);
        const email = typeof body.email === 'string' ? body.email.trim().toLowerCase() : '';
        const firstName = typeof body.firstName === 'string' ? body.firstName.trim() : '';
        const lastName = typeof body.lastName === 'string' ? body.lastName.trim() : '';
        const shippingAddress =
          typeof body.shippingAddress === 'string' ? body.shippingAddress.trim() : '';
        const couponCodeInput = body.couponCode ?? body.coupon_code ?? null;
        const giftCardCodeInput = body.giftCardCode ?? body.gift_card_code ?? null;
        if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email) || email.length > 160) {
          return sendJson(res, 400, { error: 'A valid customer email is required.' });
        }
        if (!firstName || !lastName) {
          return sendJson(res, 400, { error: 'Customer firstName and lastName are required.' });
        }

        const rawIdemKey =
          (typeof req.headers['idempotency-key'] === 'string' && req.headers['idempotency-key']) ||
          (typeof body.idempotencyKey === 'string' && body.idempotencyKey) ||
          '';
        const idempotencyKey = rawIdemKey.trim().slice(0, 128) || null;
        const requestHash = idempotencyKey
          ? crypto
              .createHash('sha256')
              .update(
                JSON.stringify({
                  email,
                  firstName,
                  lastName,
                  shippingAddress,
                  couponCode: couponCodeInput,
                  giftCardCode: giftCardCodeInput,
                  items: body.items,
                }),
              )
              .digest('hex')
          : null;

        if (idempotencyKey) {
          const prior = store.getStorefrontIdempotency(idempotencyKey);
          if (prior) {
            if (prior.requestHash !== requestHash) {
              return sendJson(res, 409, {
                error: 'Idempotency-Key was already used with a different checkout payload.',
              });
            }
            return sendJson(res, prior.statusCode, prior.payload, {
              'X-Idempotent-Replay': 'true',
            });
          }
        }

        try {
          const resolved = await resolveStorefrontQuote({
            items: body.items,
            couponCode: couponCodeInput,
            giftCardCode: giftCardCodeInput,
          });
          if (resolved.outOfStock.length > 0) {
            return sendJson(res, 409, {
              error: 'Insufficient inventory for one or more requested items.',
              outOfStock: resolved.outOfStock,
            });
          }

          // Find or create customer
          let customer = null;
          if (typeof commerce.customers.getByEmail === 'function') {
            customer = await commerce.customers.getByEmail(email).catch(() => null);
          }
          if (!customer) {
            const allCustomers = await safeCommerceList(() => commerce.customers.list());
            customer =
              allCustomers.find(
                (c) =>
                  String(c?.email || '')
                    .trim()
                    .toLowerCase() === email,
              ) || null;
          }
          if (!customer) {
            customer = await commerce.customers.create({
              email,
              firstName,
              lastName,
              ...(typeof body.phone === 'string' && body.phone.trim()
                ? { phone: body.phone.trim() }
                : {}),
            });
          }

          const orderItems = resolved.quote.items.map((it) => ({
            sku: it.sku,
            name: it.name,
            quantity: it.quantity,
            unitPrice: it.unitPrice,
          }));
          const order =
            typeof commerce.orders.createExact === 'function'
              ? await commerce.orders.createExact({
                  customerId: customer.id,
                  items: orderItems,
                  currency: resolved.quote.currency,
                })
              : await commerce.orders.create({
                  customerId: customer.id,
                  items: orderItems.map((it) => ({ ...it, unitPrice: Number(it.unitPrice) })),
                  currency: resolved.quote.currency,
                });

          const orderRef = order.orderNumber || order.id;

          // Charge active gift card if applied in quote
          let giftCardRedemption = null;
          if (
            resolved.giftCard &&
            resolved.quote.appliedGiftCard &&
            parseDecimalToScaled(resolved.quote.appliedGiftCard.appliedAmount, 'giftCard') > 0n &&
            typeof commerce.giftCards?.charge === 'function'
          ) {
            const tx = await commerce.giftCards.charge(
              resolved.giftCard.id,
              resolved.quote.appliedGiftCard.appliedAmount,
              order.id,
              `Storefront checkout ${orderRef}`,
            );
            giftCardRedemption = {
              code: resolved.giftCard.code,
              amountApplied: resolved.quote.appliedGiftCard.appliedAmount,
              balanceAfter: String(
                tx?.balanceAfter ?? resolved.quote.appliedGiftCard.remainingBalance,
              ),
              transactionId: tx?.id || null,
            };
          }

          // Optionally create a hosted Stripe Checkout Session when configured & balance remains due
          let payment = {
            provider: 'invoice',
            amountDue: resolved.quote.amountDue,
            currency: resolved.quote.currency,
            checkoutUrl: null,
            sessionId: null,
          };
          const dueScaled = parseDecimalToScaled(resolved.quote.amountDue, 'amountDue');
          if (sf.paymentMode === 'stripe_checkout' && dueScaled > 0n) {
            if (!stripeSecretKey) {
              return sendJson(res, 503, {
                error:
                  'Stripe Checkout is enabled on this storefront, but STATESET_STRIPE_SECRET_KEY is not configured.',
              });
            }
            const origin = (
              publicUrl ||
              `${isRequestHttps(req) ? 'https' : 'http'}://${req.headers.host || `${host}:${port}`}`
            ).replace(/\/+$/, '');
            const session = await createStripeCheckoutSession({
              secretKey: stripeSecretKey,
              order: { id: order.id, orderNumber: orderRef },
              quote: resolved.quote,
              customerEmail: email,
              successUrl: `${origin}/shop?order=${encodeURIComponent(orderRef)}&paid=1`,
              cancelUrl: `${origin}/shop?order=${encodeURIComponent(orderRef)}&cancelled=1`,
              storeName: sf.storeName || meta.serverName,
              idempotencyKey: idempotencyKey || order.id,
              apiBaseUrl: stripeApiBaseUrl,
              fetchImpl: stripeFetch || fetch,
            });
            payment = {
              provider: session.provider,
              amountDue: resolved.quote.amountDue,
              currency: session.currency,
              checkoutUrl: session.checkoutUrl,
              sessionId: session.sessionId,
            };
          }

          // Auto-earn loyalty points if an active loyalty program is configured
          let loyaltyAward = null;
          if (typeof commerce.loyalty?.listPrograms === 'function') {
            try {
              const programs = await safeCommerceList(() => commerce.loyalty.listPrograms());
              const activeProg = programs.find(
                (p) =>
                  String(p?.status || '').toLowerCase() === 'active' &&
                  Number(p?.pointsPerDollar || 0) > 0,
              );
              if (activeProg) {
                const wholeUnits = parseDecimalToScaled(resolved.quote.total, 'total') / 10_000n;
                const earnedBig =
                  wholeUnits * BigInt(Math.floor(Number(activeProg.pointsPerDollar)));
                const pointsEarned = Number(
                  earnedBig > 1_000_000_000n ? 1_000_000_000n : earnedBig,
                );
                if (pointsEarned > 0) {
                  let acct =
                    typeof commerce.loyalty.getAccountByCustomer === 'function'
                      ? await commerce.loyalty
                          .getAccountByCustomer(customer.id, activeProg.id)
                          .catch(() => null)
                      : null;
                  if (!acct && typeof commerce.loyalty.enroll === 'function') {
                    acct = await commerce.loyalty.enroll({
                      programId: activeProg.id,
                      customerId: customer.id,
                    });
                  }
                  if (acct && typeof commerce.loyalty.adjustPoints === 'function') {
                    await commerce.loyalty.adjustPoints({
                      accountId: acct.id,
                      points: pointsEarned,
                      transactionType: 'earn',
                      reason: `Storefront checkout ${orderRef}`,
                    });
                    const refreshed =
                      typeof commerce.loyalty.getAccount === 'function'
                        ? await commerce.loyalty.getAccount(acct.id).catch(() => acct)
                        : acct;
                    loyaltyAward = {
                      programId: activeProg.id,
                      programName: activeProg.name,
                      pointsEarned,
                      pointsBalance: Number(refreshed?.pointsBalance ?? pointsEarned),
                      tier: refreshed?.tier || 'bronze',
                    };
                  }
                }
              }
            } catch {
              // Loyalty award is best-effort and must not fail checkout.
            }
          }

          const createdAt = order.createdAt || new Date().toISOString();
          const receiptDigest = computeOrderReceiptDigest({
            orderId: order.id,
            orderNumber: orderRef,
            currency: resolved.quote.currency,
            totalAmount: resolved.quote.total,
            amountDue: resolved.quote.amountDue,
            giftCardApplied: resolved.quote.giftCardApplied,
            items: resolved.quote.items,
            createdAt,
          });
          const trackingUrl = `/api/storefront/orders/${encodeURIComponent(orderRef)}?email=${encodeURIComponent(email)}`;
          const receiptUrl = `/api/storefront/orders/${encodeURIComponent(orderRef)}/receipt?email=${encodeURIComponent(email)}`;

          // Note: the embedded commerce engine atomically allocates tracked inventory
          // inside `orders.createExact` / `orders.create`; avoid double-decrementing here.

          eventBus.publish('commerce.order.created', {
            order_id: order.id,
            order_number: order.orderNumber || null,
            source: 'storefront',
            customer_email: email,
            total: resolved.quote.total,
            amount_due: resolved.quote.amountDue,
            gift_card_applied: resolved.quote.giftCardApplied,
            payment_provider: payment.provider,
            currency: resolved.quote.currency,
            coupon_code: resolved.quote.appliedPromotion?.code || null,
            shipping_address: shippingAddress || null,
            receipt_digest: receiptDigest,
            actor: `storefront:${email}`,
          });

          const responsePayload = {
            success: true,
            order: {
              id: order.id,
              orderNumber: orderRef,
              status: order.status || 'pending',
              currency: resolved.quote.currency,
              totalAmount: resolved.quote.total,
              amountDue: resolved.quote.amountDue,
              items: resolved.quote.items,
              createdAt,
            },
            quote: resolved.quote,
            giftCard: giftCardRedemption,
            loyalty: loyaltyAward,
            payment,
            receiptDigest,
            receiptUrl,
            trackingUrl,
          };

          if (idempotencyKey && requestHash) {
            store.saveStorefrontIdempotency(idempotencyKey, requestHash, 201, responsePayload);
          }

          return sendJson(res, 201, responsePayload);
        } catch (err) {
          return sendJson(res, err.statusCode || 400, {
            error: err instanceof Error ? err.message : String(err),
          });
        }
      }

      const storefrontReturnMatch = pathname.match(/^\/api\/storefront\/orders\/([^/]+)\/return$/);
      if (method === 'POST' && storefrontReturnMatch) {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-checkout', 10)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        if (!checkCommerceWriteGuards(res)) return;
        if (!commerce?.orders || !commerce?.returns) {
          return sendJson(res, 503, { error: 'Commerce store unavailable.' });
        }
        const ref = decodeURIComponent(storefrontReturnMatch[1]).trim();
        const body = await readJsonBody(req);
        const emailParam = String(body.email || '')
          .trim()
          .toLowerCase();
        const rawReason = String(body.reason || '').trim();
        if (!ref || !emailParam || !rawReason) {
          return sendJson(res, 400, {
            error: 'Order reference, customer email, and return reason are required.',
          });
        }

        let order = null;
        if (typeof commerce.orders.get === 'function') {
          order = await commerce.orders.get(ref).catch(() => null);
        }
        if (!order) {
          const allOrders = await safeCommerceList(() => commerce.orders.list());
          order = allOrders.find((o) => o?.orderNumber === ref || o?.id === ref) || null;
        }
        if (!order || !order.customerId) {
          return sendJson(res, 404, { error: 'Order not found.' });
        }
        const customer =
          typeof commerce.customers?.get === 'function'
            ? await commerce.customers.get(order.customerId).catch(() => null)
            : null;
        const ownerEmail = String(customer?.email || '')
          .trim()
          .toLowerCase();
        const bufA = Buffer.from(emailParam, 'utf8');
        const bufB = Buffer.from(ownerEmail, 'utf8');
        if (
          bufA.length === 0 ||
          bufA.length !== bufB.length ||
          !crypto.timingSafeEqual(bufA, bufB)
        ) {
          return sendJson(res, 404, { error: 'Order not found.' });
        }

        const VALID_REASONS = new Set([
          'defective',
          'wrong_item',
          'not_as_described',
          'changed_mind',
          'better_price_found',
          'no_longer_needed',
          'damaged',
          'other',
        ]);
        const normalizedReason = rawReason.toLowerCase().replace(/\s+/g, '_');
        const reasonEnum = VALID_REASONS.has(normalizedReason) ? normalizedReason : 'other';
        const returnItems =
          Array.isArray(body.items) && body.items.length > 0
            ? body.items.map((it) => ({
                orderItemId: String(it.orderItemId),
                quantity: Math.max(1, Number.parseInt(String(it.quantity ?? 1), 10) || 1),
              }))
            : (Array.isArray(order.items) ? order.items : []).map((it) => ({
                orderItemId: it.id,
                quantity: it.quantity || 1,
              }));

        try {
          const createdReturn = await commerce.returns.create({
            orderId: order.id,
            reason: reasonEnum,
            reasonDetails: rawReason.slice(0, 500),
            items: returnItems,
          });
          const orderRef = order.orderNumber || order.id;
          const esc = store.createEscalation({
            loopId: 'storefront-returns',
            type: 'customer_return',
            severity: 'medium',
            title: `Customer return requested for ${orderRef}`,
            description: `${emailParam} requested a return (${rawReason.slice(0, 200)}). Refund amount: ${createdReturn.refundAmount ?? order.totalAmountExact ?? ''}.`,
            toolName: 'returns.approve',
            toolInput: {
              returnId: createdReturn.id,
              orderId: order.id,
              orderNumber: orderRef,
              email: emailParam,
            },
          });
          eventBus.publish('commerce.return.requested', {
            return_id: createdReturn.id,
            order_id: order.id,
            order_number: orderRef,
            escalation_id: esc.id,
            reason: reasonEnum,
            customer_email: emailParam,
            source: 'storefront',
          });
          eventBus.publish('escalation.created', {
            escalation_id: esc.id,
            title: esc.title,
            severity: esc.severity,
            type: esc.type,
          });
          return sendJson(res, 201, {
            success: true,
            returnRequest: createdReturn,
            escalationId: esc.id,
          });
        } catch (err) {
          return sendJson(res, err?.details?.httpStatus || 400, {
            error: err instanceof Error ? err.message : String(err),
          });
        }
      }

      const storefrontReceiptMatch = pathname.match(
        /^\/api\/storefront\/orders\/([^/]+)\/receipt$/,
      );
      if (method === 'GET' && storefrontReceiptMatch) {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        if (!commerce?.orders) {
          return sendJson(res, 503, { error: 'Commerce store unavailable.' });
        }
        const ref = decodeURIComponent(storefrontReceiptMatch[1]).trim();
        const emailParam = String(url.searchParams.get('email') || '')
          .trim()
          .toLowerCase();
        if (!ref || !emailParam) {
          return sendJson(res, 400, {
            error: 'Both order reference and email query are required.',
          });
        }
        let order = null;
        if (typeof commerce.orders.get === 'function') {
          order = await commerce.orders.get(ref).catch(() => null);
        }
        if (!order) {
          const allOrders = await safeCommerceList(() => commerce.orders.list());
          order = allOrders.find((o) => o?.orderNumber === ref || o?.id === ref) || null;
        }
        if (!order || !order.customerId) {
          return sendJson(res, 404, { error: 'Order not found.' });
        }
        const customer =
          typeof commerce.customers?.get === 'function'
            ? await commerce.customers.get(order.customerId).catch(() => null)
            : null;
        const ownerEmail = String(customer?.email || '')
          .trim()
          .toLowerCase();
        const bufA = Buffer.from(emailParam, 'utf8');
        const bufB = Buffer.from(ownerEmail, 'utf8');
        if (
          bufA.length === 0 ||
          bufA.length !== bufB.length ||
          !crypto.timingSafeEqual(bufA, bufB)
        ) {
          return sendJson(res, 404, { error: 'Order not found.' });
        }

        const receipt = {
          orderId: order.id,
          orderNumber: order.orderNumber || order.id,
          status: order.status || 'pending',
          currency: order.currency || sf.currency,
          totalAmount: String(order.totalAmountExact ?? order.totalAmount ?? '0.00'),
          items: Array.isArray(order.items)
            ? order.items.map((it) => ({
                sku: it.sku,
                name: it.name,
                quantity: it.quantity,
                unitPrice: String(it.unitPriceExact ?? it.unitPrice ?? '0.00'),
              }))
            : [],
          createdAt: order.createdAt || null,
        };
        const digest = computeOrderReceiptDigest(receipt);
        if (url.searchParams.get('format') === 'json') {
          return sendJson(res, 200, { receipt, receiptDigest: digest });
        }
        const { html, csp } = renderPrintableOrderReceiptHtml({
          storeName: sf.storeName || meta.serverName,
          accentColor: sf.accentColor,
          supportEmail: sf.supportEmail,
          receipt,
          digest,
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

      const storefrontOrderMatch = pathname.match(/^\/api\/storefront\/orders\/([^/]+)$/);
      if (method === 'GET' && storefrontOrderMatch) {
        if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return;
        const sf = store.getStorefrontConfig();
        if (!sf.enabled) {
          return sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
        }
        if (!commerce?.orders) {
          return sendJson(res, 503, { error: 'Commerce store unavailable.' });
        }
        const ref = decodeURIComponent(storefrontOrderMatch[1]).trim();
        const emailParam = String(url.searchParams.get('email') || '')
          .trim()
          .toLowerCase();
        if (!ref || !emailParam) {
          return sendJson(res, 400, {
            error: 'Both order reference and email query are required.',
          });
        }

        let order = null;
        if (typeof commerce.orders.get === 'function') {
          order = await commerce.orders.get(ref).catch(() => null);
        }
        if (!order) {
          const allOrders = await safeCommerceList(() => commerce.orders.list());
          order = allOrders.find((o) => o?.orderNumber === ref || o?.id === ref) || null;
        }
        if (!order || !order.customerId) {
          return sendJson(res, 404, { error: 'Order not found.' });
        }

        const customer =
          typeof commerce.customers?.get === 'function'
            ? await commerce.customers.get(order.customerId).catch(() => null)
            : null;
        const ownerEmail = String(customer?.email || '')
          .trim()
          .toLowerCase();
        const bufA = Buffer.from(emailParam, 'utf8');
        const bufB = Buffer.from(ownerEmail, 'utf8');
        if (
          bufA.length === 0 ||
          bufA.length !== bufB.length ||
          !crypto.timingSafeEqual(bufA, bufB)
        ) {
          return sendJson(res, 404, { error: 'Order not found.' });
        }

        const allShipments = await safeCommerceList(() => commerce.shipments?.list?.());
        const orderShipments = allShipments
          .filter((s) => s?.orderId === order.id)
          .map((s) => ({
            id: s.id,
            status: s.status || 'pending',
            carrier: s.carrier || null,
            trackingNumber: s.trackingNumber || null,
          }));

        return sendJson(res, 200, {
          order: {
            id: order.id,
            orderNumber: order.orderNumber || order.id,
            status: order.status || 'pending',
            currency: order.currency || sf.currency,
            totalAmount: String(order.totalAmountExact ?? order.totalAmount ?? '0.00'),
            trackingNumber: order.trackingNumber || orderShipments[0]?.trackingNumber || null,
            items: Array.isArray(order.items)
              ? order.items.map((it) => ({
                  sku: it.sku,
                  name: it.name,
                  quantity: it.quantity,
                  unitPrice: String(it.unitPriceExact ?? it.unitPrice ?? '0.00'),
                }))
              : [],
            shipments: orderShipments,
            createdAt: order.createdAt || null,
            updatedAt: order.updatedAt || null,
          },
        });
      }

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
      // Inbound Verified Webhooks (`/api/webhooks/:source`) + Admin CRUD
      // ------------------------------------------------------------------------
      const inboundWebhookMatch = pathname.match(/^\/api\/webhooks\/([^/]+)$/);
      if (method === 'POST' && inboundWebhookMatch) {
        const sourceName = decodeURIComponent(inboundWebhookMatch[1]).toLowerCase();
        const sourceCfg = store.getWebhookSource(sourceName);
        if (!sourceCfg || !sourceCfg.enabled) {
          return sendJson(res, 404, { error: `Unknown or disabled webhook source: ${sourceName}` });
        }
        const rawBuf = await readRawBody(req);
        const sigResult = verifyInboundWebhookSignature(rawBuf, req.headers, sourceCfg.secret);
        if (!sigResult.ok) {
          return sendJson(res, 401, {
            error:
              sigResult.reason === 'timestamp_expired'
                ? 'Webhook signature timestamp expired.'
                : 'Invalid webhook signature.',
            reason: sigResult.reason,
          });
        }
        let payload = {};
        try {
          payload = rawBuf.length > 0 ? JSON.parse(rawBuf.toString('utf8')) : {};
        } catch {
          return sendJson(res, 400, { error: 'Webhook body must be valid JSON.' });
        }
        const eventType = String(
          req.headers['x-stateset-event'] ||
            req.headers['x-shopify-topic'] ||
            payload?.type ||
            payload?.event ||
            'webhook',
        );
        const externalEventId = extractInboundWebhookEventId(req.headers, payload);
        const recorded = store.recordWebhookEvent({
          source: sourceName,
          eventType,
          externalEventId,
          verified: true,
          payload,
        });

        if (recorded.duplicate) {
          duplicateWebhooksCount += 1;
          return sendJson(res, 200, {
            success: true,
            duplicate: true,
            id: recorded.id,
            source: sourceName,
            event_type: recorded.event_type,
            external_event_id: recorded.external_event_id,
            reconciliation: recorded.reconciliation,
          });
        }

        let reconciliation = null;
        if (sourceCfg.reconcile) {
          reconciliation = await reconcileInboundWebhookEvent({
            source: sourceName,
            eventType,
            webhookEventId: recorded.id,
            payload,
            commerce,
            store,
            eventBus,
            allowApply,
          });
          store.updateWebhookEventReconciliation(recorded.id, reconciliation);
        }

        let triggeredLoopId = null;
        if (sourceCfg.autoTask) {
          const renderedTask = sourceCfg.autoTask
            .replace(/\{\{source\}\}/g, sourceName)
            .replace(/\{\{event_type\}\}/g, eventType)
            .replace(/\{\{event_id\}\}/g, recorded.id);
          const createdLoop = store.createLoop({
            task: renderedTask,
            idempotencyKey: `webhook:${recorded.id}`,
          });
          if (!createdLoop.conflict && createdLoop.loop?.loop_id) {
            triggeredLoopId = createdLoop.loop.loop_id;
            eventBus.publish(
              'loop.started',
              {
                loop_id: triggeredLoopId,
                task: renderedTask,
                source: `webhook:${sourceName}`,
                webhook_event_id: recorded.id,
              },
              { sessionId: triggeredLoopId },
            );
            loopRunner.dispatchLoop(triggeredLoopId);
          }
        }

        eventBus.publish(`commerce.webhook.${sourceName}`, {
          webhook_event_id: recorded.id,
          external_event_id: recorded.external_event_id,
          source: sourceName,
          event_type: eventType,
          triggered_loop_id: triggeredLoopId,
          reconciliation,
        });
        return sendJson(res, 200, {
          success: true,
          duplicate: false,
          id: recorded.id,
          source: sourceName,
          event_type: eventType,
          external_event_id: recorded.external_event_id,
          triggered_loop_id: triggeredLoopId,
          reconciliation,
        });
      }

      if (pathname === '/api/server/webhooks') {
        if (method === 'GET') {
          const auth = requireAuth(req, res, 'operator');
          if (!auth) return;
          return sendJson(res, 200, {
            sources: store.listWebhookSources(),
            recentEvents: store.listWebhookEvents({ limit: 25 }),
          });
        }
        if (method === 'POST') {
          const auth = requireAuth(req, res, 'admin');
          if (!auth) return;
          const body = await readJsonBody(req);
          if (!body.source) return sendJson(res, 400, { error: 'source is required' });
          const created = store.upsertWebhookSource({
            source: body.source,
            secret: body.secret || null,
            description: body.description || null,
            autoTask:
              typeof body.autoTask === 'string'
                ? body.autoTask
                : typeof body.auto_task === 'string'
                  ? body.auto_task
                  : null,
            reconcile: body.reconcile !== undefined ? Boolean(body.reconcile) : null,
            enabled: body.enabled !== false,
          });
          return sendJson(res, 201, { success: true, webhook: created });
        }
      }

      const webhookDeleteMatch = pathname.match(/^\/api\/server\/webhooks\/([^/]+)$/);
      if (method === 'DELETE' && webhookDeleteMatch) {
        const auth = requireAuth(req, res, 'admin');
        if (!auth) return;
        const src = decodeURIComponent(webhookDeleteMatch[1]);
        if (!store.deleteWebhookSource(src)) {
          return sendJson(res, 404, { error: 'Webhook source not found.' });
        }
        return sendJson(res, 200, { success: true, source: src });
      }

      if (pathname === '/api/server/outbound-webhooks') {
        if (method === 'GET') {
          const auth = requireAuth(req, res, 'operator');
          if (!auth) return;
          return sendJson(res, 200, {
            webhooks: store.listOutboundWebhooks(),
            recentDeliveries: store.listOutboundDeliveries({ limit: 50 }),
          });
        }
        if (method === 'POST') {
          const auth = requireAuth(req, res, 'admin');
          if (!auth) return;
          const body = await readJsonBody(req);
          const validated = validateOutboundWebhookUrl(body.url);
          if (!validated.ok) {
            return sendJson(res, 400, { error: validated.error });
          }
          const events = Array.isArray(body.events)
            ? body.events.map((e) => String(e).trim()).filter(Boolean)
            : typeof body.events === 'string'
              ? body.events
                  .split(',')
                  .map((e) => e.trim())
                  .filter(Boolean)
              : ['commerce.*', 'escalation.*'];
          const created = store.createOutboundWebhook({
            name: body.name || new URL(validated.url).hostname,
            url: validated.url,
            secret: typeof body.secret === 'string' ? body.secret : null,
            events: events.length > 0 ? events : ['*'],
            enabled: body.enabled !== false,
          });
          return sendJson(res, 201, { success: true, webhook: created });
        }
      }

      const outboundTestMatch = pathname.match(/^\/api\/server\/outbound-webhooks\/([^/]+)\/test$/);
      if (method === 'POST' && outboundTestMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const id = decodeURIComponent(outboundTestMatch[1]);
        const target = store.getOutboundWebhook(id);
        if (!target) return sendJson(res, 404, { error: 'Outbound webhook not found.' });
        const delivery = await outboundWebhooks.deliverToTarget(target, {
          type: 'server.webhook.test',
          seq: store.getLastEventSeq(),
          timestamp: new Date().toISOString(),
          payload: {
            webhook_id: target.id,
            triggered_by: auth.principal.name,
          },
        });
        return sendJson(res, 200, { success: delivery.ok, delivery });
      }

      const outboundReplayMatch = pathname.match(
        /^\/api\/server\/outbound-webhooks\/deliveries\/([^/]+)\/replay$/,
      );
      if (method === 'POST' && outboundReplayMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const deliveryId = decodeURIComponent(outboundReplayMatch[1]);
        const replayed = await outboundWebhooks.replayDelivery(deliveryId);
        if (replayed.notFound) {
          return sendJson(res, 404, { error: replayed.error });
        }
        return sendJson(res, 200, { success: replayed.delivery.ok, delivery: replayed.delivery });
      }

      const outboundDeleteMatch = pathname.match(/^\/api\/server\/outbound-webhooks\/([^/]+)$/);
      if (method === 'DELETE' && outboundDeleteMatch) {
        const auth = requireAuth(req, res, 'admin');
        if (!auth) return;
        const id = decodeURIComponent(outboundDeleteMatch[1]);
        const deleted = store.deleteOutboundWebhook(id);
        return sendJson(res, deleted ? 200 : 404, { success: deleted, id });
      }

      // ------------------------------------------------------------------------
      // Rex-style Server Control Plane (`/api/server/*`) & Live Events (`/api/events`)
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/api/events') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const lastEventHeader = req.headers['last-event-id'];
        const afterSeq = parseIntParam(
          Array.isArray(lastEventHeader)
            ? lastEventHeader[0]
            : lastEventHeader || url.searchParams.get('after'),
          0,
          { min: 0, max: Number.MAX_SAFE_INTEGER },
        );
        const sessionId = url.searchParams.get('session') || null;
        const typesParam = url.searchParams.get('types');
        const types = typesParam ? typesParam.split(',').filter(Boolean) : null;
        const clientId = `cli_${crypto.randomBytes(6).toString('hex')}`;

        eventBus.publish('client.connected', {
          client_id: clientId,
          principal_id: auth.principal.id,
          principal_name: auth.principal.name,
        });
        req.on('close', () => {
          eventBus.publish('client.disconnected', {
            client_id: clientId,
            principal_id: auth.principal.id,
          });
        });

        eventBus.attachSseClient(req, res, {
          clientId,
          principalId: auth.principal.id,
          sessionId,
          types,
          afterSeq,
        });
        return;
      }

      if (method === 'GET' && pathname === '/api/server/events') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const sessionId = url.searchParams.get('session') || null;
        const typesParam = url.searchParams.get('types');
        const types = typesParam ? typesParam.split(',').filter(Boolean) : null;
        return sendJson(res, 200, {
          events: store.listRecentEvents({ limit, sessionId, types }),
          lastSeq: store.getLastEventSeq(),
        });
      }

      if (method === 'GET' && pathname === '/api/server/audit') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const entries = store.listRecentEvents({
          limit,
          types: [
            'commerce',
            'client',
            'escalation',
            'server.backup',
            'server.policy',
            'server.playbook',
            'server.storefront',
          ],
        });
        return sendJson(res, 200, {
          entries,
          lastSeq: store.getLastEventSeq(),
        });
      }

      const storefrontMediaMatch = pathname.match(/^\/api\/server\/storefront\/media\/([^/]+)$/);
      if (method === 'PUT' && storefrontMediaMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const sku = decodeURIComponent(storefrontMediaMatch[1]).trim();
        const body = await readJsonBody(req);
        try {
          const media = store.setProductMedia(sku, {
            imageUrl: body.imageUrl ?? body.image_url ?? null,
            altText: body.altText ?? body.alt_text ?? null,
          });
          eventBus.publish('server.storefront.media_updated', {
            sku,
            has_image: Boolean(media),
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, media });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'DELETE' && storefrontMediaMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const sku = decodeURIComponent(storefrontMediaMatch[1]).trim();
        store.setProductMedia(sku, { imageUrl: null });
        return sendJson(res, 200, { success: true, sku, deleted: true });
      }

      // Autonomous Ops Playbooks (`/api/server/playbooks`)
      if (method === 'GET' && pathname === '/api/server/storefront') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const sf = store.getStorefrontConfig();
        return sendJson(res, 200, {
          storefront: {
            ...sf,
            storeName: sf.storeName || meta.serverName,
          },
          allowApply,
        });
      }

      if (method === 'PUT' && pathname === '/api/server/storefront') {
        const auth = requireAuth(req, res, 'admin');
        if (!auth) return;
        const body = await readJsonBody(req);
        try {
          const updated = store.updateStorefrontConfig(body, auth.principal.name);
          eventBus.publish('server.storefront.updated', {
            actor: auth.principal.name,
            currency: updated.currency,
            locale: updated.locale,
            enabled: updated.enabled,
            checkout_enabled: updated.checkoutEnabled,
            tax_rate_bps: updated.taxRateBps,
          });
          return sendJson(res, 200, {
            success: true,
            storefront: {
              ...updated,
              storeName: updated.storeName || meta.serverName,
            },
          });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      // Autonomous Ops Playbooks (`/api/server/playbooks`)
      if (method === 'GET' && pathname === '/api/server/playbooks') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        return sendJson(res, 200, {
          playbooks: listPlaybooksWithState(store),
        });
      }

      const playbookActionMatch = pathname.match(
        /^\/api\/server\/playbooks\/([^/]+)\/(enable|disable|run)$/,
      );
      if (method === 'POST' && playbookActionMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const playbookId = decodeURIComponent(playbookActionMatch[1]).toLowerCase();
        const action = playbookActionMatch[2];
        const pb = getPlaybookById(playbookId);
        if (!pb) {
          return sendJson(res, 404, { error: `Unknown playbook: ${playbookId}` });
        }
        const body = await readJsonBody(req);
        try {
          if (action === 'enable') {
            const updated = enablePlaybook(store, playbookId, {
              intervalMinutes: body.intervalMinutes ?? body.interval_minutes ?? null,
            });
            eventBus.publish('server.playbook.enabled', {
              playbook_id: updated.id,
              schedule_id: updated.scheduleId,
              interval_minutes: updated.intervalMinutes,
              actor: auth.principal.name,
            });
            return sendJson(res, 200, { success: true, playbook: updated });
          }
          if (action === 'disable') {
            const updated = disablePlaybook(store, playbookId);
            eventBus.publish('server.playbook.disabled', {
              playbook_id: updated.id,
              schedule_id: updated.scheduleId,
              actor: auth.principal.name,
            });
            return sendJson(res, 200, { success: true, playbook: updated });
          }
          // action === 'run'
          const createdLoop = store.createLoop({
            task: pb.task,
          });
          const loopId = createdLoop.loop?.loop_id || null;
          if (loopId) {
            eventBus.publish(
              'loop.started',
              {
                loop_id: loopId,
                task: pb.task,
                source: `playbook:${pb.id}`,
                actor: auth.principal.name,
              },
              { sessionId: loopId },
            );
            eventBus.publish('server.playbook.triggered', {
              playbook_id: pb.id,
              loop_id: loopId,
              actor: auth.principal.name,
            });
            loopRunner.dispatchLoop(loopId);
          }
          return sendJson(res, 200, {
            success: true,
            playbookId: pb.id,
            loopId,
          });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/server/metrics') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        return sendJson(res, 200, await collectServerMetrics());
      }

      if (method === 'GET' && pathname === '/metrics') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const text = formatPrometheusMetrics(await collectServerMetrics());
        res.writeHead(200, {
          'Content-Type': 'text/plain; version=0.0.4; charset=utf-8',
          'Cache-Control': 'no-store',
          ...SECURITY_HEADERS,
        });
        res.end(text);
        return;
      }

      if (method === 'GET' && pathname === '/api/server/doctor') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const checks = [];

        const stateCheck = store.checkIntegrity();
        checks.push({
          id: 'state_db',
          label: 'Server State SQLite',
          status: stateCheck.ok ? 'pass' : 'fail',
          detail: stateCheck.detail,
        });

        if (commerce) {
          const [orders, skus, pendingRets] = await Promise.all([
            safeCommerceList(() => commerce.orders.list()),
            safeCommerceList(() => commerce.inventory.list()),
            safeCommerceList(() => commerce.returns.listPending()),
          ]);
          checks.push({
            id: 'commerce_store',
            label: 'Embedded Commerce Store',
            status: 'pass',
            detail: `${orders.length} orders, ${skus.length} SKUs, ${pendingRets.length} pending returns`,
          });
        } else {
          checks.push({
            id: 'commerce_store',
            label: 'Embedded Commerce Store',
            status: 'fail',
            detail: 'Commerce engine unavailable',
          });
        }

        checks.push({
          id: 'write_governance',
          label: 'Write & Kernel Governance',
          status: !allowApply || kernel ? 'pass' : 'warn',
          detail: !allowApply
            ? 'Preview / read-only mode (--apply disabled)'
            : kernel
              ? `Strict kernel policy v${kernel.policy?.version || '1'} (${kernel.principal?.id || 'principal'})`
              : 'Write mode enabled without strict kernel policy',
        });

        checks.push({
          id: 'mcp_endpoint',
          label: 'MCP Streamable HTTP (/mcp)',
          status: mcpNodeHandler ? 'pass' : 'warn',
          detail: mcpNodeHandler ? `Ready (profile: ${toolProfile})` : 'Disabled (--no-mcp)',
        });

        const activePrincipals = store.listPrincipals();
        const liveStreams = eventBus.listConnectedClients();
        checks.push({
          id: 'paired_clients',
          label: 'Paired Devices & Streams',
          status: activePrincipals.length > 0 ? 'pass' : 'warn',
          detail: `${activePrincipals.length} paired principal(s), ${liveStreams.length} live stream(s)`,
        });

        const webhookSources = store.listWebhookSources();
        checks.push({
          id: 'webhooks',
          label: 'Inbound Webhooks',
          status: 'pass',
          detail: `${webhookSources.length} HMAC-verified source(s) configured`,
        });

        const backups = listHotBackups();
        const autoLabel =
          backupIntervalMs > 0
            ? `, auto every ${Math.round((backupIntervalMs / 3600_000) * 10) / 10}h`
            : '';
        const retainLabel = backupRetainCount > 0 ? `, retain ${backupRetainCount}` : '';
        checks.push({
          id: 'backups',
          label: 'Hot SQLite Backups',
          status: backups.length > 0 ? 'pass' : 'warn',
          detail:
            backups.length > 0
              ? `${backups.length} backup(s), latest ${backups[0].id}${autoLabel}${retainLabel}`
              : `No hot backup taken yet — run \`stateset-server backup\`${autoLabel}${retainLabel}`,
        });

        const policy = store.getOperatorPolicy();
        const capLabels = [
          policy.maxSingleRefundAmount ? `refund<=${policy.maxSingleRefundAmount}` : null,
          policy.maxStoreCreditAmount ? `credit<=${policy.maxStoreCreditAmount}` : null,
          policy.maxGiftCardAmount ? `giftCard<=${policy.maxGiftCardAmount}` : null,
        ].filter(Boolean);
        checks.push({
          id: 'operator_policy',
          label: 'Operator Policy & Guardrails',
          status: policy.maintenanceMode ? 'warn' : 'pass',
          detail: policy.maintenanceMode
            ? `Maintenance mode ACTIVE (commerce writes paused)${capLabels.length > 0 ? ` · caps: ${capLabels.join(', ')}` : ''}`
            : capLabels.length > 0
              ? `Normal operation (caps: ${capLabels.join(', ')})`
              : 'Normal operation (no spend caps configured)',
        });

        const pushStatus = pushDispatcher.getStatus();
        checks.push({
          id: 'push_relay',
          label: 'Mobile Push Relay',
          status: pushStatus.configError
            ? 'warn'
            : pushStatus.configured
              ? pushStatus.stats.lastError
                ? 'warn'
                : 'pass'
              : 'pass',
          detail: pushStatus.configError
            ? `Relay URL rejected: ${pushStatus.configError}`
            : pushStatus.configured
              ? `${pushStatus.registeredTokens} token(s), ${pushStatus.stats.sent} sent, ${pushStatus.stats.failed} failed`
              : `Not configured (${pushStatus.registeredTokens} token(s) registered)`,
        });

        const ok = checks.every((c) => c.status !== 'fail');
        return sendJson(res, 200, {
          ok,
          serverId: meta.serverId,
          serverName: meta.serverName,
          version: CLI_VERSION,
          observedAt: new Date().toISOString(),
          checks,
        });
      }

      if (pathname === '/api/server/policy') {
        if (method === 'GET') {
          const auth = requireAuth(req, res, 'viewer');
          if (!auth) return;
          return sendJson(res, 200, {
            policy: store.getOperatorPolicy(),
            allowApply,
          });
        }
        if (method === 'PUT') {
          const auth = requireAuth(req, res, 'admin');
          if (!auth) return;
          const body = await readJsonBody(req);
          const patch = {};
          if (body.maintenanceMode !== undefined) {
            if (typeof body.maintenanceMode !== 'boolean') {
              return sendJson(res, 400, { error: 'maintenanceMode must be a boolean.' });
            }
            patch.maintenanceMode = body.maintenanceMode;
          }
          if (body.maxSingleRefundAmount !== undefined) {
            patch.maxSingleRefundAmount = body.maxSingleRefundAmount;
          }
          if (body.maxStoreCreditAmount !== undefined) {
            patch.maxStoreCreditAmount = body.maxStoreCreditAmount;
          }
          if (body.maxGiftCardAmount !== undefined) {
            patch.maxGiftCardAmount = body.maxGiftCardAmount;
          }
          try {
            const policy = store.updateOperatorPolicy(
              patch,
              auth.principal.name || auth.principal.id,
            );
            eventBus.publish('server.policy.updated', {
              maintenance_mode: policy.maintenanceMode,
              max_single_refund_amount: policy.maxSingleRefundAmount,
              max_store_credit_amount: policy.maxStoreCreditAmount,
              max_gift_card_amount: policy.maxGiftCardAmount,
              actor: auth.principal.name || auth.principal.id,
            });
            return sendJson(res, 200, { success: true, policy });
          } catch (err) {
            return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
          }
        }
      }

      if (method === 'GET' && pathname === '/api/server/push') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        return sendJson(res, 200, pushDispatcher.getStatus());
      }

      if (method === 'POST' && pathname === '/api/server/push/test') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const body = await readJsonBody(req);
        const result = await pushDispatcher.sendTestPush({
          actor: auth.principal.name || auth.principal.id,
          title: typeof body.title === 'string' && body.title.trim() ? body.title.trim() : null,
          body: typeof body.body === 'string' && body.body.trim() ? body.body.trim() : null,
        });
        return sendJson(res, result.ok ? 200 : 400, {
          success: result.ok,
          ...result,
        });
      }

      if (method === 'GET' && pathname === '/api/server/backups') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        return sendJson(res, 200, { backups: listHotBackups() });
      }

      if (method === 'POST' && pathname === '/api/server/backup') {
        const auth = requireAuth(req, res, 'admin');
        if (!auth) return;
        const backup = createHotBackup(auth.principal.name || auth.principal.id);
        eventBus.publish('server.backup.created', {
          backup_id: backup.id,
          total_bytes: backup.totalBytes,
          actor: auth.principal.name || auth.principal.id,
        });
        return sendJson(res, 201, {
          success: true,
          backup: {
            id: backup.id,
            createdAt: backup.createdAt,
            createdBy: backup.createdBy,
            totalBytes: backup.totalBytes,
            files: backup.files,
          },
        });
      }

      if (method === 'GET' && pathname === '/api/server/clients') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        return sendJson(res, 200, {
          principals: store.listPrincipals({ includeRevoked: url.searchParams.get('all') === '1' }),
          liveStreams: eventBus.listConnectedClients(),
        });
      }

      if (method === 'POST' && pathname === '/api/server/pairings') {
        const auth = requireAuth(req, res, 'admin');
        if (!auth) return;
        const body = await readJsonBody(req);
        const pairing = store.createPairingCode({
          label: body.label || 'iPhone Console',
          role: normalizeRole(body.role, 'admin'),
          scopes: Array.isArray(body.scopes) ? body.scopes : [],
          ttlSeconds: body.ttlSeconds || body.ttl_seconds || 600,
        });
        const advertisedUrl = body.serverUrl || publicUrl || `http://${host}:${port}`;
        const deepLink = buildPairingDeepLink({
          serverUrl: advertisedUrl,
          code: pairing.code,
          serverName: meta.serverName,
          serverId: meta.serverId,
        });
        return sendJson(res, 201, {
          ...pairing,
          serverUrl: advertisedUrl,
          deepLink,
        });
      }

      if (method === 'POST' && pathname === '/api/server/agent-tokens') {
        const auth = requireAuth(req, res, 'admin');
        if (!auth) return;
        const body = await readJsonBody(req);
        const rawRole = normalizeRole(body.role, 'agent');
        const safeRole = rawRole === 'operator' ? 'operator' : 'agent';
        const agentName =
          typeof body.name === 'string' && body.name.trim()
            ? body.name.trim().slice(0, 80)
            : 'MCP Agent';
        const created = store.createPrincipal({
          name: agentName,
          role: safeRole,
          clientType: 'mcp',
          deviceLabel: agentName,
          scopes: Array.isArray(body.scopes) ? body.scopes : ['mcp'],
        });
        const baseServerUrl = String(
          body.serverUrl || publicUrl || `http://${host}:${port}`,
        ).replace(/\/+$/, '');
        const mcpUrl = `${baseServerUrl}/mcp`;
        const serverKey = `stateset-${meta.serverSlug || 'icommerce'}`;
        const mcpConfig = {
          mcpServers: {
            [serverKey]: {
              url: mcpUrl,
              headers: {
                Authorization: `Bearer ${created.token}`,
              },
            },
          },
        };
        eventBus.publish('client.created', {
          principal_id: created.principal.id,
          principal_name: created.principal.name,
          role: safeRole,
          client_type: 'mcp',
          created_by: auth.principal.id,
        });
        return sendJson(res, 201, {
          success: true,
          principal: created.principal,
          token: created.token,
          mcpUrl,
          mcpConfig,
        });
      }

      const rotateClientMatch = pathname.match(/^\/api\/server\/clients\/([^/]+)\/rotate$/);
      if (method === 'POST' && rotateClientMatch) {
        const auth = requireAuth(req, res, 'admin');
        if (!auth) return;
        const targetId = decodeURIComponent(rotateClientMatch[1]);
        const rotated = store.rotatePrincipalToken(targetId);
        if (!rotated) {
          return sendJson(res, 404, { error: 'Client principal not found or already revoked.' });
        }
        eventBus.publish('client.rotated', {
          principal_id: targetId,
          principal_name: rotated.principal?.name || null,
          rotated_by: auth.principal.name || auth.principal.id,
        });
        return sendJson(res, 200, {
          success: true,
          principal: rotated.principal,
          token: rotated.token,
        });
      }

      const revokeMatch = pathname.match(/^\/api\/server\/clients\/([^/]+)$/);
      if (method === 'DELETE' && revokeMatch) {
        const auth = requireAuth(req, res, 'admin');
        if (!auth) return;
        const targetId = decodeURIComponent(revokeMatch[1]);
        const revoked = store.revokePrincipal(targetId);
        if (!revoked) {
          return sendJson(res, 404, { error: 'Client principal not found or already revoked.' });
        }
        eventBus.publish('client.revoked', {
          principal_id: targetId,
          revoked_by: auth.principal.id,
        });
        return sendJson(res, 200, { success: true, id: targetId });
      }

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
      // Direct Commerce Store Inspection (`/api/commerce/*`)
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/api/commerce/summary') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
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
        ] = await Promise.all([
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
        ]);
        const activePromotions = promotions.filter(
          (p) => String(p?.status || '').toLowerCase() === 'active',
        ).length;
        const policy = store.getOperatorPolicy();
        return sendJson(res, 200, {
          serverId: meta.serverId,
          serverName: meta.serverName,
          allowApply,
          kernelEnabled: Boolean(kernel),
          maintenanceMode: Boolean(policy.maintenanceMode),
          webhookSources: store.listWebhookSources().length,
          counts: {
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
          observedAt: new Date().toISOString(),
        });
      }

      if (method === 'GET' && pathname === '/api/commerce/orders') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const orders = await safeCommerceList(() => commerce.orders.list());
        return sendJson(res, 200, {
          orders: orders.slice(0, limit),
          total: orders.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/orders') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const customerId = typeof body.customerId === 'string' ? body.customerId.trim() : '';
        const rawItems = Array.isArray(body.items) ? body.items : [];
        if (!customerId || rawItems.length === 0) {
          return sendJson(res, 400, { error: 'customerId and at least one item are required.' });
        }
        const normalizedItems = [];
        for (const item of rawItems) {
          const sku = typeof item?.sku === 'string' ? item.sku.trim() : '';
          const name = typeof item?.name === 'string' && item.name.trim() ? item.name.trim() : sku;
          const quantity = Math.floor(Number(item?.quantity));
          const priceStr = String(item?.unitPrice ?? '').trim();
          if (
            !sku ||
            !Number.isFinite(quantity) ||
            quantity < 1 ||
            !/^\d+(?:\.\d{1,4})?$/.test(priceStr)
          ) {
            return sendJson(res, 400, {
              error:
                'Each item requires sku, quantity >= 1, and a decimal unitPrice (e.g. "29.99").',
            });
          }
          normalizedItems.push({ sku, name, quantity, unitPrice: priceStr });
        }
        const currency =
          typeof body.currency === 'string' && body.currency.trim()
            ? body.currency.trim().toUpperCase()
            : 'USD';
        try {
          const order =
            typeof commerce.orders.createExact === 'function'
              ? await commerce.orders.createExact({ customerId, items: normalizedItems, currency })
              : await commerce.orders.create({
                  customerId,
                  items: normalizedItems.map((it) => ({ ...it, unitPrice: Number(it.unitPrice) })),
                  currency,
                });
          eventBus.publish('commerce.order.created', {
            order_id: order.id,
            order_number: order.orderNumber || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, order });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const orderDetailMatch = pathname.match(/^\/api\/commerce\/orders\/([^/]+)$/);
      if (method === 'GET' && orderDetailMatch) {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const orderId = decodeURIComponent(orderDetailMatch[1]);
        const order = await commerce.orders.get(orderId).catch(() => null);
        if (!order) return sendJson(res, 404, { error: 'Order not found' });
        const [customer, returns] = await Promise.all([
          order.customerId ? commerce.customers.get(order.customerId).catch(() => null) : null,
          safeCommerceList(() => commerce.returns.listForOrder(orderId)),
        ]);
        return sendJson(res, 200, { order, customer, returns, allowApply });
      }

      if (method === 'GET' && pathname === '/api/commerce/returns') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const [allReturns, pendingReturns] = await Promise.all([
          safeCommerceList(() => commerce.returns.list()),
          safeCommerceList(() => commerce.returns.listPending()),
        ]);
        return sendJson(res, 200, {
          returns: allReturns.slice(0, limit),
          pending: pendingReturns.slice(0, limit),
          total: allReturns.length,
          allowApply,
        });
      }

      const returnApproveMatch = pathname.match(/^\/api\/commerce\/returns\/([^/]+)\/approve$/);
      if (method === 'POST' && returnApproveMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const returnId = decodeURIComponent(returnApproveMatch[1]);
        try {
          const ret = await commerce.returns.approve(returnId);
          eventBus.publish('commerce.return.approved', {
            return_id: returnId,
            order_id: ret?.orderId || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, return: ret });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const returnRejectMatch = pathname.match(/^\/api\/commerce\/returns\/([^/]+)\/reject$/);
      if (method === 'POST' && returnRejectMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const returnId = decodeURIComponent(returnRejectMatch[1]);
        const body = await readJsonBody(req);
        const reason =
          typeof body.reason === 'string' && body.reason.trim()
            ? body.reason.trim()
            : 'Rejected via iCommerce Server';
        try {
          const ret = await commerce.returns.reject(returnId, reason);
          eventBus.publish('commerce.return.rejected', {
            return_id: returnId,
            order_id: ret?.orderId || null,
            reason,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, return: ret });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const returnCompleteMatch = pathname.match(/^\/api\/commerce\/returns\/([^/]+)\/complete$/);
      if (method === 'POST' && returnCompleteMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const returnId = decodeURIComponent(returnCompleteMatch[1]);
        const body = await readJsonBody(req);
        const validDispositions = new Set(['restock', 'damaged', 'discard', 'refurbish']);
        const disposition = validDispositions.has(String(body.disposition || '').toLowerCase())
          ? String(body.disposition).toLowerCase()
          : 'restock';
        const trackingNumber =
          typeof body.trackingNumber === 'string' && body.trackingNumber.trim()
            ? body.trackingNumber.trim()
            : `RET-${returnId.slice(0, 8).toUpperCase()}`;
        try {
          let current = await commerce.returns.get(returnId);
          if (!current) {
            return sendJson(res, 404, { error: 'Return not found.' });
          }
          if (current.status === 'approved') {
            current = await commerce.returns.addTracking(returnId, trackingNumber);
          }
          if (current.status === 'in_transit') {
            current = await commerce.returns.markReceived(returnId);
          }
          if (current.status === 'received' && Array.isArray(current.items)) {
            for (const item of current.items) {
              if (item?.id) {
                await commerce.returns.setItemDisposition(returnId, item.id, { disposition });
              }
            }
          }
          const completed = await commerce.returns.complete(returnId);
          eventBus.publish('commerce.return.completed', {
            return_id: returnId,
            order_id: completed?.orderId || null,
            disposition,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, return: completed });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/inventory') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const [items, reorderNeeded] = await Promise.all([
          safeCommerceList(() => commerce.inventory.list()),
          safeCommerceList(() => commerce.inventory.getReorderNeeded()),
        ]);
        const reorderSkuSet = new Set(
          reorderNeeded.map((r) => String(r?.sku || '').toUpperCase()).filter(Boolean),
        );
        const sliced = items.slice(0, limit);
        const enriched = await Promise.all(
          sliced.map(async (item) => {
            let stock = null;
            if (item?.sku && typeof commerce.inventory.getStock === 'function') {
              try {
                stock = await commerce.inventory.getStock(item.sku);
              } catch {
                stock = null;
              }
            }
            return {
              ...item,
              totalOnHand: stock?.totalOnHand ?? null,
              totalAllocated: stock?.totalAllocated ?? null,
              totalAvailable: stock?.totalAvailable ?? null,
              needsReorder: reorderSkuSet.has(String(item?.sku || '').toUpperCase()),
            };
          }),
        );
        return sendJson(res, 200, {
          items: enriched,
          reorderNeeded: reorderNeeded.slice(0, limit),
          total: items.length,
          allowApply,
        });
      }

      if (method === 'GET' && pathname === '/api/commerce/customers') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const customers = await safeCommerceList(() => commerce.customers.list());
        return sendJson(res, 200, {
          customers: customers.slice(0, limit),
          total: customers.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/customers') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const email = typeof body.email === 'string' ? body.email.trim() : '';
        const firstName = typeof body.firstName === 'string' ? body.firstName.trim() : '';
        const lastName = typeof body.lastName === 'string' ? body.lastName.trim() : '';
        if (!email || !firstName || !lastName) {
          return sendJson(res, 400, { error: 'email, firstName, and lastName are required.' });
        }
        try {
          const customer = await commerce.customers.create({
            email,
            firstName,
            lastName,
            ...(typeof body.phone === 'string' && body.phone.trim()
              ? { phone: body.phone.trim() }
              : {}),
          });
          eventBus.publish('commerce.customer.created', {
            customer_id: customer.id,
            email: customer.email,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, customer });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/products') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const products = await safeCommerceList(() => commerce.products.list());
        return sendJson(res, 200, {
          products: products.slice(0, limit),
          total: products.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/products') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const name = typeof body.name === 'string' ? body.name.trim() : '';
        const sku = typeof body.sku === 'string' ? body.sku.trim() : '';
        const priceStr = String(body.price ?? '').trim();
        if (!name || !sku || !/^\d+(?:\.\d{1,4})?$/.test(priceStr)) {
          return sendJson(res, 400, {
            error: 'name, sku, and a non-negative decimal price (e.g. "29.99") are required.',
          });
        }
        const price = Number(priceStr);
        const initialQuantity = Number.isFinite(Number(body.initialQuantity))
          ? Math.max(0, Math.floor(Number(body.initialQuantity)))
          : 0;
        const shouldActivate = body.activate !== false;
        try {
          let product = await commerce.products.create({
            name,
            ...(typeof body.description === 'string' && body.description.trim()
              ? { description: body.description.trim() }
              : {}),
            variants: [{ sku, name, price }],
          });
          if (shouldActivate && typeof commerce.products.activate === 'function') {
            product = await commerce.products.activate(product.id);
          }
          let inventoryItem = null;
          if (typeof commerce.inventory?.createItem === 'function') {
            inventoryItem = await commerce.inventory
              .createItem({ sku, name, initialQuantity })
              .catch(() => null);
          }
          let media = null;
          if (typeof body.imageUrl === 'string' && body.imageUrl.trim()) {
            media = store.setProductMedia(sku, {
              imageUrl: body.imageUrl.trim(),
              altText: typeof body.imageAlt === 'string' ? body.imageAlt.trim() : name,
            });
          }
          eventBus.publish('commerce.product.created', {
            product_id: product.id,
            sku,
            name: product.name,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, product, inventoryItem, media });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'POST' && pathname === '/api/commerce/import/csv') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const body = await readJsonBody(req, MAX_CSV_BYTES + 65536);
        const entity = String(body.entity || 'products')
          .trim()
          .toLowerCase();
        const csv = typeof body.csv === 'string' ? body.csv : '';
        const format = typeof body.format === 'string' ? body.format.trim().toLowerCase() : 'auto';
        const onConflict =
          typeof body.onConflict === 'string'
            ? body.onConflict.trim().toLowerCase()
            : typeof body.on_conflict === 'string'
              ? body.on_conflict.trim().toLowerCase()
              : 'skip';
        const apply = Boolean(body.apply);

        if (apply && !checkCommerceWriteGuards(res)) return;

        try {
          const result = await importCsvIntoCommerce(commerce, {
            entity: /** @type {'products' | 'customers'} */ (entity),
            csv,
            format: /** @type {'auto' | 'shopify' | 'generic'} */ (format),
            apply,
            onConflict: /** @type {'skip' | 'update'} */ (onConflict),
            onProductMedia: (sku, media) => store.setProductMedia(sku, media),
          });
          if (apply) {
            eventBus.publish('commerce.import.completed', {
              entity: result.entity,
              format: result.format,
              created: result.summary.created ?? 0,
              updated: result.summary.updated ?? 0,
              skipped: result.summary.skipped ?? 0,
              errors: result.summary.errors ?? 0,
              actor: auth.principal.name,
            });
          }
          return sendJson(res, apply ? 201 : 200, { success: true, ...result });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/export') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const exportType = String(url.searchParams.get('type') || 'orders').toLowerCase();
        let csv = '';
        if (exportType === 'orders') {
          const orders = await safeCommerceList(() => commerce.orders.list());
          csv = toFormulaSafeCsv(
            [
              'id',
              'orderNumber',
              'status',
              'currency',
              'totalAmount',
              'fulfillmentStatus',
              'createdAt',
            ],
            orders.map((o) => [
              o.id,
              o.orderNumber || '',
              o.status,
              o.currency || 'USD',
              o.totalAmountExact ?? o.totalAmount ?? '0',
              o.fulfillmentStatus || '',
              o.createdAt || '',
            ]),
          );
        } else if (exportType === 'inventory') {
          const items = await safeCommerceList(() => commerce.inventory.list());
          const rows = await Promise.all(
            items.map(async (it) => {
              const stock =
                it?.sku && typeof commerce.inventory.getStock === 'function'
                  ? await commerce.inventory.getStock(it.sku).catch(() => null)
                  : null;
              return [
                it.sku,
                it.name || '',
                stock?.totalOnHand ?? '',
                stock?.totalAllocated ?? '',
                stock?.totalAvailable ?? '',
                it.isActive ? 'active' : 'inactive',
              ];
            }),
          );
          csv = toFormulaSafeCsv(
            ['sku', 'name', 'onHand', 'allocated', 'available', 'status'],
            rows,
          );
        } else if (exportType === 'customers') {
          const customers = await safeCommerceList(() => commerce.customers.list());
          csv = toFormulaSafeCsv(
            ['id', 'email', 'firstName', 'lastName', 'status', 'createdAt'],
            customers.map((c) => [
              c.id,
              c.email || '',
              c.firstName || '',
              c.lastName || '',
              c.status || '',
              c.createdAt || '',
            ]),
          );
        } else if (exportType === 'returns') {
          const returns = await safeCommerceList(() => commerce.returns.list());
          csv = toFormulaSafeCsv(
            ['id', 'orderId', 'status', 'reason', 'refundAmount', 'createdAt'],
            returns.map((r) => [
              r.id,
              r.orderId || '',
              r.status || '',
              r.reason || '',
              r.refundAmount || '',
              r.createdAt || '',
            ]),
          );
        } else if (exportType === 'payments') {
          const payments = await safeCommerceList(() => commerce.payments?.list?.());
          csv = toFormulaSafeCsv(
            ['id', 'orderId', 'status', 'currency', 'amount', 'paymentMethod', 'createdAt'],
            payments.map((p) => [
              p.id,
              p.orderId || '',
              p.status || '',
              p.currency || 'USD',
              p.amountExact ?? p.amount ?? '0',
              p.paymentMethod || p.method || '',
              p.createdAt || '',
            ]),
          );
        } else if (exportType === 'shipments') {
          const shipments = await safeCommerceList(() => getShipmentsApi(commerce)?.list?.());
          csv = toFormulaSafeCsv(
            ['id', 'shipmentNumber', 'orderId', 'status', 'carrier', 'trackingNumber', 'createdAt'],
            shipments.map((s) => [
              s.id,
              s.shipmentNumber || '',
              s.orderId || '',
              s.status || '',
              s.carrier || '',
              s.trackingNumber || '',
              s.createdAt || '',
            ]),
          );
        } else if (exportType === 'carts') {
          const carts = await safeCommerceList(() => getCartsApi(commerce)?.list?.());
          csv = toFormulaSafeCsv(
            [
              'id',
              'cartNumber',
              'status',
              'customerEmail',
              'currency',
              'grandTotal',
              'itemCount',
              'createdAt',
            ],
            carts.map((c) => [
              c.id,
              c.cartNumber || '',
              c.status || '',
              c.customerEmail || '',
              c.currency || 'USD',
              c.grandTotalExact ?? c.grandTotal ?? '0',
              c.itemCount ?? 0,
              c.createdAt || '',
            ]),
          );
        } else if (exportType === 'invoices') {
          const invoices = await safeCommerceList(() => getInvoicesApi(commerce)?.list?.());
          csv = toFormulaSafeCsv(
            [
              'id',
              'invoiceNumber',
              'customerId',
              'status',
              'currency',
              'total',
              'amountPaid',
              'balanceDue',
              'dueDate',
              'createdAt',
            ],
            invoices.map((inv) => [
              inv.id,
              inv.invoiceNumber || '',
              inv.customerId || '',
              inv.status || '',
              inv.currency || 'USD',
              inv.totalExact ?? inv.total ?? '0',
              inv.amountPaidExact ?? inv.amountPaid ?? '0',
              inv.balanceDue ?? '0',
              inv.dueDate || '',
              inv.createdAt || '',
            ]),
          );
        } else {
          return sendJson(res, 400, {
            error:
              'Invalid export type. Expected orders, inventory, customers, returns, payments, shipments, carts, or invoices.',
          });
        }
        res.writeHead(200, {
          ...SECURITY_HEADERS,
          'Content-Type': 'text/csv; charset=utf-8',
          'Content-Disposition': `attachment; filename="stateset-${exportType}.csv"`,
        });
        res.end(csv);
        return;
      }

      const productLifecycleMatch = pathname.match(
        /^\/api\/commerce\/products\/([^/]+)\/(activate|archive)$/,
      );
      if (method === 'POST' && productLifecycleMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const productId = decodeURIComponent(productLifecycleMatch[1]);
        const action = productLifecycleMatch[2];
        try {
          const product =
            action === 'activate'
              ? await commerce.products.activate(productId)
              : await commerce.products.archive(productId);
          eventBus.publish(`commerce.product.${action === 'activate' ? 'activated' : 'archived'}`, {
            product_id: productId,
            name: product?.name || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, product });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const orderShipMatch = pathname.match(/^\/api\/commerce\/orders\/([^/]+)\/ship$/);
      if (method === 'POST' && orderShipMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const orderId = decodeURIComponent(orderShipMatch[1]);
        const body = await readJsonBody(req);
        const trackingNumber =
          typeof body.trackingNumber === 'string' ? body.trackingNumber.trim() : undefined;
        try {
          const order = await commerce.orders.ship(orderId, trackingNumber);
          eventBus.publish('commerce.order.shipped', {
            order_id: orderId,
            tracking_number: trackingNumber || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, order });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const orderCancelMatch = pathname.match(/^\/api\/commerce\/orders\/([^/]+)\/cancel$/);
      if (method === 'POST' && orderCancelMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const orderId = decodeURIComponent(orderCancelMatch[1]);
        try {
          const order = await commerce.orders.cancel(orderId);
          eventBus.publish('commerce.order.cancelled', {
            order_id: orderId,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, order });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const invAdjustMatch = pathname.match(/^\/api\/commerce\/inventory\/([^/]+)\/adjust$/);
      if (method === 'POST' && invAdjustMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const sku = decodeURIComponent(invAdjustMatch[1]);
        const body = await readJsonBody(req);
        const delta = Number(body.delta ?? body.quantity);
        if (!Number.isFinite(delta) || delta === 0) {
          return sendJson(res, 400, { error: 'Non-zero numeric delta is required.' });
        }
        const reason =
          typeof body.reason === 'string' && body.reason.trim()
            ? body.reason.trim()
            : 'Manual adjustment via iCommerce Server';
        try {
          const result = await commerce.inventory.adjust(sku, delta, reason);
          eventBus.publish('commerce.inventory.adjusted', {
            sku,
            delta,
            reason,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, sku, delta, result });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      // ------------------------------------------------------------------------
      // Payments, Refunds & Operator-Configured Promotions
      // ------------------------------------------------------------------------
      if (method === 'GET' && pathname === '/api/commerce/payments') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const payments = await safeCommerceList(() => commerce.payments?.list?.());
        return sendJson(res, 200, {
          payments: payments.slice(0, limit),
          total: payments.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/payments') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const orderId = typeof body.orderId === 'string' ? body.orderId.trim() : '';
        const amountStr = String(body.amount ?? '').trim();
        if (!orderId || !/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
          return sendJson(res, 400, {
            error: 'orderId and a positive decimal amount (e.g. "49.99") are required.',
          });
        }
        const currency =
          typeof body.currency === 'string' && body.currency.trim()
            ? body.currency.trim().toUpperCase()
            : 'USD';
        const paymentMethod =
          typeof body.method === 'string' && body.method.trim()
            ? body.method.trim()
            : typeof body.paymentMethod === 'string' && body.paymentMethod.trim()
              ? body.paymentMethod.trim()
              : 'credit_card';
        try {
          let payment =
            typeof commerce.payments.createExact === 'function'
              ? await commerce.payments.createExact({
                  orderId,
                  amount: amountStr,
                  currency,
                  paymentMethod,
                })
              : await commerce.payments.create({
                  orderId,
                  amount: Number(amountStr),
                  currency,
                  method: paymentMethod,
                });
          if (
            body.capture === true &&
            payment?.id &&
            typeof commerce.payments.markCompleted === 'function'
          ) {
            payment = await commerce.payments.markCompleted(payment.id);
          }
          eventBus.publish('commerce.payment.created', {
            payment_id: payment.id,
            order_id: orderId,
            amount: amountStr,
            currency,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, payment });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const paymentCaptureMatch = pathname.match(/^\/api\/commerce\/payments\/([^/]+)\/capture$/);
      if (method === 'POST' && paymentCaptureMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const paymentId = decodeURIComponent(paymentCaptureMatch[1]);
        try {
          const payment = await commerce.payments.markCompleted(paymentId);
          eventBus.publish('commerce.payment.captured', {
            payment_id: paymentId,
            order_id: payment?.orderId || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, payment });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const paymentRefundMatch = pathname.match(/^\/api\/commerce\/payments\/([^/]+)\/refund$/);
      if (method === 'POST' && paymentRefundMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const paymentId = decodeURIComponent(paymentRefundMatch[1]);
        const body = await readJsonBody(req);
        const amountStr = String(body.amount ?? '').trim();
        if (!/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
          return sendJson(res, 400, {
            error: 'A positive decimal refund amount (e.g. "19.99") is required.',
          });
        }
        if (
          !checkSpendCap(res, amountStr, store.getOperatorPolicy().maxSingleRefundAmount, 'Refund')
        ) {
          return;
        }
        const reason =
          typeof body.reason === 'string' && body.reason.trim()
            ? body.reason.trim()
            : 'Refunded via iCommerce Server';
        try {
          let refund =
            typeof commerce.payments.createRefundExact === 'function'
              ? await commerce.payments.createRefundExact({
                  paymentId,
                  amount: amountStr,
                  reason,
                })
              : await commerce.payments.createRefund({
                  paymentId,
                  amount: Number(amountStr),
                  reason,
                });
          if (
            body.complete !== false &&
            refund?.id &&
            typeof commerce.payments.completeRefund === 'function'
          ) {
            refund = await commerce.payments.completeRefund(refund.id).catch(() => refund);
          }
          eventBus.publish('commerce.payment.refunded', {
            payment_id: paymentId,
            refund_id: refund?.id || null,
            amount: amountStr,
            reason,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, refund });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/promotions') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        if (!commerce) return sendJson(res, 503, { error: 'Commerce store unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const promos = await safeCommerceList(() => getPromotionsApi(commerce)?.list?.({}));
        return sendJson(res, 200, {
          promotions: promos.slice(0, limit),
          total: promos.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/promotions') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const promosApi = getPromotionsApi(commerce);
        if (!promosApi) {
          return sendJson(res, 503, { error: 'Promotions engine unavailable' });
        }
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const name = typeof body.name === 'string' ? body.name.trim() : '';
        const rawType = String(body.type || body.promotionType || 'percentage_off')
          .trim()
          .toLowerCase();
        const promotionType =
          rawType === 'percentage' || rawType === 'percentage_off'
            ? 'percentage_off'
            : rawType === 'fixed' || rawType === 'fixed_amount' || rawType === 'fixed_amount_off'
              ? 'fixed_amount_off'
              : rawType === 'free_shipping'
                ? 'free_shipping'
                : null;
        if (!name || !promotionType) {
          return sendJson(res, 400, {
            error:
              'name and valid type (percentage_off, fixed_amount_off, or free_shipping) are required.',
          });
        }
        const valueStr = String(body.value ?? '').trim();
        const couponCode =
          typeof body.couponCode === 'string' && body.couponCode.trim()
            ? body.couponCode.trim().toUpperCase()
            : typeof body.code === 'string' && body.code.trim()
              ? body.code.trim().toUpperCase()
              : null;

        const createPayload = {
          name,
          promotionType,
          trigger: couponCode ? 'coupon_code' : 'automatic',
          target: 'order',
          stacking: 'stackable',
          priority: 1,
        };
        if (typeof body.description === 'string' && body.description.trim()) {
          createPayload.description = body.description.trim();
        }
        if (promotionType === 'percentage_off') {
          if (!/^\d+(?:\.\d{1,4})?$/.test(valueStr) || !/[1-9]/.test(valueStr)) {
            return sendJson(res, 400, {
              error: 'percentage_off requires a positive value (e.g. "20" for 20% or "0.20").',
            });
          }
          const num = Number(valueStr);
          const fraction = num > 1 ? num / 100 : num;
          if (fraction <= 0 || fraction > 1) {
            return sendJson(res, 400, {
              error: 'Percentage discount must be between 0% and 100%.',
            });
          }
          createPayload.percentageOff = fraction;
        } else if (promotionType === 'fixed_amount_off') {
          if (!/^\d+(?:\.\d{1,4})?$/.test(valueStr) || !/[1-9]/.test(valueStr)) {
            return sendJson(res, 400, {
              error: 'fixed_amount_off requires a positive decimal value (e.g. "15.00").',
            });
          }
          createPayload.fixedAmountOff = Number(valueStr);
        }

        try {
          let promotion = await promosApi.create(createPayload);
          let coupon = null;
          if (couponCode && promotion?.id && typeof promosApi.createCoupon === 'function') {
            coupon = await promosApi.createCoupon({
              promotionId: promotion.id,
              code: couponCode,
            });
          }
          if (
            body.activate !== false &&
            promotion?.id &&
            typeof promosApi.activate === 'function'
          ) {
            promotion = await promosApi.activate(promotion.id);
          }
          eventBus.publish('commerce.promotion.created', {
            promotion_id: promotion.id,
            name: promotion.name,
            type: promotionType,
            coupon_code: coupon?.code || couponCode || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, promotion, coupon });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const promoLifecycleMatch = pathname.match(
        /^\/api\/commerce\/promotions\/([^/]+)\/(activate|deactivate)$/,
      );
      if (method === 'POST' && promoLifecycleMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const promosApi = getPromotionsApi(commerce);
        if (!promosApi) {
          return sendJson(res, 503, { error: 'Promotions engine unavailable' });
        }
        if (!checkCommerceWriteGuards(res)) return;
        const promotionId = decodeURIComponent(promoLifecycleMatch[1]);
        const action = promoLifecycleMatch[2];
        try {
          const promotion =
            action === 'activate'
              ? await promosApi.activate(promotionId)
              : await promosApi.deactivate(promotionId);
          eventBus.publish(
            `commerce.promotion.${action === 'activate' ? 'activated' : 'deactivated'}`,
            {
              promotion_id: promotionId,
              name: promotion?.name || null,
              actor: auth.principal.name,
            },
          );
          return sendJson(res, 200, { success: true, promotion });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/gift-cards') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const gcApi = getGiftCardsApi(commerce);
        if (!gcApi) return sendJson(res, 503, { error: 'Gift cards engine unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const giftCards = await safeCommerceList(() => gcApi.list({ limit, offset: 0 }));
        return sendJson(res, 200, {
          giftCards: giftCards.slice(0, limit),
          total: giftCards.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/gift-cards') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const gcApi = getGiftCardsApi(commerce);
        if (!gcApi) return sendJson(res, 503, { error: 'Gift cards engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const amountStr = String(body.initialBalance ?? body.amount ?? '').trim();
        if (!/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
          return sendJson(res, 400, {
            error: 'A positive decimal initialBalance (e.g. "50.00") is required.',
          });
        }
        if (
          !checkSpendCap(res, amountStr, store.getOperatorPolicy().maxGiftCardAmount, 'Gift card')
        ) {
          return;
        }
        const currency =
          typeof body.currency === 'string' && body.currency.trim()
            ? body.currency.trim().toUpperCase()
            : 'USD';
        const createInput = {
          initialBalance: amountStr,
          currency,
        };
        if (typeof body.code === 'string' && body.code.trim()) {
          createInput.code = body.code.trim().toUpperCase();
        }
        if (typeof body.recipientEmail === 'string' && body.recipientEmail.trim()) {
          createInput.recipientEmail = body.recipientEmail.trim();
        }
        if (typeof body.message === 'string' && body.message.trim()) {
          createInput.message = body.message.trim();
        }
        try {
          const giftCard = await gcApi.create(createInput);
          eventBus.publish('commerce.gift_card.created', {
            gift_card_id: giftCard.id,
            code: giftCard.code || null,
            initial_balance: amountStr,
            currency,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, giftCard });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const giftCardDisableMatch = pathname.match(
        /^\/api\/commerce\/gift-cards\/([^/]+)\/disable$/,
      );
      if (method === 'POST' && giftCardDisableMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const gcApi = getGiftCardsApi(commerce);
        if (!gcApi) return sendJson(res, 503, { error: 'Gift cards engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const id = decodeURIComponent(giftCardDisableMatch[1]);
        try {
          const giftCard = await gcApi.disable(id);
          eventBus.publish('commerce.gift_card.disabled', {
            gift_card_id: id,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, giftCard });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/store-credits') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const scApi = getStoreCreditsApi(commerce);
        if (!scApi) return sendJson(res, 503, { error: 'Store credit engine unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const credits = await safeCommerceList(() => scApi.list({ limit, offset: 0 }));
        return sendJson(res, 200, {
          credits: credits.slice(0, limit),
          total: credits.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/store-credits') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const scApi = getStoreCreditsApi(commerce);
        if (!scApi) return sendJson(res, 503, { error: 'Store credit engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const customerId = typeof body.customerId === 'string' ? body.customerId.trim() : '';
        const amountStr = String(body.amount ?? '').trim();
        if (!customerId || !/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
          return sendJson(res, 400, {
            error: 'customerId and a positive decimal amount (e.g. "25.00") are required.',
          });
        }
        if (
          !checkSpendCap(
            res,
            amountStr,
            store.getOperatorPolicy().maxStoreCreditAmount,
            'Store credit',
          )
        ) {
          return;
        }
        const validReasons = new Set([
          'return',
          'loyalty',
          'compensation',
          'promotion',
          'manual',
          'gift_card',
        ]);
        const reason = validReasons.has(String(body.reason || '').toLowerCase())
          ? String(body.reason).toLowerCase()
          : 'manual';
        const currency =
          typeof body.currency === 'string' && body.currency.trim()
            ? body.currency.trim().toUpperCase()
            : 'USD';
        try {
          const credit = await scApi.create({
            customerId,
            amount: amountStr,
            currency,
            reason,
            ...(typeof body.note === 'string' && body.note.trim()
              ? { note: body.note.trim() }
              : {}),
          });
          eventBus.publish('commerce.store_credit.issued', {
            credit_id: credit.id,
            customer_id: customerId,
            amount: amountStr,
            currency,
            reason,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, credit });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/subscriptions') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const subApi = getSubscriptionsApi(commerce);
        if (!subApi) return sendJson(res, 503, { error: 'Subscriptions engine unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const [subscriptions, plans] = await Promise.all([
          safeCommerceList(() => subApi.list({})),
          safeCommerceList(() => subApi.listPlans({})),
        ]);
        return sendJson(res, 200, {
          subscriptions: subscriptions.slice(0, limit),
          plans: plans.slice(0, limit),
          total: subscriptions.length,
          allowApply,
        });
      }

      const subLifecycleMatch = pathname.match(
        /^\/api\/commerce\/subscriptions\/([^/]+)\/(pause|resume|cancel)$/,
      );
      if (method === 'POST' && subLifecycleMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const subApi = getSubscriptionsApi(commerce);
        if (!subApi) return sendJson(res, 503, { error: 'Subscriptions engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const subId = decodeURIComponent(subLifecycleMatch[1]);
        const action = subLifecycleMatch[2];
        const body = await readJsonBody(req);
        const reason =
          typeof body.reason === 'string' && body.reason.trim() ? body.reason.trim() : undefined;
        try {
          let subscription;
          if (action === 'pause') {
            subscription = await subApi.pause(subId, reason ? { reason } : {});
          } else if (action === 'resume') {
            subscription = await subApi.resume(subId);
          } else {
            subscription = await subApi.cancel(subId, {
              immediate: body.immediate === true,
              ...(reason ? { reason } : {}),
            });
          }
          eventBus.publish(
            `commerce.subscription.${action === 'pause' ? 'paused' : action === 'resume' ? 'resumed' : 'cancelled'}`,
            {
              subscription_id: subId,
              actor: auth.principal.name,
            },
          );
          return sendJson(res, 200, { success: true, subscription });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/shipments') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const shpApi = getShipmentsApi(commerce);
        if (!shpApi) return sendJson(res, 503, { error: 'Shipments engine unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const shipments = await safeCommerceList(() => shpApi.list());
        return sendJson(res, 200, {
          shipments: shipments.slice(0, limit),
          total: shipments.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/shipments') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const shpApi = getShipmentsApi(commerce);
        if (!shpApi) return sendJson(res, 503, { error: 'Shipments engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const orderId = typeof body.orderId === 'string' ? body.orderId.trim() : '';
        if (!orderId) {
          return sendJson(res, 400, { error: 'orderId is required.' });
        }
        let recipientName =
          typeof body.recipientName === 'string' && body.recipientName.trim()
            ? body.recipientName.trim()
            : '';
        let shippingAddress =
          typeof body.shippingAddress === 'string' && body.shippingAddress.trim()
            ? body.shippingAddress.trim()
            : '';
        if (!recipientName || !shippingAddress) {
          const order = await commerce.orders?.get?.(orderId).catch(() => null);
          if (!recipientName && order?.customerId) {
            const cust = await commerce.customers?.get?.(order.customerId).catch(() => null);
            if (cust) {
              recipientName =
                `${cust.firstName || ''} ${cust.lastName || ''}`.trim() || cust.email || '';
            }
          }
          if (!recipientName) recipientName = 'Store Customer';
          if (!shippingAddress) {
            shippingAddress =
              typeof order?.shippingAddress === 'string' && order.shippingAddress.trim()
                ? order.shippingAddress.trim()
                : 'Standard shipping address';
          }
        }
        const carrier =
          typeof body.carrier === 'string' && body.carrier.trim() ? body.carrier.trim() : 'other';
        const trackingNumber =
          typeof body.trackingNumber === 'string' && body.trackingNumber.trim()
            ? body.trackingNumber.trim()
            : undefined;
        try {
          let shipment = await shpApi.create({
            orderId,
            recipientName,
            shippingAddress,
            carrier,
            ...(trackingNumber ? { trackingNumber } : {}),
            ...(typeof body.shippingMethod === 'string' && body.shippingMethod.trim()
              ? { shippingMethod: body.shippingMethod.trim() }
              : {}),
          });
          if (body.shipNow === true && shipment?.id) {
            if (shipment.status === 'pending' && typeof shpApi.markProcessing === 'function') {
              shipment = await shpApi.markProcessing(shipment.id);
            }
            if (shipment.status === 'processing' && typeof shpApi.markReady === 'function') {
              shipment = await shpApi.markReady(shipment.id);
            }
            if (shipment.status === 'ready_to_ship' && typeof shpApi.ship === 'function') {
              shipment = await shpApi.ship(
                shipment.id,
                trackingNumber ||
                  shipment.trackingNumber ||
                  `TRK-${shipment.id.slice(0, 8).toUpperCase()}`,
              );
            }
          }
          eventBus.publish('commerce.shipment.created', {
            shipment_id: shipment.id,
            shipment_number: shipment.shipmentNumber || null,
            order_id: orderId,
            tracking_number: shipment.trackingNumber || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, shipment });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const shipmentDeliverMatch = pathname.match(/^\/api\/commerce\/shipments\/([^/]+)\/deliver$/);
      if (method === 'POST' && shipmentDeliverMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const shpApi = getShipmentsApi(commerce);
        if (!shpApi) return sendJson(res, 503, { error: 'Shipments engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const shipmentId = decodeURIComponent(shipmentDeliverMatch[1]);
        try {
          let current = await shpApi.get(shipmentId);
          if (!current) {
            return sendJson(res, 404, { error: 'Shipment not found.' });
          }
          if (current.status === 'pending' && typeof shpApi.markProcessing === 'function') {
            current = await shpApi.markProcessing(shipmentId);
          }
          if (current.status === 'processing' && typeof shpApi.markReady === 'function') {
            current = await shpApi.markReady(shipmentId);
          }
          if (current.status === 'ready_to_ship' && typeof shpApi.ship === 'function') {
            current = await shpApi.ship(
              shipmentId,
              current.trackingNumber || `SHP-${shipmentId.slice(0, 8).toUpperCase()}`,
            );
          }
          if (current.status === 'shipped' && typeof shpApi.markInTransit === 'function') {
            current = await shpApi.markInTransit(shipmentId);
          }
          if (current.status === 'in_transit' && typeof shpApi.markOutForDelivery === 'function') {
            current = await shpApi.markOutForDelivery(shipmentId);
          }
          if (current.status !== 'delivered') {
            current =
              typeof shpApi.deliver === 'function'
                ? await shpApi.deliver(shipmentId)
                : await shpApi.markDelivered(shipmentId);
          }
          eventBus.publish('commerce.shipment.delivered', {
            shipment_id: shipmentId,
            shipment_number: current?.shipmentNumber || null,
            order_id: current?.orderId || null,
            tracking_number: current?.trackingNumber || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, shipment: current });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/analytics') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const analyticsApi = getAnalyticsApi(commerce);
        if (!analyticsApi)
          return sendJson(res, 503, { error: 'Commerce analytics engine unavailable' });
        const validPeriods = new Set([
          'today',
          'last7days',
          'last30days',
          'this_month',
          'last_month',
          'this_year',
          'all_time',
        ]);
        const rawPeriod = String(url.searchParams.get('period') || 'last30days')
          .trim()
          .toLowerCase();
        const period = validPeriods.has(rawPeriod) ? rawPeriod : 'last30days';
        const [
          salesSummary,
          orderStatusBreakdown,
          topProducts,
          topCustomers,
          returnMetrics,
          inventoryHealth,
        ] = await Promise.all([
          safeCommerceCall(() => analyticsApi.salesSummary({ period }), null),
          safeCommerceCall(() => analyticsApi.orderStatusBreakdown({ period }), null),
          safeCommerceList(() => analyticsApi.topProducts({ period, limit: 5 })),
          safeCommerceList(() => analyticsApi.topCustomers({ period, limit: 5 })),
          safeCommerceCall(() => analyticsApi.returnMetrics({ period }), null),
          safeCommerceCall(() => analyticsApi.inventoryHealth(), null),
        ]);
        return sendJson(res, 200, {
          period,
          salesSummary: salesSummary
            ? {
                totalRevenue: String(salesSummary.totalRevenue ?? '0'),
                orderCount: Number(salesSummary.orderCount ?? 0),
                averageOrderValue: String(salesSummary.averageOrderValue ?? '0'),
                itemsSold: Number(salesSummary.itemsSold ?? 0),
                uniqueCustomers: Number(salesSummary.uniqueCustomers ?? 0),
              }
            : {
                totalRevenue: '0',
                orderCount: 0,
                averageOrderValue: '0',
                itemsSold: 0,
                uniqueCustomers: 0,
              },
          orderStatusBreakdown: orderStatusBreakdown
            ? {
                pending: Number(orderStatusBreakdown.pending ?? 0),
                confirmed: Number(orderStatusBreakdown.confirmed ?? 0),
                processing: Number(orderStatusBreakdown.processing ?? 0),
                shipped: Number(orderStatusBreakdown.shipped ?? 0),
                delivered: Number(orderStatusBreakdown.delivered ?? 0),
                cancelled: Number(orderStatusBreakdown.cancelled ?? 0),
                refunded: Number(orderStatusBreakdown.refunded ?? 0),
              }
            : {
                pending: 0,
                confirmed: 0,
                processing: 0,
                shipped: 0,
                delivered: 0,
                cancelled: 0,
                refunded: 0,
              },
          topProducts: topProducts.map((p) => ({
            sku: p.sku || '',
            name: p.name || p.sku || '',
            unitsSold: Number(p.unitsSold ?? 0),
            revenue: String(p.revenue ?? '0'),
            orderCount: Number(p.orderCount ?? 0),
          })),
          topCustomers: topCustomers.map((c) => ({
            customerId: c.customerId || '',
            name: c.name || '',
            email: c.email || '',
            orderCount: Number(c.orderCount ?? 0),
            totalSpent: String(c.totalSpent ?? '0'),
            averageOrderValue: String(c.averageOrderValue ?? '0'),
          })),
          returnMetrics: returnMetrics
            ? {
                totalReturns: Number(returnMetrics.totalReturns ?? 0),
                returnRatePercent: Number(returnMetrics.returnRatePercent ?? 0),
                totalRefunded: String(returnMetrics.totalRefunded ?? '0'),
              }
            : {
                totalReturns: 0,
                returnRatePercent: 0,
                totalRefunded: '0',
              },
          inventoryHealth: inventoryHealth
            ? {
                totalSkus: Number(inventoryHealth.totalSkus ?? 0),
                inStockSkus: Number(inventoryHealth.inStockSkus ?? 0),
                lowStockSkus: Number(inventoryHealth.lowStockSkus ?? 0),
                outOfStockSkus: Number(inventoryHealth.outOfStockSkus ?? 0),
                totalValue: String(inventoryHealth.totalValue ?? '0'),
              }
            : {
                totalSkus: 0,
                inStockSkus: 0,
                lowStockSkus: 0,
                outOfStockSkus: 0,
                totalValue: '0',
              },
          observedAt: new Date().toISOString(),
        });
      }

      if (method === 'GET' && pathname === '/api/commerce/carts') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const cartsApi = getCartsApi(commerce);
        if (!cartsApi) return sendJson(res, 503, { error: 'Carts engine unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const [carts, abandoned] = await Promise.all([
          safeCommerceList(() => cartsApi.list()),
          safeCommerceList(() => cartsApi.getAbandoned?.()),
        ]);
        return sendJson(res, 200, {
          carts: carts.slice(0, limit),
          abandoned: abandoned.slice(0, limit),
          total: carts.length,
          abandonedCount: abandoned.length,
          allowApply,
        });
      }

      const cartLifecycleMatch = pathname.match(
        /^\/api\/commerce\/carts\/([^/]+)\/(cancel|expire)$/,
      );
      if (method === 'POST' && cartLifecycleMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const cartsApi = getCartsApi(commerce);
        if (!cartsApi) return sendJson(res, 503, { error: 'Carts engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const cartId = decodeURIComponent(cartLifecycleMatch[1]);
        const action = cartLifecycleMatch[2];
        try {
          const cart =
            action === 'cancel' ? await cartsApi.cancel(cartId) : await cartsApi.expire(cartId);
          eventBus.publish(`commerce.cart.${action === 'cancel' ? 'cancelled' : 'expired'}`, {
            cart_id: cartId,
            cart_number: cart?.cartNumber || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, cart });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/invoices') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const invApi = getInvoicesApi(commerce);
        if (!invApi) return sendJson(res, 503, { error: 'Invoices engine unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const [invoices, overdue] = await Promise.all([
          safeCommerceList(() => invApi.list()),
          safeCommerceList(() => invApi.getOverdue?.()),
        ]);
        return sendJson(res, 200, {
          invoices: invoices.slice(0, limit),
          overdue: overdue.slice(0, limit),
          total: invoices.length,
          overdueCount: overdue.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/invoices') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const invApi = getInvoicesApi(commerce);
        if (!invApi) return sendJson(res, 503, { error: 'Invoices engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const customerId = typeof body.customerId === 'string' ? body.customerId.trim() : '';
        const rawItems = Array.isArray(body.items) ? body.items : [];
        if (!customerId || rawItems.length === 0) {
          return sendJson(res, 400, {
            error: 'customerId and at least one invoice item are required.',
          });
        }
        const normalizedItems = [];
        for (const it of rawItems) {
          const description = typeof it?.description === 'string' ? it.description.trim() : '';
          const qtyStr = String(it?.quantity ?? '1').trim();
          const priceStr = String(it?.unitPrice ?? '').trim();
          if (
            !description ||
            !/^\d+(?:\.\d{1,4})?$/.test(qtyStr) ||
            !/[1-9]/.test(qtyStr) ||
            !/^\d+(?:\.\d{1,4})?$/.test(priceStr)
          ) {
            return sendJson(res, 400, {
              error:
                'Each invoice item requires description, positive quantity, and decimal unitPrice.',
            });
          }
          normalizedItems.push({
            description,
            quantity: qtyStr,
            unitPrice: priceStr,
            ...(typeof it?.sku === 'string' && it.sku.trim() ? { sku: it.sku.trim() } : {}),
          });
        }
        const currency =
          typeof body.currency === 'string' && body.currency.trim()
            ? body.currency.trim().toUpperCase()
            : 'USD';
        try {
          let invoice = await invApi.create({
            customerId,
            items: normalizedItems,
            currency,
            ...(typeof body.orderId === 'string' && body.orderId.trim()
              ? { orderId: body.orderId.trim() }
              : {}),
            ...(typeof body.notes === 'string' && body.notes.trim()
              ? { notes: body.notes.trim() }
              : {}),
          });
          if (body.send === true && invoice?.id && typeof invApi.send === 'function') {
            invoice = await invApi.send(invoice.id);
          }
          eventBus.publish('commerce.invoice.created', {
            invoice_id: invoice.id,
            invoice_number: invoice.invoiceNumber || null,
            customer_id: customerId,
            total: invoice.totalExact ?? invoice.total ?? null,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, invoice });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const invoiceActionMatch = pathname.match(
        /^\/api\/commerce\/invoices\/([^/]+)\/(send|record-payment|void)$/,
      );
      if (method === 'POST' && invoiceActionMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const invApi = getInvoicesApi(commerce);
        if (!invApi) return sendJson(res, 503, { error: 'Invoices engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const invoiceId = decodeURIComponent(invoiceActionMatch[1]);
        const action = invoiceActionMatch[2];
        const body = await readJsonBody(req);
        try {
          let invoice;
          if (action === 'send') {
            invoice = await invApi.send(invoiceId);
          } else if (action === 'void') {
            invoice = await invApi.void(invoiceId);
          } else {
            const amountStr = String(body.amount ?? '').trim();
            if (!/^\d+(?:\.\d{1,4})?$/.test(amountStr) || !/[1-9]/.test(amountStr)) {
              return sendJson(res, 400, {
                error: 'A positive decimal payment amount (e.g. "120.00") is required.',
              });
            }
            invoice = await invApi.recordPayment(invoiceId, {
              amount: amountStr,
              paymentMethod:
                typeof body.paymentMethod === 'string' && body.paymentMethod.trim()
                  ? body.paymentMethod.trim()
                  : 'wire',
              ...(typeof body.reference === 'string' && body.reference.trim()
                ? { reference: body.reference.trim() }
                : {}),
            });
          }
          const evSuffix = action === 'send' ? 'sent' : action === 'void' ? 'voided' : 'paid';
          eventBus.publish(`commerce.invoice.${evSuffix}`, {
            invoice_id: invoiceId,
            invoice_number: invoice?.invoiceNumber || null,
            status: invoice?.status || null,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, invoice });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/reviews') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const revApi = getReviewsApi(commerce);
        if (!revApi) return sendJson(res, 503, { error: 'Reviews engine unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const reviews = await safeCommerceList(() => revApi.list({ limit, offset: 0 }));
        const pendingCount = reviews.filter(
          (r) => String(r?.status || '').toLowerCase() === 'pending',
        ).length;
        return sendJson(res, 200, {
          reviews: reviews.slice(0, limit),
          pendingCount,
          total: reviews.length,
          allowApply,
        });
      }

      const reviewModerateMatch = pathname.match(/^\/api\/commerce\/reviews\/([^/]+)\/moderate$/);
      if (method === 'POST' && reviewModerateMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const revApi = getReviewsApi(commerce);
        if (!revApi) return sendJson(res, 503, { error: 'Reviews engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const reviewId = decodeURIComponent(reviewModerateMatch[1]);
        const body = await readJsonBody(req);
        const nextStatus = String(body.status || '')
          .trim()
          .toLowerCase();
        if (!['approved', 'rejected', 'flagged', 'pending'].includes(nextStatus)) {
          return sendJson(res, 400, {
            error: 'status must be approved, rejected, flagged, or pending.',
          });
        }
        try {
          const review = await revApi.update(reviewId, { status: nextStatus });
          eventBus.publish('commerce.review.moderated', {
            review_id: reviewId,
            status: nextStatus,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, review });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const reviewDeleteMatch = pathname.match(/^\/api\/commerce\/reviews\/([^/]+)$/);
      if (method === 'DELETE' && reviewDeleteMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const revApi = getReviewsApi(commerce);
        if (!revApi) return sendJson(res, 503, { error: 'Reviews engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const reviewId = decodeURIComponent(reviewDeleteMatch[1]);
        try {
          await revApi.delete(reviewId);
          eventBus.publish('commerce.review.deleted', {
            review_id: reviewId,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, id: reviewId });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'GET' && pathname === '/api/commerce/loyalty') {
        const auth = requireAuth(req, res, 'viewer');
        if (!auth) return;
        const loyApi = getLoyaltyApi(commerce);
        if (!loyApi) return sendJson(res, 503, { error: 'Loyalty engine unavailable' });
        const limit = parseIntParam(url.searchParams.get('limit'), 50, { min: 1, max: 200 });
        const [programs, accounts] = await Promise.all([
          safeCommerceList(() => loyApi.listPrograms({ limit, offset: 0 })),
          safeCommerceList(() => loyApi.listAccounts({ limit, offset: 0 })),
        ]);
        return sendJson(res, 200, {
          programs: programs.slice(0, limit),
          accounts: accounts.slice(0, limit),
          totalAccounts: accounts.length,
          allowApply,
        });
      }

      if (method === 'POST' && pathname === '/api/commerce/loyalty/programs') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const loyApi = getLoyaltyApi(commerce);
        if (!loyApi) return sendJson(res, 503, { error: 'Loyalty engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const name = typeof body.name === 'string' ? body.name.trim() : '';
        const pointsPerDollar = Math.max(1, Math.floor(Number(body.pointsPerDollar ?? 10) || 10));
        if (!name) return sendJson(res, 400, { error: 'name is required.' });
        try {
          const program = await loyApi.createProgram({ name, pointsPerDollar });
          eventBus.publish('commerce.loyalty.program_created', {
            program_id: program.id,
            name: program.name,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, program });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      if (method === 'POST' && pathname === '/api/commerce/loyalty/enroll') {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const loyApi = getLoyaltyApi(commerce);
        if (!loyApi) return sendJson(res, 503, { error: 'Loyalty engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const body = await readJsonBody(req);
        const customerId = typeof body.customerId === 'string' ? body.customerId.trim() : '';
        const programId = typeof body.programId === 'string' ? body.programId.trim() : '';
        if (!customerId || !programId) {
          return sendJson(res, 400, { error: 'customerId and programId are required.' });
        }
        try {
          const account = await loyApi.enroll({ customerId, programId });
          eventBus.publish('commerce.loyalty.enrolled', {
            account_id: account.id,
            customer_id: customerId,
            program_id: programId,
            actor: auth.principal.name,
          });
          return sendJson(res, 201, { success: true, account });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

      const loyaltyAdjustMatch = pathname.match(
        /^\/api\/commerce\/loyalty\/accounts\/([^/]+)\/adjust$/,
      );
      if (method === 'POST' && loyaltyAdjustMatch) {
        const auth = requireAuth(req, res, 'operator');
        if (!auth) return;
        const loyApi = getLoyaltyApi(commerce);
        if (!loyApi) return sendJson(res, 503, { error: 'Loyalty engine unavailable' });
        if (!checkCommerceWriteGuards(res)) return;
        const accountId = decodeURIComponent(loyaltyAdjustMatch[1]);
        const body = await readJsonBody(req);
        const points = Math.trunc(Number(body.points ?? body.delta));
        if (!Number.isFinite(points) || points === 0) {
          return sendJson(res, 400, { error: 'Non-zero integer points delta is required.' });
        }
        const reason =
          typeof body.reason === 'string' && body.reason.trim()
            ? body.reason.trim()
            : 'Manual adjustment via iCommerce Server';
        try {
          const transaction = await loyApi.adjustPoints({
            accountId,
            points,
            transactionType: 'adjust',
            reason,
          });
          eventBus.publish('commerce.loyalty.adjusted', {
            account_id: accountId,
            points,
            reason,
            actor: auth.principal.name,
          });
          return sendJson(res, 200, { success: true, transaction });
        } catch (err) {
          return sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
        }
      }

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
