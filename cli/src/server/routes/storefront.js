/**
 * Modular Routes: Global Public Storefront (`/shop`, `/shop/p/:sku`), SEO (`/robots.txt`,
 * `/sitemap.xml`), AI Discovery (`/.well-known/agent-commerce.json`), and Headless Storefront
 * API (`/api/storefront/*`).
 */

import crypto from 'node:crypto';
import {
  buildAgentCommerceManifest,
  convertCurrencyAmountExact,
  currencyMinorDecimals,
  formatScaledDecimal,
  parseDecimalToScaled,
} from '../storefront.js';
import { listRegionalPaymentAdapters } from '../payment-adapters.js';
import { renderPublicStorefront } from '../storefront-html.js';
import { buildRobotsTxt, buildSitemapXml, renderProductDetailPage } from '../storefront-seo.js';
import { buildStorefrontOpenApiSpec, renderStorefrontApiDocsHtml } from '../storefront-openapi.js';
import {
  computeOrderReceiptDigest,
  createStripeCheckoutSession,
  renderPrintableOrderReceiptHtml,
} from '../payment-checkout.js';
import {
  renderOrderConfirmationEmail,
  renderReturnUpdateEmail,
  renderSubscriptionWelcomeEmail,
} from '../email-mailer.js';
import {
  buildZatcaPhase1TlvBase64,
  buildZeroSaasPaymentInstruction,
  computeIndiaGstBreakdown,
} from '../regional-compliance.js';
import {
  applyRegionalProfileToStore,
  getGlobalDemoStorefrontOverrides,
  listRegionalProfiles,
  resolveRegionalProfile,
} from '../regions.js';
import { buildPwaManifest, renderPwaIconSvg } from '../pos-shifts.js';
import { renderQrSvg } from '../qr.js';

function safeDecodeParam(raw) {
  try {
    return decodeURIComponent(raw);
  } catch {
    return null;
  }
}

export async function handleStorefrontRoutes(req, res, pathname, method, url, ctx) {
  const {
    store,
    commerce,
    eventBus,
    emailService,
    meta,
    allowApply,
    demoGlobal,
    getActiveDemoRegion,
    setActiveDemoRegion,
    kernel,
    mcpNodeHandler,
    stripeSecretKey,
    stripeApiBaseUrl,
    stripeFetch,
    checkPublicStorefrontRateLimit,
    checkCommerceWriteGuards,
    listPublicStorefrontProducts,
    resolveStorefrontQuote,
    readJsonBody,
    sendJson,
    parseIntParam,
    safeCommerceList,
    getOrigin,
    SECURITY_HEADERS,
  } = ctx;

  if (method === 'GET' && pathname === '/robots.txt') {
    const sf = store.getStorefrontConfig();
    res.writeHead(200, {
      'Content-Type': 'text/plain; charset=utf-8',
      'Cache-Control': 'public, max-age=300',
      ...SECURITY_HEADERS,
    });
    res.end(buildRobotsTxt({ origin: getOrigin(req), storefrontEnabled: Boolean(sf.enabled) }));
    return true;
  }

  if (method === 'GET' && pathname === '/shop/manifest.webmanifest') {
    const sf = store.getStorefrontConfig();
    const manifest = buildPwaManifest({
      appName: sf.storeName || meta.serverName,
      shortName: (sf.storeName || 'Shop').slice(0, 20),
      description: sf.tagline || 'Direct-to-customer commerce powered by StateSet iCommerce',
      startUrl: '/shop',
      scope: '/shop',
      iconPath: '/shop/icon.svg',
      themeColor: sf.accentColor || '#2563eb',
      backgroundColor: '#f8fafc',
    });
    res.writeHead(200, {
      'Content-Type': 'application/manifest+json; charset=utf-8',
      'Cache-Control': 'public, max-age=300',
      ...SECURITY_HEADERS,
    });
    res.end(JSON.stringify(manifest, null, 2));
    return true;
  }

  if (method === 'GET' && pathname === '/shop/icon.svg') {
    const sf = store.getStorefrontConfig();
    res.writeHead(200, {
      'Content-Type': 'image/svg+xml; charset=utf-8',
      'Cache-Control': 'public, max-age=3600',
      ...SECURITY_HEADERS,
    });
    res.end(renderPwaIconSvg({ accentColor: sf.accentColor || '#2563eb', label: 'SHOP' }));
    return true;
  }

  if (method === 'GET' && pathname === '/sitemap.xml') {
    const sf = store.getStorefrontConfig();
    const products = sf.enabled ? await listPublicStorefrontProducts() : [];
    res.writeHead(200, {
      'Content-Type': 'application/xml; charset=utf-8',
      'Cache-Control': 'public, max-age=300',
      ...SECURITY_HEADERS,
    });
    res.end(
      buildSitemapXml({
        origin: getOrigin(req),
        storefrontEnabled: Boolean(sf.enabled),
        products,
      }),
    );
    return true;
  }

  if (method === 'GET' && pathname === '/api/demo/status') {
    if (!demoGlobal) {
      sendJson(res, 404, { error: 'Global demo sandbox is not enabled on this server.' });
      return true;
    }
    const sf = store.getStorefrontConfig();
    sendJson(res, 200, {
      demoGlobal: true,
      activeRegion: getActiveDemoRegion ? getActiveDemoRegion() : 'us',
      regions: listRegionalProfiles().map((r) => ({
        id: r.id,
        name: r.name,
        currency: r.currency,
        locale: r.locale,
        pricesIncludeTax: r.pricesIncludeTax,
        defaultTaxRateBps: r.defaultTaxRateBps,
      })),
      storefront: {
        storeName: sf.storeName,
        currency: sf.currency,
        locale: sf.locale,
        pricesIncludeTax: sf.pricesIncludeTax,
        taxRateBps: sf.taxRateBps,
        paymentMode: sf.paymentMode,
      },
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/demo/switch-region') {
    if (!demoGlobal) {
      sendJson(res, 404, { error: 'Global demo sandbox is not enabled on this server.' });
      return true;
    }
    if (!checkPublicStorefrontRateLimit(req, res, 'demo-region', 30)) return true;
    const body = await readJsonBody(req);
    const profile = resolveRegionalProfile(body?.region);
    if (!profile) {
      sendJson(res, 400, {
        error: `Unknown region "${String(body?.region || '')}".`,
        availableRegions: listRegionalProfiles().map((r) => r.id),
      });
      return true;
    }
    const applied = applyRegionalProfileToStore(store, profile.id, {
      actor: 'demo_global',
      storefrontOverrides: getGlobalDemoStorefrontOverrides(profile.id),
    });
    if (setActiveDemoRegion) setActiveDemoRegion(profile.id);
    eventBus.publish('commerce.demo.region_switched', {
      region_id: profile.id,
      currency: applied.storefront.currency,
      locale: applied.storefront.locale,
      payment_mode: applied.storefront.paymentMode,
    });
    sendJson(res, 200, {
      ok: true,
      demoGlobal: true,
      activeRegion: profile.id,
      region: applied.region,
      storefront: applied.storefront,
    });
    return true;
  }

  if (method === 'GET' && (pathname === '/shop' || pathname === '/shop/')) {
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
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
      origin: getOrigin(req),
      currency: sf.currency,
      products,
      demoGlobal: Boolean(demoGlobal),
      activeRegion: getActiveDemoRegion ? getActiveDemoRegion() : null,
    });
    res.writeHead(200, {
      'Content-Type': 'text/html; charset=utf-8',
      'Cache-Control': 'no-store',
      'Content-Security-Policy': csp,
      ...SECURITY_HEADERS,
    });
    res.end(html);
    return true;
  }

  const productPageMatch = pathname.match(/^\/shop\/p\/([^/]+)$/);
  if (method === 'GET' && productPageMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const decodedSku = safeDecodeParam(productPageMatch[1]);
    if (decodedSku === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in SKU parameter.' });
      return true;
    }
    const sku = decodedSku.trim();
    const products = await listPublicStorefrontProducts();
    const found = products.find((p) => p.sku === sku) || null;
    if (!found) {
      sendJson(res, 404, { error: 'Product not found.' });
      return true;
    }
    const siblingVariants = found.productId
      ? products.filter((p) => p.productId === found.productId)
      : [found];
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
    const { html, csp } = renderProductDetailPage({
      storeName: sf.storeName || meta.serverName,
      accentColor: sf.accentColor,
      supportEmail: sf.supportEmail,
      locale: sf.locale,
      lang: url.searchParams.get('lang'),
      origin: getOrigin(req),
      currency: sf.currency,
      product: found,
      variants: siblingVariants,
      reviews: approvedReviews,
    });
    res.writeHead(200, {
      'Content-Type': 'text/html; charset=utf-8',
      'Cache-Control': 'no-store',
      'Content-Security-Policy': csp,
      ...SECURITY_HEADERS,
    });
    res.end(html);
    return true;
  }

  if (method === 'GET' && pathname === '/.well-known/agent-commerce.json') {
    const sf = store.getStorefrontConfig();
    const policy = store.getOperatorPolicy();
    const products = sf.enabled ? await listPublicStorefrontProducts() : [];
    sendJson(
      res,
      200,
      buildAgentCommerceManifest({
        serverMeta: meta,
        storefront: sf,
        baseUrl: getOrigin(req),
        allowApply,
        maintenanceMode: Boolean(policy.maintenanceMode),
        kernel,
        mcpEnabled: Boolean(mcpNodeHandler),
        productCount: products.length,
      }),
    );
    return true;
  }

  if (method === 'GET' && pathname === '/api/storefront/openapi.json') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return true;
    const sf = store.getStorefrontConfig();
    sendJson(
      res,
      200,
      buildStorefrontOpenApiSpec({
        storeName: sf.storeName || meta.serverName,
        tagline: sf.tagline,
        origin: getOrigin(req),
        currency: sf.currency,
      }),
    );
    return true;
  }

  if (method === 'GET' && pathname === '/api/storefront/docs') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return true;
    const sf = store.getStorefrontConfig();
    const { html, csp } = renderStorefrontApiDocsHtml({
      storeName: sf.storeName || meta.serverName,
      tagline: sf.tagline,
      origin: getOrigin(req),
      currency: sf.currency,
    });
    res.writeHead(200, {
      'Content-Type': 'text/html; charset=utf-8',
      'Cache-Control': 'no-store',
      'Content-Security-Policy': csp,
      ...SECURITY_HEADERS,
    });
    res.end(html);
    return true;
  }

  if (method === 'POST' && pathname === '/api/storefront/gift-cards/balance') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-gc-check', 15)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const gcApi =
      typeof commerce?.giftCards === 'function' ? commerce.giftCards() : commerce?.giftCards;
    if (!gcApi) {
      sendJson(res, 503, { error: 'Gift cards are unavailable on this server.' });
      return true;
    }
    const body = await readJsonBody(req);
    const code = String(body.code || '')
      .trim()
      .toUpperCase();
    if (!code || code.length > 64) {
      sendJson(res, 400, { error: 'A valid gift card code is required.' });
      return true;
    }
    const cards =
      typeof gcApi.list === 'function' ? await safeCommerceList(() => gcApi.list()) : [];
    const targetBuf = Buffer.from(code, 'utf8');
    let matched = null;
    for (const c of cards) {
      const candidate = String(c?.code || '')
        .trim()
        .toUpperCase();
      const candBuf = Buffer.from(candidate, 'utf8');
      if (candBuf.length === targetBuf.length && crypto.timingSafeEqual(candBuf, targetBuf)) {
        matched = c;
      }
    }
    if (!matched) {
      sendJson(res, 404, { error: 'Gift card not found.' });
      return true;
    }
    // Privacy-safe response: return balance/status only (never expose customer PII)
    sendJson(res, 200, {
      giftCard: {
        code: matched.code,
        status: String(matched.status || 'active').toLowerCase(),
        currency: String(matched.currency || sf.currency || 'USD').toUpperCase(),
        currentBalance: String(matched.currentBalanceExact ?? matched.currentBalance ?? '0.00'),
        expiresAt: matched.expiresAt || null,
      },
    });
    return true;
  }

  const cartRecoverMatch = /^\/api\/storefront\/carts\/([^/]+)\/recover$/.exec(pathname);
  if (method === 'GET' && cartRecoverMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    if (!commerce?.carts) {
      sendJson(res, 503, { error: 'Commerce carts unavailable.' });
      return true;
    }
    const decodedCartId = safeDecodeParam(cartRecoverMatch[1]);
    if (decodedCartId === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in cart ID.' });
      return true;
    }
    const cartId = decodedCartId.trim();
    const cart =
      typeof commerce.carts.get === 'function'
        ? await commerce.carts.get(cartId).catch(() => null)
        : null;
    if (!cart || String(cart.status || '').toLowerCase() !== 'active') {
      sendJson(res, 404, { error: 'Saved cart not found or no longer active.' });
      return true;
    }
    let items = Array.isArray(cart.items) ? cart.items : [];
    if (items.length === 0 && typeof commerce.carts.getItems === 'function') {
      const fetched = await commerce.carts.getItems(cart.id).catch(() => []);
      if (Array.isArray(fetched)) items = fetched;
    }
    // Privacy-safe response: return ONLY line items (never expose customer email or PII)
    sendJson(res, 200, {
      cartId: cart.id,
      currency: cart.currency || sf.currency,
      items: items.map((it) => ({
        sku: String(it.sku || ''),
        name: String(it.name || it.sku || ''),
        quantity: Math.max(1, Number.parseInt(String(it.quantity || 1), 10) || 1),
        unitPrice: String(it.unitPriceExact ?? it.unitPrice ?? it.price ?? '0.00'),
      })),
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/storefront/config') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const policy = store.getOperatorPolicy();
    const shippingZones = store.listShippingZones();
    const taxRules = store.listTaxRules();
    sendJson(res, 200, {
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
      pricesIncludeTax: Boolean(sf.pricesIncludeTax),
      taxRateBps: sf.taxRateBps,
      shippingFlatRate: sf.shippingFlatRate,
      freeShippingThreshold: sf.freeShippingThreshold,
      shippingZones,
      taxRules,
      paymentMode: sf.paymentMode || 'invoice',
      paymentMethods:
        Array.isArray(sf.paymentMethods) && sf.paymentMethods.length > 0
          ? sf.paymentMethods
          : [sf.paymentMode || 'invoice'],
      codMaxAmount: sf.codMaxAmount || null,
      invoiceTermsDays: sf.invoiceTermsDays || 14,
      compliance: sf.compliance || null,
      displayCurrencies: sf.displayCurrencies || null,
      messaging: sf.messaging || null,
      regionalPaymentAdapters: listRegionalPaymentAdapters().map((a) => ({
        id: a.id,
        name: a.name,
        regions: a.regions,
        currencies: a.currencies,
      })),
      stripeCheckoutReady: Boolean(
        (sf.paymentMode === 'stripe_checkout' ||
          (Array.isArray(sf.paymentMethods) && sf.paymentMethods.includes('stripe_checkout'))) &&
        stripeSecretKey,
      ),
      maintenanceMode: Boolean(policy.maintenanceMode),
      checkoutAvailable: Boolean(sf.checkoutEnabled && allowApply && !policy.maintenanceMode),
    });
    return true;
  }

  if (method === 'GET' && pathname === '/api/storefront/products') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const q = url.searchParams.get('q') || '';
    const category = url.searchParams.get('category') || '';
    const requestedCurrency = String(url.searchParams.get('currency') || '')
      .trim()
      .toUpperCase();
    const limit = parseIntParam(url.searchParams.get('limit'), 100, { min: 1, max: 250 });
    const allForCategories = await listPublicStorefrontProducts({ query: '' });
    const categories = Array.from(
      new Set(allForCategories.map((p) => p.category).filter(Boolean)),
    ).sort((a, b) => a.localeCompare(b));
    const rawProducts =
      q || category ? await listPublicStorefrontProducts({ query: q, category }) : allForCategories;
    const fxRate =
      requestedCurrency &&
      requestedCurrency !== sf.currency &&
      sf.displayCurrencies &&
      sf.displayCurrencies[requestedCurrency]
        ? sf.displayCurrencies[requestedCurrency]
        : null;
    const displayCurrency = fxRate ? requestedCurrency : sf.currency;
    const products = rawProducts.slice(0, limit).map((p) =>
      fxRate
        ? {
            ...p,
            baseCurrency: sf.currency,
            displayCurrency,
            displayPrice: convertCurrencyAmountExact(p.price, fxRate, displayCurrency),
          }
        : p,
    );
    sendJson(res, 200, {
      products,
      total: rawProducts.length,
      categories,
      currency: sf.currency,
      displayCurrency,
      ...(fxRate ? { fxRate } : {}),
    });
    return true;
  }

  // --------------------------------------------------------------------------
  // Public Back-in-Stock Alert Signup (`POST /api/storefront/stock-alerts`)
  // --------------------------------------------------------------------------
  if (method === 'POST' && pathname === '/api/storefront/stock-alerts') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-stock-alert', 15)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const body = await readJsonBody(req);
    const sku = String(body.sku || '').trim();
    const email = String(body.email || '')
      .trim()
      .toLowerCase();
    if (!sku || !email) {
      sendJson(res, 400, { error: 'sku and email are required.' });
      return true;
    }
    const catalog = await listPublicStorefrontProducts();
    const found = catalog.find((p) => p.sku === sku) || null;
    if (!found) {
      sendJson(res, 404, { error: 'Product SKU not found.' });
      return true;
    }
    try {
      const alert = store.subscribeStockAlert({
        sku,
        email,
        productName: found.name,
      });
      eventBus.publish('storefront.stock_alert.subscribed', {
        alert_id: alert.id,
        sku,
        email,
      });
      sendJson(res, 201, {
        success: true,
        alert: {
          id: alert.id,
          sku: alert.sku,
          productName: alert.productName,
          status: alert.status,
          createdAt: alert.createdAt,
        },
      });
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  // --------------------------------------------------------------------------
  // Shareable Payment / Checkout Links (`GET /pay/:slug` & `/api/storefront/payment-links/:slug`)
  // --------------------------------------------------------------------------
  const payLinkRedirectMatch = /^\/pay\/([^/]+)$/.exec(pathname);
  if (method === 'GET' && payLinkRedirectMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const decodedSlug = safeDecodeParam(payLinkRedirectMatch[1]);
    if (decodedSlug === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in payment link slug.' });
      return true;
    }
    const slug = decodedSlug.trim().toLowerCase();
    const link = store.getPaymentLinkBySlug(slug);
    const expired = link?.expiresAt ? Date.parse(link.expiresAt) <= Date.now() : false;
    const exhausted =
      link?.maxUses !== null && link?.maxUses !== undefined && link.usesCount >= link.maxUses;
    if (!link || !link.active || expired || exhausted) {
      sendJson(res, 404, { error: 'Payment link not found or no longer active.' });
      return true;
    }
    store.recordPaymentLinkView(link.slug);
    res.writeHead(302, {
      Location: `/shop?payLink=${encodeURIComponent(link.slug)}`,
      'Cache-Control': 'no-store',
      ...SECURITY_HEADERS,
    });
    res.end();
    return true;
  }

  const payLinkApiMatch = /^\/api\/storefront\/payment-links\/([^/]+)$/.exec(pathname);
  if (method === 'GET' && payLinkApiMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const decodedSlug = safeDecodeParam(payLinkApiMatch[1]);
    if (decodedSlug === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in payment link slug.' });
      return true;
    }
    const slug = decodedSlug.trim().toLowerCase();
    const link = store.getPaymentLinkBySlug(slug);
    const expired = link?.expiresAt ? Date.parse(link.expiresAt) <= Date.now() : false;
    const exhausted =
      link?.maxUses !== null && link?.maxUses !== undefined && link.usesCount >= link.maxUses;
    if (!link || !link.active || expired || exhausted) {
      sendJson(res, 404, { error: 'Payment link not found or no longer active.' });
      return true;
    }
    const catalog = await listPublicStorefrontProducts();
    const bySku = new Map(catalog.map((p) => [p.sku, p]));
    const resolvedItems = link.items
      .map((it) => {
        const prod = bySku.get(it.sku);
        if (!prod) return null;
        return {
          sku: prod.sku,
          name: prod.name,
          quantity: it.quantity,
          unitPrice: prod.price,
          inStock: prod.inStock,
        };
      })
      .filter(Boolean);
    sendJson(res, 200, {
      paymentLink: {
        slug: link.slug,
        title: link.title,
        description: link.description,
        couponCode: link.couponCode,
        currency: sf.currency,
        items: resolvedItems,
      },
    });
    return true;
  }

  const storefrontReviewsMatch = pathname.match(/^\/api\/storefront\/products\/([^/]+)\/reviews$/);
  if (method === 'GET' && storefrontReviewsMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const decodedSku = safeDecodeParam(storefrontReviewsMatch[1]);
    if (decodedSku === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in SKU parameter.' });
      return true;
    }
    const sku = decodedSku.trim();
    const products = await listPublicStorefrontProducts();
    const found = products.find((p) => p.sku === sku) || null;
    if (!found) {
      sendJson(res, 404, { error: 'Product not found.' });
      return true;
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
          r?.productId === found.productId && String(r?.status || '').toLowerCase() === 'approved',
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
    sendJson(res, 200, {
      sku: found.sku,
      productId: found.productId,
      averageRating: Number(summary?.averageRating || 0),
      totalReviews: Number(summary?.totalReviews || reviews.length),
      ratingDistribution: summary?.ratingDistribution || [0, 0, 0, 0, 0],
      reviews,
    });
    return true;
  }

  if (method === 'POST' && storefrontReviewsMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-checkout', 10)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    if (!checkCommerceWriteGuards(res)) return true;
    if (!commerce?.reviews || !commerce?.customers) {
      sendJson(res, 503, { error: 'Commerce reviews unavailable.' });
      return true;
    }
    const decodedSku = safeDecodeParam(storefrontReviewsMatch[1]);
    if (decodedSku === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in SKU parameter.' });
      return true;
    }
    const sku = decodedSku.trim();
    const products = await listPublicStorefrontProducts();
    const found = products.find((p) => p.sku === sku) || null;
    if (!found) {
      sendJson(res, 404, { error: 'Product not found.' });
      return true;
    }
    const body = await readJsonBody(req);
    const email = typeof body.email === 'string' ? body.email.trim().toLowerCase() : '';
    const rating = Number.parseInt(String(body.rating ?? 0), 10);
    const title = typeof body.title === 'string' ? body.title.trim().slice(0, 120) : '';
    const reviewBody = typeof body.body === 'string' ? body.body.trim().slice(0, 2000) : '';
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
      sendJson(res, 400, { error: 'A valid reviewer email is required.' });
      return true;
    }
    if (!Number.isInteger(rating) || rating < 1 || rating > 5) {
      sendJson(res, 400, { error: 'Rating must be an integer between 1 and 5.' });
      return true;
    }
    if (!title) {
      sendJson(res, 400, { error: 'Review title is required.' });
      return true;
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
    sendJson(res, 201, {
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
    return true;
  }

  if (method === 'GET' && pathname === '/api/storefront/loyalty') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const ref = String(url.searchParams.get('orderNumber') || '').trim();
    const emailParam = String(url.searchParams.get('email') || '')
      .trim()
      .toLowerCase();
    if (!ref || !emailParam) {
      sendJson(res, 400, {
        error: 'Both orderNumber and email query parameters are required.',
      });
      return true;
    }
    const allOrders = await safeCommerceList(() => commerce?.orders?.list?.());
    const order = allOrders.find((o) => o?.orderNumber === ref || o?.id === ref) || null;
    if (!order || !order.customerId) {
      sendJson(res, 404, { error: 'Order not found.' });
      return true;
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
    if (bufA.length === 0 || bufA.length !== bufB.length || !crypto.timingSafeEqual(bufA, bufB)) {
      sendJson(res, 404, { error: 'Order not found.' });
      return true;
    }

    const programs = await safeCommerceList(() => commerce?.loyalty?.listPrograms?.());
    const activeProg =
      programs.find((p) => String(p?.status || '').toLowerCase() === 'active') || null;
    if (!activeProg || typeof commerce?.loyalty?.getAccountByCustomer !== 'function') {
      sendJson(res, 200, { enrolled: false, programName: null, pointsBalance: 0 });
      return true;
    }
    const acct = await commerce.loyalty
      .getAccountByCustomer(customer.id, activeProg.id)
      .catch(() => null);
    if (!acct) {
      sendJson(res, 200, {
        enrolled: false,
        programName: activeProg.name,
        pointsBalance: 0,
        lifetimePoints: 0,
        tier: null,
      });
      return true;
    }
    sendJson(res, 200, {
      enrolled: true,
      programName: activeProg.name,
      pointsPerDollar: Number(activeProg.pointsPerDollar || 0),
      pointsBalance: Number(acct.pointsBalance || 0),
      lifetimePoints: Number(acct.lifetimePoints || 0),
      tier: acct.tier || 'bronze',
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/storefront/carts/sync') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 40)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    if (!checkCommerceWriteGuards(res)) return true;
    if (!commerce?.carts) {
      sendJson(res, 503, { error: 'Commerce carts unavailable.' });
      return true;
    }
    const body = await readJsonBody(req);
    const email = typeof body.email === 'string' ? body.email.trim().toLowerCase() : '';
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email) || email.length > 160) {
      sendJson(res, 400, { error: 'A valid customer email is required to sync cart.' });
      return true;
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
      sendJson(res, 200, {
        success: true,
        cartId: updatedCart.id,
        cartNumber: updatedCart.cartNumber || null,
        itemCount: updatedCart.itemCount ?? resolved.quote.items.length,
        subtotal: String(updatedCart.subtotalExact ?? resolved.quote.subtotal),
        currency: resolved.quote.currency,
      });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/storefront/quote') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const body = await readJsonBody(req);
    const fulfillmentMethod =
      String(body.fulfillmentMethod ?? body.fulfillment_method ?? 'shipping')
        .trim()
        .toLowerCase() === 'pickup'
        ? 'pickup'
        : 'shipping';
    try {
      const resolved = await resolveStorefrontQuote({
        items: body.items,
        couponCode: body.couponCode ?? body.coupon_code ?? null,
        giftCardCode: body.giftCardCode ?? body.gift_card_code ?? null,
        shippingCountry: body.shippingCountry ?? body.shipping_country ?? null,
        shippingRegion: body.shippingRegion ?? body.shipping_region ?? null,
        shippingMethod: body.shippingMethod ?? body.shipping_method ?? null,
        buyerTaxId: body.buyerTaxId ?? body.buyer_tax_id ?? null,
        inPerson: Boolean(body.inPerson) || fulfillmentMethod === 'pickup',
      });
      sendJson(res, 200, {
        fulfillmentMethod,
        quote: resolved.quote,
        outOfStock: resolved.outOfStock,
        couponWarning: resolved.couponWarning,
        giftCardWarning: resolved.giftCardWarning,
      });
    } catch (err) {
      sendJson(res, err.statusCode || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/storefront/checkout') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-checkout', 15)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    if (!sf.checkoutEnabled) {
      sendJson(res, 403, { error: 'Public checkout is currently disabled.' });
      return true;
    }
    if (!allowApply) {
      sendJson(res, 403, {
        error: 'Server is running in preview-only mode. Restart with --apply to accept orders.',
        previewOnly: true,
      });
      return true;
    }
    if (store.getOperatorPolicy().maintenanceMode) {
      sendJson(res, 503, {
        error: 'Store is temporarily in maintenance mode. Please try again shortly.',
        maintenanceMode: true,
      });
      return true;
    }
    if (!commerce) {
      sendJson(res, 503, { error: 'Commerce store unavailable.' });
      return true;
    }

    const body = await readJsonBody(req);
    const email = typeof body.email === 'string' ? body.email.trim().toLowerCase() : '';
    const firstName = typeof body.firstName === 'string' ? body.firstName.trim() : '';
    const lastName = typeof body.lastName === 'string' ? body.lastName.trim() : '';
    const shippingAddress =
      typeof body.shippingAddress === 'string' ? body.shippingAddress.trim() : '';
    const shippingCountry = body.shippingCountry ?? body.shipping_country ?? null;
    const shippingRegion = body.shippingRegion ?? body.shipping_region ?? null;
    const shippingMethod = body.shippingMethod ?? body.shipping_method ?? null;
    const fulfillmentMethod =
      String(body.fulfillmentMethod ?? body.fulfillment_method ?? 'shipping')
        .trim()
        .toLowerCase() === 'pickup'
        ? 'pickup'
        : 'shipping';
    const couponCodeInput = body.couponCode ?? body.coupon_code ?? null;
    const giftCardCodeInput = body.giftCardCode ?? body.gift_card_code ?? null;
    const buyerTaxIdInput =
      typeof (body.buyerTaxId ?? body.buyer_tax_id) === 'string'
        ? String(body.buyerTaxId ?? body.buyer_tax_id)
            .trim()
            .toUpperCase()
            .slice(0, 64)
        : null;
    const enabledMethods =
      Array.isArray(sf.paymentMethods) && sf.paymentMethods.length > 0
        ? sf.paymentMethods
        : [sf.paymentMode || 'invoice'];
    const rawPayMethod = body.paymentMethod ?? body.payment_method ?? null;
    const selectedPaymentMethod = rawPayMethod
      ? String(rawPayMethod).trim().toLowerCase()
      : sf.paymentMode || enabledMethods[0] || 'invoice';
    if (rawPayMethod && !enabledMethods.includes(selectedPaymentMethod)) {
      sendJson(res, 400, {
        error: `Payment method "${selectedPaymentMethod}" is not enabled on this storefront. Allowed: ${enabledMethods.join(', ')}.`,
      });
      return true;
    }
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email) || email.length > 160) {
      sendJson(res, 400, { error: 'A valid customer email is required.' });
      return true;
    }
    if (!firstName || !lastName) {
      sendJson(res, 400, { error: 'Customer firstName and lastName are required.' });
      return true;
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
              shippingCountry,
              shippingRegion,
              shippingMethod,
              fulfillmentMethod,
              couponCode: couponCodeInput,
              giftCardCode: giftCardCodeInput,
              paymentMethod: selectedPaymentMethod,
              buyerTaxId: buyerTaxIdInput,
              items: body.items,
            }),
          )
          .digest('hex')
      : null;

    const usedPayLink =
      typeof body.paymentLinkSlug === 'string' ? body.paymentLinkSlug.trim().toLowerCase() : '';
    if (usedPayLink) {
      const link = store.getPaymentLinkBySlug(usedPayLink);
      if (!link) {
        sendJson(res, 404, { error: `Payment link not found: ${usedPayLink}` });
        return true;
      }
      const linkExpired = link.expiresAt ? Date.parse(link.expiresAt) <= Date.now() : false;
      const linkExhausted = link.maxUses !== null && link.usesCount >= link.maxUses;
      if (!link.active || linkExpired || linkExhausted) {
        sendJson(res, 410, {
          error: !link.active
            ? 'This payment link is inactive.'
            : linkExpired
              ? 'This payment link has expired.'
              : 'This payment link has reached its maximum number of uses.',
        });
        return true;
      }
    }

    let idempotencyClaimed = false;
    let idempotencySaved = false;
    if (idempotencyKey) {
      const claim = store.claimStorefrontIdempotency(idempotencyKey, requestHash);
      if (!claim.claimed && claim.existing) {
        if (claim.existing.requestHash !== requestHash) {
          sendJson(res, 409, {
            error: 'Idempotency-Key was already used with a different checkout payload.',
          });
          return true;
        }
        if (claim.existing.inFlight) {
          sendJson(res, 409, {
            error: 'A checkout request with this Idempotency-Key is already in progress.',
          });
          return true;
        }
        sendJson(res, claim.existing.statusCode, claim.existing.payload, {
          'X-Idempotent-Replay': 'true',
        });
        return true;
      }
      idempotencyClaimed = claim.claimed;
    }

    const releaseClaimIfUnsaved = () => {
      if (idempotencyClaimed && !idempotencySaved && idempotencyKey) {
        store.releaseStorefrontIdempotency(idempotencyKey, requestHash);
        idempotencyClaimed = false;
      }
    };

    try {
      const resolved = await resolveStorefrontQuote({
        items: body.items,
        couponCode: couponCodeInput,
        giftCardCode: giftCardCodeInput,
        shippingCountry,
        shippingRegion,
        shippingMethod,
        buyerTaxId: buyerTaxIdInput,
        inPerson: fulfillmentMethod === 'pickup',
      });
      if (resolved.outOfStock.length > 0) {
        releaseClaimIfUnsaved();
        sendJson(res, 409, {
          error: 'Insufficient inventory for one or more requested items.',
          outOfStock: resolved.outOfStock,
        });
        return true;
      }
      const dueScaled = parseDecimalToScaled(resolved.quote.amountDue, 'amountDue');
      if (selectedPaymentMethod === 'cod' && sf.codMaxAmount) {
        const capCheck = parseDecimalToScaled(sf.codMaxAmount, 'codMaxAmount');
        if (dueScaled > capCheck) {
          releaseClaimIfUnsaved();
          sendJson(res, 400, {
            error: `Cash on Delivery is capped at ${resolved.quote.currency} ${sf.codMaxAmount}.`,
          });
          return true;
        }
      }
      if (selectedPaymentMethod === 'stripe_checkout' && dueScaled > 0n && !stripeSecretKey) {
        releaseClaimIfUnsaved();
        sendJson(res, 503, {
          error:
            'Stripe Checkout is enabled on this storefront, but STATESET_STRIPE_SECRET_KEY is not configured.',
        });
        return true;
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
      const resolvedShippingMethodName =
        resolved.quote.shippingMethod?.name ||
        (typeof shippingMethod === 'string' && shippingMethod.trim()
          ? shippingMethod.trim()
          : undefined);
      const structuredShippingAddress =
        body.shippingAddress &&
        typeof body.shippingAddress === 'object' &&
        typeof body.shippingAddress.line1 === 'string' &&
        typeof body.shippingAddress.city === 'string' &&
        typeof body.shippingAddress.postalCode === 'string' &&
        typeof body.shippingAddress.country === 'string'
          ? body.shippingAddress
          : undefined;
      const orderNotes = shippingAddress ? `Shipping address: ${shippingAddress}` : undefined;
      const order =
        typeof commerce.orders.createExact === 'function'
          ? await commerce.orders.createExact({
              customerId: customer.id,
              items: orderItems,
              currency: resolved.quote.currency,
              stockPolicy: 'reject_if_insufficient',
              ...(resolvedShippingMethodName ? { shippingMethod: resolvedShippingMethodName } : {}),
              ...(structuredShippingAddress ? { shippingAddress: structuredShippingAddress } : {}),
              ...(orderNotes ? { notes: orderNotes } : {}),
            })
          : await commerce.orders.create({
              customerId: customer.id,
              items: orderItems.map((it) => ({ ...it, unitPrice: Number(it.unitPrice) })),
              currency: resolved.quote.currency,
              stockPolicy: 'reject_if_insufficient',
              ...(resolvedShippingMethodName ? { shippingMethod: resolvedShippingMethodName } : {}),
              ...(structuredShippingAddress ? { shippingAddress: structuredShippingAddress } : {}),
              ...(orderNotes ? { notes: orderNotes } : {}),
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
          `Storefront checkout ${orderRef}`,
        );
        giftCardRedemption = {
          code: resolved.giftCard.code,
          amountApplied: resolved.quote.appliedGiftCard.appliedAmount,
          balanceAfter: String(tx?.balanceAfter ?? resolved.quote.appliedGiftCard.remainingBalance),
          transactionId: tx?.id || null,
        };
      }

      let payment = {
        provider: selectedPaymentMethod,
        amountDue: resolved.quote.amountDue,
        currency: resolved.quote.currency,
        checkoutUrl: null,
        sessionId: null,
      };
      const origin = getOrigin(req);
      if (selectedPaymentMethod === 'stripe_checkout' && dueScaled > 0n) {
        try {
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
        } catch (stripeErr) {
          // Best-effort compensation so a Stripe session error never leaves an unpaid order or drained gift card.
          if (giftCardRedemption && typeof commerce.giftCards?.refund === 'function') {
            await commerce.giftCards
              .refund(resolved.giftCard.id, giftCardRedemption.amountApplied, order.id)
              .catch(() => undefined);
          }
          if (typeof commerce.orders?.cancel === 'function') {
            await commerce.orders.cancel(order.id).catch(() => undefined);
          }
          throw stripeErr;
        }
      } else if (dueScaled > 0n && selectedPaymentMethod !== 'invoice') {
        payment = buildZeroSaasPaymentInstruction({
          paymentMethod: selectedPaymentMethod,
          amountDue: resolved.quote.amountDue,
          currency: resolved.quote.currency,
          orderRef,
          storeName: sf.storeName || meta.serverName,
          bankPaymentConfig: sf.bankPaymentConfig,
          invoiceTermsDays: sf.invoiceTermsDays,
        });
      }

      // Record promotion/coupon usage so maxUses limits are enforced across checkouts.
      if (
        resolved.promotion?.id &&
        parseDecimalToScaled(resolved.quote.discountAmount || '0', 'discount') > 0n &&
        typeof commerce.promotions?.recordUsage === 'function'
      ) {
        await commerce.promotions
          .recordUsage(
            resolved.promotion.id,
            resolved.coupon?.id || null,
            customer.id,
            order.id,
            null,
            resolved.quote.discountAmount,
            resolved.quote.currency,
          )
          .catch(() => undefined);
      }

      let loyaltyAward = null;
      const deferLoyaltyUntilPayment =
        selectedPaymentMethod === 'stripe_checkout' && dueScaled > 0n;
      if (!deferLoyaltyUntilPayment && typeof commerce.loyalty?.listPrograms === 'function') {
        try {
          const programs = await safeCommerceList(() => commerce.loyalty.listPrograms());
          const activeProg = programs.find(
            (p) =>
              String(p?.status || '').toLowerCase() === 'active' &&
              Number(p?.pointsPerDollar || 0) > 0,
          );
          if (activeProg) {
            const wholeUnits = parseDecimalToScaled(resolved.quote.total, 'total') / 10_000n;
            const earnedBig = wholeUnits * BigInt(Math.floor(Number(activeProg.pointsPerDollar)));
            const pointsEarned = Number(earnedBig > 1_000_000_000n ? 1_000_000_000n : earnedBig);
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
          // Best-effort loyalty earn.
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

      let pickupInfo = null;
      if (fulfillmentMethod === 'pickup') {
        const createdPickup = store.createStorefrontPickup({
          orderId: order.id,
          orderNumber: orderRef,
          customerEmail: email,
          customerName: `${firstName} ${lastName}`.trim(),
          locationNote: typeof body.pickupNote === 'string' ? body.pickupNote : null,
        });
        pickupInfo = {
          ...createdPickup,
          qrSvg: renderQrSvg(createdPickup.pickupQrPayload, {
            size: 180,
            label: 'In-Store Pickup Verification QR',
          }),
        };
      }

      // Automatic transactional Order Confirmation email
      if (emailService) {
        const emailCfg = emailService.getResolvedConfig();
        if (emailCfg.autoOrderConfirm) {
          const rendered = renderOrderConfirmationEmail({
            storeName: sf.storeName || meta.serverName,
            accentColor: sf.accentColor,
            orderNumber: orderRef,
            customerName: `${firstName} ${lastName}`.trim(),
            currency: resolved.quote.currency,
            items: resolved.quote.items,
            subtotal: resolved.quote.subtotal,
            discountAmount: resolved.quote.discountAmount,
            shippingAmount: resolved.quote.shippingAmount,
            taxAmount: resolved.quote.taxAmount,
            total: resolved.quote.total,
            receiptUrl: `${origin}${receiptUrl}`,
            receiptDigest,
          });
          await emailService
            .send({
              to: email,
              subject: rendered.subject,
              html: rendered.html,
              text: rendered.text,
              template: 'order_confirmation',
              metadata: { orderId: order.id, orderNumber: orderRef, source: 'storefront' },
            })
            .catch(() => undefined);
        }
      }

      eventBus.publish('commerce.order.created', {
        order_id: order.id,
        order_number: order.orderNumber || null,
        source: 'storefront',
        customer_email: email,
        items: resolved.quote.items.map((it) => ({ sku: it.sku, quantity: it.quantity })),
        total: resolved.quote.total,
        amount_due: resolved.quote.amountDue,
        gift_card_applied: resolved.quote.giftCardApplied,
        payment_provider: payment.provider,
        currency: resolved.quote.currency,
        coupon_code: resolved.quote.appliedPromotion?.code || null,
        fulfillment_method: fulfillmentMethod,
        pickup_code: pickupInfo?.pickupCode || null,
        shipping_address: shippingAddress || null,
        receipt_digest: receiptDigest,
        actor: `storefront:${email}`,
      });

      const complianceInfo = {
        sellerTaxId: sf.compliance?.taxIdNumber || null,
        taxIdLabel: sf.compliance?.taxIdLabel || 'Tax ID',
        buyerTaxId: buyerTaxIdInput || null,
        reverseChargeApplied: Boolean(resolved.reverseChargeApplied),
        zatcaQrBase64:
          sf.compliance?.enableZatcaQr || sf.compliance?.sellerCountry === 'SA'
            ? buildZatcaPhase1TlvBase64({
                sellerName: sf.storeName || meta.serverName,
                vatNumber: sf.compliance?.taxIdNumber || '',
                timestampIso: createdAt,
                totalWithVat: resolved.quote.total,
                vatTotal: resolved.quote.taxAmount,
              })
            : null,
        indiaGstBreakdown:
          sf.compliance?.sellerCountry === 'IN' ||
          String(shippingCountry || '').toUpperCase() === 'IN'
            ? computeIndiaGstBreakdown({
                taxAmount: resolved.quote.taxAmount,
                rateBps: resolved.quote.taxRateBps,
                sellerState: sf.compliance?.sellerState || null,
                buyerState: shippingRegion || null,
                currency: resolved.quote.currency,
              })
            : null,
      };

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
        fulfillmentMethod,
        pickup: pickupInfo,
        giftCard: giftCardRedemption,
        loyalty: loyaltyAward,
        payment,
        compliance: complianceInfo,
        receiptDigest,
        receiptUrl,
        trackingUrl,
      };

      if (idempotencyKey && requestHash) {
        store.saveStorefrontIdempotency(idempotencyKey, requestHash, 201, responsePayload);
        idempotencySaved = true;
      }

      if (usedPayLink) {
        store.recordPaymentLinkUse(usedPayLink);
      }

      sendJson(res, 201, responsePayload);
    } catch (err) {
      releaseClaimIfUnsaved();
      const message = err instanceof Error ? err.message : String(err);
      const status =
        err?.statusCode ||
        (/insufficient.*(stock|inventory)|out of stock/i.test(message) ? 409 : 400);
      sendJson(res, status, {
        error: message,
      });
    }
    return true;
  }

  const storefrontReturnMatch = pathname.match(/^\/api\/storefront\/orders\/([^/]+)\/return$/);
  if (method === 'POST' && storefrontReturnMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-checkout', 10)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    if (!checkCommerceWriteGuards(res)) return true;
    if (!commerce?.orders || !commerce?.returns) {
      sendJson(res, 503, { error: 'Commerce store unavailable.' });
      return true;
    }
    const decodedRef = safeDecodeParam(storefrontReturnMatch[1]);
    if (decodedRef === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in order reference.' });
      return true;
    }
    const ref = decodedRef.trim();
    const body = await readJsonBody(req);
    const emailParam = String(body.email || '')
      .trim()
      .toLowerCase();
    const rawReason = String(body.reason || '').trim();
    if (!ref || !emailParam || !rawReason) {
      sendJson(res, 400, {
        error: 'Order reference, customer email, and return reason are required.',
      });
      return true;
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
      sendJson(res, 404, { error: 'Order not found.' });
      return true;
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
    if (bufA.length === 0 || bufA.length !== bufB.length || !crypto.timingSafeEqual(bufA, bufB)) {
      sendJson(res, 404, { error: 'Order not found.' });
      return true;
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
      if (emailService && emailService.getResolvedConfig().autoReturnNotice) {
        const rendered = renderReturnUpdateEmail({
          storeName: sf.storeName || meta.serverName,
          accentColor: sf.accentColor,
          orderNumber: orderRef,
          customerName: customer?.firstName || 'Customer',
          returnId: createdReturn.id,
          status: createdReturn.status || 'requested',
          reason: rawReason.slice(0, 200),
        });
        await emailService
          .send({
            to: emailParam,
            subject: rendered.subject,
            html: rendered.html,
            text: rendered.text,
            template: 'return_requested',
            metadata: { returnId: createdReturn.id, orderId: order.id },
          })
          .catch(() => undefined);
      }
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
      sendJson(res, 201, {
        success: true,
        returnRequest: createdReturn,
        escalationId: esc.id,
      });
    } catch (err) {
      sendJson(res, err?.details?.httpStatus || 400, {
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  const storefrontReceiptMatch = pathname.match(/^\/api\/storefront\/orders\/([^/]+)\/receipt$/);
  if (method === 'GET' && storefrontReceiptMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    if (!commerce?.orders) {
      sendJson(res, 503, { error: 'Commerce store unavailable.' });
      return true;
    }
    const decodedRef = safeDecodeParam(storefrontReceiptMatch[1]);
    if (decodedRef === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in order reference.' });
      return true;
    }
    const ref = decodedRef.trim();
    const emailParam = String(url.searchParams.get('email') || '')
      .trim()
      .toLowerCase();
    if (!ref || !emailParam) {
      sendJson(res, 400, {
        error: 'Both order reference and email query are required.',
      });
      return true;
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
      sendJson(res, 404, { error: 'Order not found.' });
      return true;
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
    if (bufA.length === 0 || bufA.length !== bufB.length || !crypto.timingSafeEqual(bufA, bufB)) {
      sendJson(res, 404, { error: 'Order not found.' });
      return true;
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
    const totalScaled = parseDecimalToScaled(receipt.totalAmount, 'receiptTotal');
    const taxBps = Math.max(
      0,
      Math.min(5000, Number.parseInt(String(sf.taxRateBps || 0), 10) || 0),
    );
    const taxScaled =
      taxBps > 0
        ? sf.pricesIncludeTax
          ? (totalScaled * BigInt(taxBps) + (10_000n + BigInt(taxBps)) / 2n) /
            (10_000n + BigInt(taxBps))
          : (totalScaled * BigInt(taxBps) + 5_000n) / 10_000n
        : 0n;
    const taxAmountStr = formatScaledDecimal(taxScaled, currencyMinorDecimals(receipt.currency));
    const receiptCompliance = sf.compliance
      ? {
          taxIdNumber: sf.compliance.taxIdNumber || null,
          taxIdLabel: sf.compliance.taxIdLabel || 'Tax ID',
          indiaGstBreakdown:
            sf.compliance.sellerCountry === 'IN' && taxScaled > 0n
              ? computeIndiaGstBreakdown({
                  taxAmount: taxAmountStr,
                  sellerState: sf.compliance.sellerState || 'MH',
                  buyerState:
                    url.searchParams.get('buyerState') || sf.compliance.sellerState || 'MH',
                  currency: receipt.currency,
                })
              : null,
          zatcaQrBase64:
            sf.compliance.enableZatcaQr || sf.compliance.sellerCountry === 'SA'
              ? buildZatcaPhase1TlvBase64({
                  sellerName: sf.storeName || meta.serverName,
                  vatNumber: sf.compliance.taxIdNumber || '',
                  timestampIso: receipt.createdAt || new Date().toISOString(),
                  totalWithVat: receipt.totalAmount,
                  vatTotal: taxAmountStr,
                })
              : null,
        }
      : null;
    const pickup = store.getStorefrontPickupByOrder(order.id);
    if (url.searchParams.get('format') === 'json') {
      sendJson(res, 200, {
        receipt,
        receiptDigest: digest,
        compliance: receiptCompliance,
        pickup,
      });
      return true;
    }
    const layout = url.searchParams.get('layout') === 'thermal' ? 'thermal' : 'a4';
    const { html, csp } = renderPrintableOrderReceiptHtml({
      storeName: sf.storeName || meta.serverName,
      accentColor: sf.accentColor,
      supportEmail: sf.supportEmail,
      receipt,
      digest,
      layout,
      pickup,
      taxSummary:
        taxBps > 0
          ? {
              label: sf.pricesIncludeTax
                ? `Includes Tax (${(taxBps / 100).toFixed(2)}%)`
                : `Tax (${(taxBps / 100).toFixed(2)}%)`,
              amount: taxAmountStr,
            }
          : null,
      compliance: receiptCompliance,
    });
    res.writeHead(200, {
      'Content-Type': 'text/html; charset=utf-8',
      'Cache-Control': 'no-store',
      'Content-Security-Policy': csp,
      ...SECURITY_HEADERS,
    });
    res.end(html);
    return true;
  }

  const storefrontOrderMatch = pathname.match(/^\/api\/storefront\/orders\/([^/]+)$/);
  if (method === 'GET' && storefrontOrderMatch) {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 60)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    if (!commerce?.orders) {
      sendJson(res, 503, { error: 'Commerce store unavailable.' });
      return true;
    }
    const decodedRef = safeDecodeParam(storefrontOrderMatch[1]);
    if (decodedRef === null) {
      sendJson(res, 400, { error: 'Malformed URL encoding in order reference.' });
      return true;
    }
    const ref = decodedRef.trim();
    const emailParam = String(url.searchParams.get('email') || '')
      .trim()
      .toLowerCase();
    if (!ref || !emailParam) {
      sendJson(res, 400, {
        error: 'Both order reference and email query are required.',
      });
      return true;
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
      sendJson(res, 404, { error: 'Order not found.' });
      return true;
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
    if (bufA.length === 0 || bufA.length !== bufB.length || !crypto.timingSafeEqual(bufA, bufB)) {
      sendJson(res, 404, { error: 'Order not found.' });
      return true;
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

    sendJson(res, 200, {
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
    return true;
  }

  // ------------------------------------------------------------------------
  // Public Storefront Subscription Plans & Self-Service Signup
  // ------------------------------------------------------------------------
  if (method === 'GET' && pathname === '/api/storefront/plans') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-read', 120)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    const subsApi =
      typeof commerce?.subscriptions === 'function'
        ? commerce.subscriptions()
        : commerce?.subscriptions || null;
    const allPlans =
      subsApi && typeof subsApi.listPlans === 'function'
        ? await safeCommerceList(() => subsApi.listPlans())
        : [];
    const activePlans = allPlans
      .filter((p) => String(p?.status || 'active').toLowerCase() === 'active')
      .map((p) => ({
        id: p.id,
        code: p.code || null,
        name: p.name || 'Subscription Plan',
        description: p.description || '',
        price: String(p.priceExact ?? p.price ?? '0.00'),
        currency: String(p.currency || sf.currency || 'USD').toUpperCase(),
        billingInterval: String(p.billingInterval || 'monthly').toLowerCase(),
        trialDays: Number(p.trialDays || 0),
      }));
    sendJson(res, 200, {
      plans: activePlans,
      total: activePlans.length,
      currency: sf.currency,
      checkoutAvailable: Boolean(allowApply && sf.checkoutEnabled),
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/storefront/subscriptions') {
    if (!checkPublicStorefrontRateLimit(req, res, 'sf-checkout', 15)) return true;
    const sf = store.getStorefrontConfig();
    if (!sf.enabled) {
      sendJson(res, 404, { error: 'Public storefront is disabled on this server.' });
      return true;
    }
    if (!sf.checkoutEnabled) {
      sendJson(res, 403, { error: 'Storefront checkout is currently paused.' });
      return true;
    }
    if (!checkCommerceWriteGuards(res)) return true;
    const subsApi =
      typeof commerce?.subscriptions === 'function'
        ? commerce.subscriptions()
        : commerce?.subscriptions || null;
    if (!commerce?.customers || !subsApi || typeof subsApi.subscribe !== 'function') {
      sendJson(res, 503, { error: 'Subscriptions engine is unavailable on this server.' });
      return true;
    }

    const body = await readJsonBody(req);
    const planId = String(body.planId || '').trim();
    const email = String(body.email || '')
      .trim()
      .toLowerCase();
    const firstName = String(body.firstName || '').trim() || email.split('@')[0] || 'Subscriber';
    const lastName = String(body.lastName || '').trim() || 'Member';
    if (!planId) {
      sendJson(res, 400, { error: 'planId is required.' });
      return true;
    }
    if (!email || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
      sendJson(res, 400, { error: 'A valid customer email is required.' });
      return true;
    }

    const rawIdemHeader = req.headers['idempotency-key'];
    const idempotencyKey =
      typeof rawIdemHeader === 'string' && rawIdemHeader.trim()
        ? `sub:${rawIdemHeader.trim().slice(0, 128)}`
        : null;
    const requestHash = idempotencyKey
      ? crypto.createHash('sha256').update(JSON.stringify({ planId, email })).digest('hex')
      : null;
    if (idempotencyKey) {
      const existing = store.getStorefrontIdempotency(idempotencyKey);
      if (existing) {
        if (existing.requestHash !== requestHash) {
          sendJson(res, 409, {
            error: 'Idempotency-Key was already used with a different subscription request.',
          });
          return true;
        }
        sendJson(
          res,
          existing.statusCode,
          { ...existing.payload, idempotentReplay: true },
          { 'X-Idempotent-Replay': 'true' },
        );
        return true;
      }
    }

    const allPlans =
      typeof subsApi.listPlans === 'function'
        ? await safeCommerceList(() => subsApi.listPlans())
        : [];
    const targetPlan = allPlans.find(
      (p) =>
        (p?.id === planId || p?.code === planId) &&
        String(p?.status || 'active').toLowerCase() === 'active',
    );
    if (!targetPlan) {
      sendJson(res, 404, { error: 'Active subscription plan not found.' });
      return true;
    }

    try {
      const customers = await safeCommerceList(() => commerce.customers.list());
      let customer = customers.find((c) => String(c?.email || '').toLowerCase() === email) || null;
      if (!customer) {
        customer = await commerce.customers.create({
          email,
          firstName,
          lastName,
        });
      }
      const subscription = await subsApi.subscribe({
        customerId: customer.id,
        planId: targetPlan.id,
      });
      const planPrice = String(targetPlan.priceExact ?? targetPlan.price ?? '0.00');
      const planCurrency = String(targetPlan.currency || sf.currency || 'USD').toUpperCase();
      const planInterval = String(targetPlan.billingInterval || 'monthly').toLowerCase();

      if (emailService && emailService.getResolvedConfig().autoOrderConfirm) {
        const rendered = renderSubscriptionWelcomeEmail({
          storeName: sf.storeName || meta.serverName,
          accentColor: sf.accentColor,
          customerName: `${firstName} ${lastName}`.trim(),
          planName: targetPlan.name,
          price: planPrice,
          currency: planCurrency,
          billingInterval: planInterval,
          subscriptionId: subscription.id,
          accountUrl: `${getOrigin(req)}/shop`,
        });
        await emailService
          .send({
            to: email,
            subject: rendered.subject,
            html: rendered.html,
            text: rendered.text,
            template: 'subscription_welcome',
            metadata: { subscriptionId: subscription.id, planId: targetPlan.id },
          })
          .catch(() => undefined);
      }

      eventBus.publish('storefront.subscription.created', {
        subscription_id: subscription.id,
        plan_id: targetPlan.id,
        plan_name: targetPlan.name,
        customer_email: email,
        actor: `storefront:${email}`,
      });
      const payload = {
        success: true,
        subscription,
        plan: {
          id: targetPlan.id,
          name: targetPlan.name,
          price: planPrice,
          currency: planCurrency,
          billingInterval: planInterval,
        },
        customer: {
          id: customer.id,
          email,
        },
      };
      if (idempotencyKey && requestHash) {
        store.saveStorefrontIdempotency(idempotencyKey, requestHash, 201, payload);
      }
      sendJson(res, 201, payload);
    } catch (err) {
      sendJson(res, 400, { error: err instanceof Error ? err.message : String(err) });
    }
    return true;
  }

  return false;
}
