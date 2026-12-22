/**
 * Zero-dependency, CSP-hardened Public Storefront Web App (`GET /shop`).
 *
 * Renders a fast, responsive, internationalized storefront backed directly by
 * `/api/storefront/*` (live SQLite catalog, real-time stock, promo codes,
 * exact-decimal tax & shipping, governed checkout, and privacy-safe order tracking).
 */

import crypto from 'node:crypto';
import { SUPPORTED_STOREFRONT_LANGS, resolveStorefrontLanguage } from './storefront-i18n.js';
import { buildStorefrontCatalogJsonLd, serializeSafeJsonLd } from './storefront-seo.js';

function escapeHtml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

export function renderPublicStorefront({
  storeName = 'StateSet Store',
  tagline = 'Direct-to-customer commerce powered by StateSet iCommerce',
  theme = 'modern',
  logoUrl = null,
  announcementText = null,
  accentColor = '#2563eb',
  supportEmail = null,
  locale = 'en-US',
  lang = null,
  origin = '',
  currency = 'USD',
  products = [],
  demoGlobal = false,
  activeRegion = null,
} = {}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const i18n = resolveStorefrontLanguage({ lang, locale });
  const L = i18n.labels;
  const safeName = escapeHtml(storeName);
  const safeTagline = escapeHtml(tagline);
  const safeTheme = ['modern', 'editorial', 'minimal', 'bold'].includes(theme) ? theme : 'modern';
  const safeLogo = logoUrl ? escapeHtml(logoUrl) : '';
  const safeAnnouncement = announcementText ? escapeHtml(announcementText) : '';
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || ''))
    ? String(accentColor).toLowerCase()
    : '#2563eb';
  const safeSupport = supportEmail ? escapeHtml(supportEmail) : '';
  const themeCss =
    safeTheme === 'editorial'
      ? 'body { font-family: Georgia, "Times New Roman", serif; } .card { border-radius: 6px; }'
      : safeTheme === 'minimal'
        ? '.card { border-radius: 4px; box-shadow: none; } .banner { letter-spacing: 0.04em; text-transform: uppercase; font-size: 0.78rem; }'
        : safeTheme === 'bold'
          ? '.card { border-width: 2px; border-radius: 18px; } button.primary { text-transform: uppercase; letter-spacing: 0.04em; }'
          : '';
  const cleanOrigin = String(origin || '').replace(/\/+$/, '');
  const canonicalUrl = cleanOrigin ? `${cleanOrigin}/shop` : '/shop';
  const catalogJsonLd = serializeSafeJsonLd(
    buildStorefrontCatalogJsonLd({
      storeName,
      tagline,
      origin: cleanOrigin || 'http://localhost',
      currency,
      products,
    }),
  );
  const langOptionsHtml = SUPPORTED_STOREFRONT_LANGS.map((code) => {
    const label = resolveStorefrontLanguage({ lang: code }).labels.langName;
    const selected = code === i18n.lang ? ' selected' : '';
    return `<option value="${code}"${selected}>${escapeHtml(label)}</option>`;
  }).join('');
  const clientLabelsJson = serializeSafeJsonLd(L);

  const html = `<!doctype html>
<html lang="${escapeHtml(i18n.lang)}" dir="${escapeHtml(i18n.dir)}">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <meta name="theme-color" content="${safeAccent}" />
  <link rel="manifest" href="/shop/manifest.webmanifest" />
  <link rel="icon" type="image/svg+xml" href="/shop/icon.svg" />
  <title>${safeName}</title>
  <meta name="description" content="${safeTagline}" />
  <link rel="canonical" href="${escapeHtml(canonicalUrl)}" />
  <meta property="og:type" content="website" />
  <meta property="og:title" content="${safeName}" />
  <meta property="og:description" content="${safeTagline}" />
  <meta property="og:url" content="${escapeHtml(canonicalUrl)}" />
  <meta name="twitter:card" content="summary" />
  <script type="application/ld+json" nonce="${nonce}">${catalogJsonLd}</script>
  <style nonce="${nonce}">
    :root {
      color-scheme: light dark;
      --bg: #f8fafc;
      --surface: #ffffff;
      --surface-2: #f1f5f9;
      --border: #e2e8f0;
      --text: #0f172a;
      --muted: #64748b;
      --accent: ${safeAccent};
      --ok: #15803d;
      --warn: #b45309;
      --danger: #b91c1c;
    }
    @media (prefers-color-scheme: dark) {
      :root {
        --bg: #0b1120;
        --surface: #111827;
        --surface-2: #1e293b;
        --border: #293548;
        --text: #f8fafc;
        --muted: #94a3b8;
        --ok: #4ade80;
        --warn: #fbbf24;
        --danger: #f87171;
      }
    }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Inter, sans-serif;
      background: var(--bg);
      color: var(--text);
      line-height: 1.5;
    }
    .banner {
      background: var(--accent);
      color: #fff;
      text-align: center;
      padding: 8px 16px;
      font-size: 0.85rem;
      font-weight: 600;
    }
    .wrap { max-width: 1180px; margin: 0 auto; padding: 24px 20px 64px; }
    header {
      display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
      gap: 16px; padding-bottom: 20px; border-bottom: 1px solid var(--border); margin-bottom: 24px;
    }
    h1 { margin: 0; font-size: 1.7rem; letter-spacing: -0.02em; }
    .sub { color: var(--muted); font-size: 0.92rem; margin-top: 2px; }
    .nav { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; }
    .pill {
      display: inline-flex; align-items: center; gap: 6px; padding: 6px 12px;
      border-radius: 999px; border: 1px solid var(--border); background: var(--surface);
      font-size: 0.82rem; font-weight: 600;
    }
    .notice {
      padding: 12px 14px; border-radius: 10px; border: 1px solid var(--border);
      background: var(--surface-2); margin-bottom: 18px; font-size: 0.9rem;
    }
    .notice.warn { border-color: var(--warn); color: var(--warn); }
    .notice.ok { border-color: var(--ok); color: var(--ok); }
    .notice.danger { border-color: var(--danger); color: var(--danger); }
    .layout {
      display: grid; grid-template-columns: minmax(0, 1fr) 360px; gap: 24px; align-items: start;
    }
    @media (max-width: 900px) {
      .layout { grid-template-columns: 1fr; }
    }
    .search-row { display: flex; gap: 10px; margin-bottom: 18px; }
    input, button {
      font: inherit; border-radius: 10px; border: 1px solid var(--border);
      padding: 10px 12px; background: var(--surface); color: var(--text);
    }
    input { width: 100%; }
    button { cursor: pointer; font-weight: 600; white-space: nowrap; }
    button.primary { background: var(--accent); border-color: var(--accent); color: #fff; }
    button.sm { padding: 6px 10px; font-size: 0.82rem; border-radius: 8px; }
    button:disabled { opacity: 0.5; cursor: not-allowed; }
    .grid {
      display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 16px;
    }
    .card {
      background: var(--surface); border: 1px solid var(--border); border-radius: 14px;
      padding: 16px; display: flex; flex-direction: column; gap: 8px;
    }
    .card-title { font-weight: 700; font-size: 1rem; }
    .price { font-size: 1.15rem; font-weight: 700; }
    .meta { font-size: 0.8rem; color: var(--muted); }
    .stock-ok { color: var(--ok); font-weight: 600; font-size: 0.8rem; }
    .stock-low { color: var(--warn); font-weight: 600; font-size: 0.8rem; }
    .stock-out { color: var(--danger); font-weight: 600; font-size: 0.8rem; }
    .bag-card { position: sticky; top: 20px; }
    .line { display: flex; justify-content: space-between; align-items: center; gap: 8px; font-size: 0.9rem; }
    .bag-item {
      padding: 10px 0; border-bottom: 1px solid var(--border);
      display: flex; flex-direction: column; gap: 6px;
    }
    .qty-row { display: flex; align-items: center; gap: 6px; }
    .totals { display: flex; flex-direction: column; gap: 6px; padding-top: 10px; border-top: 1px solid var(--border); }
    .totals .grand { font-size: 1.08rem; font-weight: 700; padding-top: 6px; border-top: 1px solid var(--border); }
    .field { display: flex; flex-direction: column; gap: 4px; }
    .field label { font-size: 0.8rem; color: var(--muted); font-weight: 600; }
    .section-gap { margin-top: 14px; display: flex; flex-direction: column; gap: 10px; }
    .track-box { margin-top: 32px; }
    .hidden { display: none; }
    .card-img { width: 100%; height: 168px; object-fit: cover; border-radius: 10px; border: 1px solid var(--border); background: var(--surface-2); }
    .store-logo { height: 36px; max-width: 140px; object-fit: contain; border-radius: 6px; }
    .brand-row { display: flex; align-items: center; gap: 12px; }
    .demo-bar {
      background: #0f172a; color: #f8fafc; padding: 8px 14px; font-size: 0.78rem;
      display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 6px;
      border-bottom: 1px solid #1e293b;
    }
    .demo-bar button {
      background: #1e293b; color: #e2e8f0; border: 1px solid #334155; border-radius: 999px;
      padding: 4px 10px; font-size: 0.75rem; cursor: pointer;
    }
    .demo-bar button.active { background: var(--accent); border-color: var(--accent); color: #fff; }
    ${themeCss}
    footer {
      margin-top: 40px; padding-top: 16px; border-top: 1px solid var(--border);
      color: var(--muted); font-size: 0.82rem; display: flex; justify-content: space-between; flex-wrap: wrap; gap: 8px;
    }
  </style>
</head>
<body data-theme="${safeTheme}">
  ${
    demoGlobal
      ? `<div id="demo-region-bar" class="demo-bar" role="region" aria-label="Global Demo Region Switcher">
    <span><strong>Global Sandbox:</strong></span>
    ${[
      ['us', 'US (USD)'],
      ['dach', 'DACH (EUR)'],
      ['eu', 'EU (EUR)'],
      ['latam', 'Brazil Pix (BRL)'],
      ['india', 'India UPI+GST (INR)'],
      ['japan', 'Japan (JPY)'],
      ['korea', 'Korea (KRW)'],
      ['china', 'China (CNY)'],
      ['sea', 'SEA PayNow (SGD)'],
      ['mena', 'Saudi ZATCA RTL (SAR)'],
      ['africa', 'Africa (ZAR)'],
      ['australia', 'ANZ (AUD)'],
    ]
      .map(
        ([id, label]) =>
          `<button type="button" data-demo-region="${id}"${activeRegion === id ? ' class="active"' : ''}>${escapeHtml(label)}</button>`,
      )
      .join('')}
  </div>`
      : ''
  }
  <div id="promo-banner" class="banner${safeAnnouncement ? '' : ' hidden'}">${safeAnnouncement}</div>
  <div class="wrap">
    <header>
      <div class="brand-row">
        ${safeLogo ? `<img class="store-logo" src="${safeLogo}" alt="${safeName}" />` : ''}
        <div>
          <h1 id="store-title">${safeName}</h1>
          <div id="store-tagline" class="sub">${safeTagline}</div>
        </div>
      </div>
      <div class="nav">
        <select id="lang-select" class="pill" aria-label="Language">${langOptionsHtml}</select>
        <select id="currency-select" class="pill hidden" aria-label="Display currency"></select>
        <span id="currency-pill" class="pill">${escapeHtml(currency)}</span>
        <span id="bag-pill" class="pill">${escapeHtml(L.bag)} (0)</span>
        <span id="messaging-links" class="nav"></span>
        <button id="account-toggle-btn" class="sm" type="button">My Account</button>
        <button id="track-toggle-btn" class="sm" type="button">${escapeHtml(L.trackOrder)}</button>
      </div>
    </header>

    <div id="status-banner" class="notice warn hidden"></div>

    <div class="layout">
      <section>
        <div class="search-row" style="flex-wrap:wrap">
          <input id="search-input" type="search" placeholder="${escapeHtml(L.searchPlaceholder)}" autocomplete="off" style="flex:1;min-width:180px" />
          <select id="sort-select" class="pill" aria-label="Sort products">
            <option value="featured">Featured</option>
            <option value="price-asc">Price: Low to High</option>
            <option value="price-desc">Price: High to Low</option>
            <option value="rating">Top Rated</option>
          </select>
          <button id="instock-toggle-btn" type="button" class="sm">In Stock Only</button>
          <button id="search-btn" type="button">${escapeHtml(L.search)}</button>
        </div>
        <div id="category-pills" class="search-row hidden" style="flex-wrap:wrap;gap:6px;margin-bottom:14px"></div>
        <div id="catalog-grid" class="grid"></div>
        <div id="plans-section" class="track-box hidden">
          <h2 style="font-size:1.15rem;margin-bottom:8px">Memberships &amp; Subscriptions</h2>
          <div id="plans-msg" class="meta" style="margin-bottom:10px"></div>
          <div class="search-row" style="margin-bottom:12px;flex-wrap:wrap">
            <input id="plan-email-input" type="email" placeholder="Your email to subscribe" style="flex:1;min-width:200px" />
            <input id="plan-name-input" type="text" placeholder="Your name (optional)" style="width:170px" />
          </div>
          <div id="plans-grid" class="grid"></div>
        </div>
      </section>

      <aside class="card bag-card">
        <div class="line">
          <span class="card-title">${escapeHtml(L.yourBag)}</span>
          <button id="clear-bag-btn" class="sm hidden" type="button">${escapeHtml(L.clear)}</button>
        </div>
        <div id="bag-items"></div>

        <div id="coupon-box" class="section-gap hidden">
          <div class="search-row" style="margin-bottom:0">
            <input id="coupon-input" type="text" placeholder="${escapeHtml(L.couponPlaceholder)}" autocomplete="off" />
            <button id="apply-coupon-btn" class="sm" type="button">${escapeHtml(L.apply)}</button>
          </div>
          <div id="coupon-msg" class="meta"></div>
          <div class="search-row" style="margin-bottom:0">
            <input id="giftcard-input" type="text" placeholder="${escapeHtml(L.giftCardPlaceholder)}" autocomplete="off" />
            <button id="check-giftcard-btn" class="sm" type="button">Balance</button>
            <button id="apply-giftcard-btn" class="sm" type="button">${escapeHtml(L.redeem)}</button>
          </div>
          <div id="giftcard-msg" class="meta"></div>
        </div>

        <div id="totals-box" class="totals hidden"></div>

        <form id="checkout-form" class="section-gap hidden">
          <div class="card-title">${escapeHtml(L.checkout)}</div>
          <div class="field">
            <label for="email-input">${escapeHtml(L.email)}</label>
            <input id="email-input" type="email" required placeholder="you@example.com" />
          </div>
          <div id="phone-field" class="field hidden">
            <label for="phone-input">Phone / WhatsApp</label>
            <input id="phone-input" type="tel" placeholder="+971 50 123 4567" />
          </div>
          <div class="search-row" style="margin-bottom:0">
            <div class="field" style="flex:1">
              <label for="first-input">${escapeHtml(L.firstName)}</label>
              <input id="first-input" type="text" required placeholder="Ada" />
            </div>
            <div class="field" style="flex:1">
              <label for="last-input">${escapeHtml(L.lastName)}</label>
              <input id="last-input" type="text" required placeholder="Lovelace" />
            </div>
          </div>
          <div class="field">
            <label for="fulfillment-select">Delivery / Pickup</label>
            <select id="fulfillment-select">
              <option value="shipping">Standard Delivery</option>
              <option value="pickup">In-Store Pickup (Click &amp; Collect · Free)</option>
            </select>
          </div>
          <div id="shipping-address-wrap">
          <div class="field">
            <label for="address-input">${escapeHtml(L.shippingAddress)}</label>
            <input id="address-input" type="text" required placeholder="123 Main St, City, Country" />
          </div>
          <div class="search-row" style="margin-bottom:0">
            <div class="field" style="flex:1">
              <label for="country-input">Country (ISO-2)</label>
              <input id="country-input" type="text" maxlength="2" placeholder="US" autocomplete="country" />
            </div>
            <div class="field" style="flex:1">
              <label for="region-input">State / Region</label>
              <input id="region-input" type="text" maxlength="12" placeholder="CA" autocomplete="address-level1" />
            </div>
          </div>
          </div>
          <div id="shipping-method-field" class="field hidden">
            <label for="shipping-method-select">Shipping Method</label>
            <select id="shipping-method-select"></select>
          </div>
          <div id="payment-method-field" class="field hidden">
            <label for="payment-method-select">Payment Method</label>
            <select id="payment-method-select"></select>
          </div>
          <div id="buyer-tax-id-field" class="field hidden">
            <label for="buyer-tax-id-input">VAT / Tax ID (optional B2B / CPF / GSTIN)</label>
            <input id="buyer-tax-id-input" type="text" maxlength="64" placeholder="e.g. DE123456789 / GSTIN / CPF" />
          </div>
          <div id="checkout-error" class="notice danger hidden" style="margin-bottom:0"></div>
          <button id="checkout-btn" class="primary" type="submit">${escapeHtml(L.placeOrder)}</button>
          <button id="whatsapp-order-btn" class="sm hidden" type="button">Order via WhatsApp</button>
        </form>

        <div id="receipt-box" class="notice ok hidden" style="margin-bottom:0"></div>
      </aside>
    </div>

    <section id="track-section" class="card track-box hidden">
      <div class="card-title">${escapeHtml(L.trackTitle)}</div>
      <div class="sub">${escapeHtml(L.trackSubtitle)}</div>
      <form id="track-form" class="search-row" style="margin-top:8px; margin-bottom:0; flex-wrap:wrap">
        <input id="track-order-input" type="text" required placeholder="${escapeHtml(L.orderNumberPlaceholder)}" style="flex:1; min-width:200px" />
        <input id="track-email-input" type="email" required placeholder="${escapeHtml(L.orderEmailPlaceholder)}" style="flex:1; min-width:200px" />
        <button class="primary" type="submit">${escapeHtml(L.lookUp)}</button>
      </form>
      <div id="track-result" class="section-gap hidden"></div>
    </section>

    <section id="account-section" class="card track-box hidden">
      <div class="line">
        <span class="card-title">Customer Account &amp; Subscriptions</span>
        <button id="acct-logout-btn" class="sm hidden" type="button">Sign Out</button>
      </div>
      <div id="acct-login-box" class="section-gap">
        <div class="sub">Sign in with a one-time 6-digit email code to view your orders, loyalty points, and subscriptions.</div>
        <div class="search-row" style="margin-bottom:0;flex-wrap:wrap">
          <input id="acct-email-input" type="email" placeholder="you@example.com" style="flex:1;min-width:200px" />
          <button id="acct-send-code-btn" class="primary sm" type="button">Send Code</button>
        </div>
        <div id="acct-code-row" class="search-row hidden" style="margin-bottom:0;flex-wrap:wrap">
          <input id="acct-code-input" type="text" maxlength="6" placeholder="6-digit code" style="flex:1;min-width:140px" />
          <button id="acct-verify-btn" class="primary sm" type="button">Verify &amp; Sign In</button>
        </div>
        <div id="acct-auth-msg" class="meta"></div>
      </div>
      <div id="acct-profile-box" class="section-gap hidden"></div>
    </section>

    <footer>
      <span>${escapeHtml(L.poweredBy)}</span>
      <span id="legal-links-bar">${safeSupport ? `${safeSupport} · ` : ''}<a href="/api/storefront/docs" style="color:inherit">API Docs</a> · <a href="/.well-known/agent-commerce.json" style="color:inherit">AI Discovery</a></span>
    </footer>
  </div>

  <script nonce="${nonce}">
    (function () {
      var L = ${clientLabelsJson};
      var config = { currency: '${escapeHtml(currency)}', locale: '${escapeHtml(locale)}', checkoutAvailable: false };
      var products = [];
      var BAG_STORAGE_KEY = 'stateset_sf_bag_v1';
      var bag = [];
      try {
        var savedBag = JSON.parse(window.localStorage.getItem(BAG_STORAGE_KEY) || '[]');
        if (Array.isArray(savedBag)) bag = savedBag.filter(function (i) { return i && i.sku && i.quantity > 0; });
      } catch (_e) {}
      function persistBag() {
        try { window.localStorage.setItem(BAG_STORAGE_KEY, JSON.stringify(bag)); } catch (_e) {}
      }
      var syncTimer = null;
      function scheduleCartSync() {
        if (syncTimer) clearTimeout(syncTimer);
        if (!config.checkoutAvailable || bag.length === 0) return;
        var emailEl = document.getElementById('email-input');
        var email = emailEl ? emailEl.value.trim() : '';
        if (!/^[^\\s@]+@[^\\s@]+\\.[^\\s@]+$/.test(email)) return;
        syncTimer = setTimeout(function () {
          fetch('/api/storefront/carts/sync', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              email: email,
              items: bag.map(function (i) { return { sku: i.sku, quantity: i.quantity }; })
            })
          }).catch(function () {});
        }, 700);
      }
      var activeCoupon = '';
      var activeGiftCard = '';
      var activeShippingMethod = '';
      var activeSort = 'featured';
      var activeCategory = '';
      var categories = [];
      var activePaymentLinkSlug = '';
      var activeDisplayCurrency = '';
      var onlyInStock = false;
      var checkoutIdemKey = '';
      var latestQuote = null;

      function nextIdemKey() {
        return 'sf_' + Date.now().toString(36) + '_' + Math.random().toString(36).slice(2, 10);
      }

      var categoryPills = document.getElementById('category-pills');
      var catalogGrid = document.getElementById('catalog-grid');
      var bagItemsEl = document.getElementById('bag-items');
      var totalsBox = document.getElementById('totals-box');
      var couponBox = document.getElementById('coupon-box');
      var couponMsg = document.getElementById('coupon-msg');
      var giftCardMsg = document.getElementById('giftcard-msg');
      var checkoutForm = document.getElementById('checkout-form');
      var checkoutBtn = document.getElementById('checkout-btn');
      var checkoutErr = document.getElementById('checkout-error');
      var receiptBox = document.getElementById('receipt-box');
      var bagPill = document.getElementById('bag-pill');
      var clearBagBtn = document.getElementById('clear-bag-btn');
      var statusBanner = document.getElementById('status-banner');
      var promoBanner = document.getElementById('promo-banner');
      var currencyPill = document.getElementById('currency-pill');
      var trackSection = document.getElementById('track-section');
      var trackResult = document.getElementById('track-result');

      function clearEl(el) { while (el.firstChild) el.removeChild(el.firstChild); }

      function fmtMoney(amountStr, currency) {
        var cur = currency || config.currency || 'USD';
        var num = Number(amountStr);
        if (!Number.isFinite(num)) return String(amountStr) + ' ' + cur;
        try {
          return new Intl.NumberFormat(config.locale || 'en-US', { style: 'currency', currency: cur }).format(num);
        } catch (_e) {
          return cur + ' ' + String(amountStr);
        }
      }

      async function api(path, opts) {
        var res = await fetch(path, opts || {});
        var data = await res.json().catch(function () { return {}; });
        if (!res.ok) throw new Error(data.error || ('HTTP ' + res.status));
        return data;
      }

      function addToBag(prod) {
        receiptBox.classList.add('hidden');
        var existing = bag.find(function (item) { return item.sku === prod.sku; });
        if (existing) {
          if (prod.availableQty !== null && existing.quantity >= prod.availableQty) return;
          existing.quantity += 1;
        } else {
          bag.push({ sku: prod.sku, name: prod.name, unitPrice: prod.price, quantity: 1 });
        }
        void refreshQuoteAndBag();
      }

      function updateQty(sku, delta) {
        for (var i = 0; i < bag.length; i++) {
          if (bag[i].sku === sku) {
            bag[i].quantity += delta;
            if (bag[i].quantity <= 0) bag.splice(i, 1);
            break;
          }
        }
        void refreshQuoteAndBag();
      }

      function renderCatalog() {
        clearEl(catalogGrid);
        if (products.length === 0) {
          var empty = document.createElement('div');
          empty.className = 'card';
          empty.textContent = 'No active products found.';
          catalogGrid.appendChild(empty);
          return;
        }
        var groupOrder = [];
        var groupsByKey = Object.create(null);
        products.forEach(function (prod) {
          if (onlyInStock && !prod.inStock) return;
          var key = prod.productId || prod.sku;
          if (!groupsByKey[key]) {
            groupsByKey[key] = [];
            groupOrder.push(key);
          }
          groupsByKey[key].push(prod);
        });
        if (groupOrder.length === 0) {
          var noMatch = document.createElement('div');
          noMatch.className = 'card';
          noMatch.textContent = 'No matching in-stock products found.';
          catalogGrid.appendChild(noMatch);
          return;
        }
        if (activeSort === 'price-asc') {
          groupOrder.sort(function (a, b) { return Number(groupsByKey[a][0].price) - Number(groupsByKey[b][0].price); });
        } else if (activeSort === 'price-desc') {
          groupOrder.sort(function (a, b) { return Number(groupsByKey[b][0].price) - Number(groupsByKey[a][0].price); });
        } else if (activeSort === 'rating') {
          groupOrder.sort(function (a, b) { return Number(groupsByKey[b][0].averageRating || 0) - Number(groupsByKey[a][0].averageRating || 0); });
        }
        groupOrder.forEach(function (key) {
          var variants = groupsByKey[key];
          var selected = variants.find(function (v) { return v.inStock; }) || variants[0];
          var card = document.createElement('div');
          card.className = 'card';
          var imgEl = null;
          if (variants.some(function (v) { return Boolean(v.imageUrl); })) {
            imgEl = document.createElement('img');
            imgEl.className = 'card-img';
            imgEl.loading = 'lazy';
            card.appendChild(imgEl);
          }
          var title = document.createElement('div');
          title.className = 'card-title';
          title.textContent = variants.length > 1 ? (selected.productName || selected.name) : selected.name;
          var meta = document.createElement('div');
          meta.className = 'meta';
          var price = document.createElement('div');
          price.className = 'price';
          var rate = null;
          if (selected.reviewCount > 0 && selected.averageRating > 0) {
            rate = document.createElement('div');
            rate.className = 'meta';
            rate.style.color = '#f59e0b';
            rate.style.fontWeight = '600';
            rate.textContent = '★ ' + Number(selected.averageRating).toFixed(1) + ' (' + selected.reviewCount + ')';
          }
          var stock = document.createElement('div');
          var variantSel = null;
          if (variants.length > 1) {
            variantSel = document.createElement('select');
            variantSel.className = 'pill';
            variantSel.setAttribute('aria-label', 'Select variant');
            variants.forEach(function (v, idx) {
              var opt = document.createElement('option');
              opt.value = String(idx);
              opt.textContent = (v.variantName || v.sku) + ' — ' + fmtMoney(v.price, config.currency) + (v.inStock ? '' : ' (Sold out)');
              if (v === selected) opt.selected = true;
              variantSel.appendChild(opt);
            });
          }
          var btnRow = document.createElement('div');
          btnRow.className = 'qty-row';
          var btn = document.createElement('button');
          btn.className = 'primary sm';
          btn.type = 'button';
          var detailLink = document.createElement('a');
          detailLink.className = 'pill';
          detailLink.style.textDecoration = 'none';
          detailLink.style.color = 'inherit';
          detailLink.textContent = L.viewDetails;
          btnRow.appendChild(btn);
          btnRow.appendChild(detailLink);

          var notifyWrap = document.createElement('div');
          notifyWrap.className = 'section-gap hidden';
          notifyWrap.style.marginTop = '4px';
          var notifyRow = document.createElement('div');
          notifyRow.className = 'search-row';
          notifyRow.style.marginBottom = '0';
          notifyRow.style.gap = '6px';
          var notifyInput = document.createElement('input');
          notifyInput.type = 'email';
          notifyInput.placeholder = 'Email for restock alert';
          notifyInput.style.padding = '6px 8px';
          notifyInput.style.fontSize = '0.8rem';
          var notifyBtn = document.createElement('button');
          notifyBtn.type = 'button';
          notifyBtn.className = 'sm';
          notifyBtn.textContent = 'Notify Me';
          var notifyMsg = document.createElement('div');
          notifyMsg.className = 'meta';
          notifyRow.appendChild(notifyInput);
          notifyRow.appendChild(notifyBtn);
          notifyWrap.appendChild(notifyRow);
          notifyWrap.appendChild(notifyMsg);

          notifyBtn.addEventListener('click', async function () {
            var email = notifyInput.value.trim();
            if (!email) {
              notifyMsg.textContent = 'Enter your email address.';
              notifyInput.focus();
              return;
            }
            notifyBtn.disabled = true;
            notifyMsg.textContent = 'Saving…';
            try {
              await api('/api/storefront/stock-alerts', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ sku: selected.sku, email: email })
              });
              notifyMsg.textContent = 'You are on the restock alert list!';
              notifyInput.value = '';
            } catch (err) {
              notifyMsg.textContent = err.message;
            } finally {
              notifyBtn.disabled = false;
            }
          });

          function syncCard(v) {
            selected = v;
            if (imgEl) {
              if (v.imageUrl) {
                imgEl.src = v.imageUrl;
                imgEl.alt = v.imageAlt || v.name;
                imgEl.classList.remove('hidden');
              } else {
                imgEl.classList.add('hidden');
              }
            }
            meta.textContent = (v.category ? v.category + ' · ' : '') + v.sku + (v.description ? ' · ' + v.description : '');
            price.textContent = v.displayPrice && v.displayCurrency
              ? fmtMoney(v.displayPrice, v.displayCurrency)
              : fmtMoney(v.price, config.currency);
            if (!v.inStock) {
              stock.className = 'stock-out';
              stock.textContent = 'Sold out';
            } else if (v.availableQty !== null && v.availableQty <= 5) {
              stock.className = 'stock-low';
              stock.textContent = 'Only ' + v.availableQty + ' left';
            } else {
              stock.className = 'stock-ok';
              stock.textContent = 'In stock';
            }
            btn.textContent = v.inStock ? L.addToBag : L.outOfStock;
            btn.disabled = !v.inStock;
            notifyWrap.classList.toggle('hidden', Boolean(v.inStock));
            notifyMsg.textContent = '';
            detailLink.href = '/shop/p/' + encodeURIComponent(v.sku);
          }

          btn.addEventListener('click', function () { addToBag(selected); });
          if (variantSel) {
            variantSel.addEventListener('change', function () {
              var chosen = variants[Number(variantSel.value)] || variants[0];
              syncCard(chosen);
            });
          }

          card.appendChild(title);
          if (rate) card.appendChild(rate);
          card.appendChild(meta);
          if (variantSel) card.appendChild(variantSel);
          card.appendChild(price);
          card.appendChild(stock);
          card.appendChild(btnRow);
          card.appendChild(notifyWrap);
          syncCard(selected);
          catalogGrid.appendChild(card);
        });
      }

      async function refreshQuoteAndBag() {
        persistBag();
        scheduleCartSync();
        var totalUnits = bag.reduce(function (s, i) { return s + i.quantity; }, 0);
        bagPill.textContent = 'Bag (' + totalUnits + ')';
        clearEl(bagItemsEl);

        if (bag.length === 0) {
          var empty = document.createElement('div');
          empty.className = 'sub';
          empty.textContent = 'Your bag is empty. Add items to get started.';
          bagItemsEl.appendChild(empty);
          clearBagBtn.classList.add('hidden');
          couponBox.classList.add('hidden');
          totalsBox.classList.add('hidden');
          checkoutForm.classList.add('hidden');
          latestQuote = null;
          return;
        }

        clearBagBtn.classList.remove('hidden');
        couponBox.classList.remove('hidden');
        checkoutForm.classList.remove('hidden');
        checkoutBtn.disabled = !config.checkoutAvailable;

        bag.forEach(function (item) {
          var row = document.createElement('div');
          row.className = 'bag-item';
          var top = document.createElement('div');
          top.className = 'line';
          var nm = document.createElement('span');
          nm.textContent = item.name;
          var pr = document.createElement('span');
          pr.textContent = fmtMoney(item.unitPrice, config.currency);
          top.appendChild(nm);
          top.appendChild(pr);

          var qRow = document.createElement('div');
          qRow.className = 'qty-row';
          var minus = document.createElement('button');
          minus.className = 'sm';
          minus.type = 'button';
          minus.textContent = '-';
          minus.addEventListener('click', function () { updateQty(item.sku, -1); });
          var qLbl = document.createElement('span');
          qLbl.className = 'meta';
          qLbl.textContent = 'Qty ' + item.quantity;
          var plus = document.createElement('button');
          plus.className = 'sm';
          plus.type = 'button';
          plus.textContent = '+';
          plus.addEventListener('click', function () { updateQty(item.sku, 1); });
          qRow.appendChild(minus);
          qRow.appendChild(qLbl);
          qRow.appendChild(plus);
          row.appendChild(top);
          row.appendChild(qRow);
          bagItemsEl.appendChild(row);
        });

        try {
          checkoutIdemKey = nextIdemKey();
          var countryInput = document.getElementById('country-input');
          var regionInput = document.getElementById('region-input');
          var shipCountry = countryInput ? countryInput.value.trim().toUpperCase() : '';
          var shipRegion = regionInput ? regionInput.value.trim().toUpperCase() : '';
          var buyerTaxEl = document.getElementById('buyer-tax-id-input');
          var buyerTaxId = buyerTaxEl ? buyerTaxEl.value.trim().toUpperCase() : '';
          var fulfillSel = document.getElementById('fulfillment-select');
          var fulfillmentMethod = fulfillSel ? fulfillSel.value : 'shipping';
          var quoteRes = await api('/api/storefront/quote', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              items: bag.map(function (i) { return { sku: i.sku, quantity: i.quantity }; }),
              couponCode: activeCoupon || undefined,
              giftCardCode: activeGiftCard || undefined,
              shippingCountry: shipCountry || undefined,
              shippingRegion: shipRegion || undefined,
              shippingMethod: activeShippingMethod || undefined,
              fulfillmentMethod: fulfillmentMethod,
              buyerTaxId: buyerTaxId || undefined
            })
          });
          latestQuote = quoteRes.quote;
          var methodField = document.getElementById('shipping-method-field');
          var methodSel = document.getElementById('shipping-method-select');
          if (methodField && methodSel && Array.isArray(latestQuote.availableShippingMethods) && latestQuote.availableShippingMethods.length > 0) {
            clearEl(methodSel);
            latestQuote.availableShippingMethods.forEach(function (m) {
              var opt = document.createElement('option');
              opt.value = m.id;
              var costTxt = m.freeApplied ? 'Free' : fmtMoney(m.amount, latestQuote.currency);
              opt.textContent = m.name + ' (' + costTxt + (m.estimatedDays ? ', ' + m.estimatedDays : '') + ')';
              if (latestQuote.shippingMethod && latestQuote.shippingMethod.id === m.id) opt.selected = true;
              methodSel.appendChild(opt);
            });
            methodField.classList.remove('hidden');
          } else if (methodField) {
            methodField.classList.add('hidden');
          }
          if (quoteRes.couponWarning) {
            couponMsg.textContent = quoteRes.couponWarning;
          } else if (latestQuote.appliedPromotion) {
            couponMsg.textContent = 'Applied: ' + latestQuote.appliedPromotion.name;
          } else {
            couponMsg.textContent = '';
          }
          if (quoteRes.giftCardWarning) {
            giftCardMsg.textContent = quoteRes.giftCardWarning;
          } else if (latestQuote.appliedGiftCard) {
            giftCardMsg.textContent = 'Gift card applied: -' + fmtMoney(latestQuote.appliedGiftCard.appliedAmount, latestQuote.currency);
          } else {
            giftCardMsg.textContent = '';
          }
          clearEl(totalsBox);
          function addTotalRow(label, value, isGrand) {
            var r = document.createElement('div');
            r.className = isGrand ? 'line grand' : 'line';
            var l = document.createElement('span');
            l.textContent = label;
            var v = document.createElement('span');
            v.textContent = value;
            r.appendChild(l);
            r.appendChild(v);
            totalsBox.appendChild(r);
          }
          addTotalRow('Subtotal', fmtMoney(latestQuote.subtotal, latestQuote.currency), false);
          if (Number(latestQuote.discountAmount) > 0) {
            addTotalRow('Discount', '-' + fmtMoney(latestQuote.discountAmount, latestQuote.currency), false);
          }
          addTotalRow('Shipping', latestQuote.freeShippingApplied ? 'Free' : fmtMoney(latestQuote.shippingAmount, latestQuote.currency), false);
          if (latestQuote.taxRateBps > 0) {
            var taxBaseLbl = (latestQuote.taxLabel || L.tax || 'Tax') + ' (' + (latestQuote.taxRateBps / 100).toFixed(2) + '%)';
            var taxLbl = latestQuote.pricesIncludeTax ? ('Incl. ' + taxBaseLbl) : taxBaseLbl;
            addTotalRow(taxLbl, fmtMoney(latestQuote.taxAmount, latestQuote.currency), false);
          }
          if (Number(latestQuote.giftCardApplied) > 0) {
            addTotalRow('Order Total', fmtMoney(latestQuote.total, latestQuote.currency), false);
            addTotalRow('Gift Card', '-' + fmtMoney(latestQuote.giftCardApplied, latestQuote.currency), false);
            addTotalRow('Amount Due', fmtMoney(latestQuote.amountDue, latestQuote.currency), true);
          } else {
            addTotalRow('Total', fmtMoney(latestQuote.total, latestQuote.currency), true);
          }
          totalsBox.classList.remove('hidden');
        } catch (err) {
          totalsBox.classList.add('hidden');
          couponMsg.textContent = err.message;
        }
      }

      function renderCategoryPills() {
        if (!categoryPills) return;
        clearEl(categoryPills);
        if (!Array.isArray(categories) || categories.length === 0) {
          categoryPills.classList.add('hidden');
          return;
        }
        categoryPills.classList.remove('hidden');
        [''].concat(categories).forEach(function (cat) {
          var b = document.createElement('button');
          b.type = 'button';
          b.className = activeCategory === cat ? 'primary sm' : 'sm';
          b.textContent = cat || 'All';
          b.addEventListener('click', function () {
            activeCategory = cat;
            renderCategoryPills();
            void loadProducts(document.getElementById('search-input').value.trim());
          });
          categoryPills.appendChild(b);
        });
      }

      async function loadProducts(query) {
        var sp = new URLSearchParams();
        if (query) sp.set('q', query);
        if (activeCategory) sp.set('category', activeCategory);
        if (activeDisplayCurrency && activeDisplayCurrency !== config.currency) {
          sp.set('currency', activeDisplayCurrency);
        }
        var qs = sp.toString() ? ('?' + sp.toString()) : '';
        var data = await api('/api/storefront/products' + qs);
        products = data.products || [];
        categories = data.categories || [];
        renderCategoryPills();
        renderCatalog();
      }

      async function init() {
        try {
          var cfg = await api('/api/storefront/config');
          config = cfg;
          document.getElementById('store-title').textContent = cfg.storeName || ${serializeSafeJsonLd(String(storeName ?? ''))};
          document.getElementById('store-tagline').textContent = cfg.tagline || ${serializeSafeJsonLd(String(tagline ?? ''))};
          currencyPill.textContent = cfg.currency || 'USD';
          var curSel = document.getElementById('currency-select');
          if (curSel && cfg.displayCurrencies && Object.keys(cfg.displayCurrencies).length > 0) {
            clearEl(curSel);
            [cfg.currency || 'USD'].concat(Object.keys(cfg.displayCurrencies).filter(function (c) { return c !== (cfg.currency || 'USD'); })).forEach(function (code) {
              var opt = document.createElement('option');
              opt.value = code;
              opt.textContent = code;
              curSel.appendChild(opt);
            });
            curSel.classList.remove('hidden');
            currencyPill.classList.add('hidden');
            curSel.addEventListener('change', function () {
              activeDisplayCurrency = curSel.value;
              void loadProducts(document.getElementById('search-input').value.trim());
            });
          }
          var msgLinks = document.getElementById('messaging-links');
          if (msgLinks && cfg.messaging) {
            clearEl(msgLinks);
            if (cfg.messaging.lineId) {
              var lineA = document.createElement('a');
              lineA.className = 'pill';
              lineA.style.textDecoration = 'none';
              lineA.style.color = 'inherit';
              lineA.href = 'https://line.me/R/ti/p/' + encodeURIComponent(cfg.messaging.lineId);
              lineA.target = '_blank';
              lineA.rel = 'noopener';
              lineA.textContent = 'LINE';
              msgLinks.appendChild(lineA);
            }
            if (cfg.messaging.telegramHandle) {
              var tgA = document.createElement('a');
              tgA.className = 'pill';
              tgA.style.textDecoration = 'none';
              tgA.style.color = 'inherit';
              tgA.href = 'https://t.me/' + encodeURIComponent(cfg.messaging.telegramHandle);
              tgA.target = '_blank';
              tgA.rel = 'noopener';
              tgA.textContent = 'Telegram';
              msgLinks.appendChild(tgA);
            }
          }
          var phoneField = document.getElementById('phone-field');
          var addrInput = document.getElementById('address-input');
          if (cfg.messaging && cfg.messaging.phoneFirstCheckout) {
            if (phoneField) phoneField.classList.remove('hidden');
            if (addrInput) {
              addrInput.required = false;
              addrInput.placeholder = 'Delivery landmark / street / building (optional)';
            }
          }
          var waBtn = document.getElementById('whatsapp-order-btn');
          if (waBtn && cfg.messaging && cfg.messaging.whatsappNumber) {
            waBtn.classList.remove('hidden');
            waBtn.addEventListener('click', function () {
              var summary = bag.map(function (it) { return it.quantity + 'x ' + it.name + ' (' + it.sku + ')'; }).join(', ');
              var tot = latestQuote ? (latestQuote.currency + ' ' + latestQuote.total) : '';
              var text = 'Hi! I would like to order from ' + (cfg.storeName || 'your store') + ': ' + summary + (tot ? (' — Total: ' + tot) : '');
              window.open('https://wa.me/' + encodeURIComponent(cfg.messaging.whatsappNumber) + '?text=' + encodeURIComponent(text), '_blank', 'noopener');
            });
          }
          if (cfg.announcementText) {
            promoBanner.textContent = cfg.announcementText;
            promoBanner.classList.remove('hidden');
          } else if (cfg.freeShippingThreshold) {
            promoBanner.textContent = 'Free shipping on orders over ' + fmtMoney(cfg.freeShippingThreshold, cfg.currency);
            promoBanner.classList.remove('hidden');
          }
          if (cfg.maintenanceMode) {
            statusBanner.textContent = 'Store is currently in maintenance mode. Browsing is open; checkout will resume shortly.';
            statusBanner.classList.remove('hidden');
          } else if (!cfg.checkoutAvailable) {
            statusBanner.textContent = 'Preview mode active (start server with --apply to accept live customer checkouts).';
            statusBanner.classList.remove('hidden');
          }
          var pmField = document.getElementById('payment-method-field');
          var pmSel = document.getElementById('payment-method-select');
          var pmLabels = {
            stripe_checkout: 'Card / Apple Pay / Local APM (Stripe)',
            cod: 'Cash on Delivery (COD)',
            net_invoice: 'Open Invoice (Kauf auf Rechnung)',
            pix_qr: 'Pix Instant QR (Brazil)',
            upi_qr: 'UPI Instant QR (India)',
            sepa_qr: 'SEPA GiroCode QR (Europe)',
            promptpay_qr: 'PromptPay QR (Thailand)',
            paynow_qr: 'PayNow QR (Singapore)',
            invoice: 'Direct Order / Invoice'
          };
          if (pmField && pmSel && Array.isArray(cfg.paymentMethods) && cfg.paymentMethods.length > 1) {
            clearEl(pmSel);
            cfg.paymentMethods.forEach(function (m) {
              var opt = document.createElement('option');
              opt.value = m;
              opt.textContent = pmLabels[m] || m;
              if (m === cfg.paymentMode) opt.selected = true;
              pmSel.appendChild(opt);
            });
            pmField.classList.remove('hidden');
          }
          var taxIdField = document.getElementById('buyer-tax-id-field');
          if (taxIdField && cfg.compliance && (cfg.compliance.enableEuReverseCharge || cfg.compliance.collectBuyerTaxId)) {
            taxIdField.classList.remove('hidden');
          }
          var legalBar = document.getElementById('legal-links-bar');
          if (legalBar && cfg.compliance) {
            [
              ['Impressum', cfg.compliance.impressumUrl],
              ['Terms', cfg.compliance.termsUrl],
              ['Privacy', cfg.compliance.privacyUrl]
            ].forEach(function (pair) {
              if (!pair[1]) return;
              var sep = document.createTextNode(' · ');
              var a = document.createElement('a');
              a.href = pair[1];
              a.target = '_blank';
              a.rel = 'noopener';
              a.style.color = 'inherit';
              a.textContent = pair[0];
              legalBar.appendChild(sep);
              legalBar.appendChild(a);
            });
          }
          await loadProducts('');
          var params = new URLSearchParams(window.location.search);
          var payLinkSlug = params.get('payLink');
          if (payLinkSlug) {
            try {
              var plRes = await api('/api/storefront/payment-links/' + encodeURIComponent(payLinkSlug));
              var pl = plRes.paymentLink;
              if (pl && Array.isArray(pl.items) && pl.items.length > 0) {
                activePaymentLinkSlug = pl.slug || payLinkSlug;
                bag = pl.items
                  .filter(function (it) { return it.inStock !== false; })
                  .map(function (it) {
                    return { sku: it.sku, name: it.name || it.sku, unitPrice: it.unitPrice, quantity: it.quantity || 1 };
                  });
                if (pl.couponCode) {
                  activeCoupon = String(pl.couponCode).toUpperCase();
                  var cInp = document.getElementById('coupon-input');
                  if (cInp) cInp.value = activeCoupon;
                }
                statusBanner.className = 'notice ok';
                statusBanner.textContent = (pl.title || 'Checkout Link') + (pl.description ? (' — ' + pl.description) : ' — your bag is ready for checkout.');
                statusBanner.classList.remove('hidden');
              }
            } catch (_e) {}
          }
          var recoverCartId = params.get('recoverCart');
          if (recoverCartId) {
            try {
              var recovered = await api('/api/storefront/carts/' + encodeURIComponent(recoverCartId) + '/recover');
              if (Array.isArray(recovered.items) && recovered.items.length > 0) {
                bag = recovered.items.map(function (it) {
                  return { sku: it.sku, name: it.name || it.sku, unitPrice: it.unitPrice, quantity: it.quantity || 1 };
                });
                statusBanner.className = 'notice ok';
                statusBanner.textContent = 'Restored ' + bag.length + ' item(s) from your saved bag.';
                statusBanner.classList.remove('hidden');
              }
            } catch (_e) {}
          }
          var preAddSku = params.get('add');
          if (preAddSku) {
            var found = products.find(function (p) { return p.sku === preAddSku && p.inStock; });
            if (found) addToBag(found);
          }
          await refreshQuoteAndBag();
        } catch (err) {
          statusBanner.textContent = err.message;
          statusBanner.classList.remove('hidden');
        }
      }

      var langSel = document.getElementById('lang-select');
      if (langSel) {
        langSel.addEventListener('change', function () {
          var url = new URL(window.location.href);
          url.searchParams.set('lang', langSel.value);
          window.location.assign(url.toString());
        });
      }

      document.getElementById('search-btn').addEventListener('click', function () {
        void loadProducts(document.getElementById('search-input').value.trim());
      });
      var sortSel = document.getElementById('sort-select');
      if (sortSel) {
        sortSel.addEventListener('change', function () {
          activeSort = sortSel.value || 'featured';
          renderCatalog();
        });
      }
      var inStockBtn = document.getElementById('instock-toggle-btn');
      if (inStockBtn) {
        inStockBtn.addEventListener('click', function () {
          onlyInStock = !onlyInStock;
          inStockBtn.className = onlyInStock ? 'primary sm' : 'sm';
          renderCatalog();
        });
      }
      document.getElementById('search-input').addEventListener('keydown', function (ev) {
        if (ev.key === 'Enter') {
          ev.preventDefault();
          void loadProducts(ev.target.value.trim());
        }
      });
      clearBagBtn.addEventListener('click', function () {
        bag = [];
        activeCoupon = '';
        activeGiftCard = '';
        activePaymentLinkSlug = '';
        document.getElementById('coupon-input').value = '';
        document.getElementById('giftcard-input').value = '';
        void refreshQuoteAndBag();
      });
      document.getElementById('apply-coupon-btn').addEventListener('click', function () {
        activeCoupon = document.getElementById('coupon-input').value.trim().toUpperCase();
        void refreshQuoteAndBag();
      });
      document.getElementById('apply-giftcard-btn').addEventListener('click', function () {
        activeGiftCard = document.getElementById('giftcard-input').value.trim().toUpperCase();
        void refreshQuoteAndBag();
      });
      var checkGcBtn = document.getElementById('check-giftcard-btn');
      if (checkGcBtn) {
        checkGcBtn.addEventListener('click', async function () {
          var code = document.getElementById('giftcard-input').value.trim().toUpperCase();
          if (!code) {
            giftCardMsg.textContent = 'Enter a gift card code first.';
            return;
          }
          giftCardMsg.textContent = 'Checking balance…';
          try {
            var res = await api('/api/storefront/gift-cards/balance', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ code: code })
            });
            var gc = res.giftCard || {};
            giftCardMsg.textContent = 'Balance: ' + fmtMoney(gc.currentBalance || '0.00', gc.currency) + ' (' + (gc.status || 'active') + ')';
          } catch (err) {
            giftCardMsg.textContent = err.message;
          }
        });
      }
      var emailField = document.getElementById('email-input');
      if (emailField) {
        emailField.addEventListener('blur', function () { scheduleCartSync(); });
      }
      var countryField = document.getElementById('country-input');
      var regionField = document.getElementById('region-input');
      var shipMethodSelect = document.getElementById('shipping-method-select');
      if (countryField) countryField.addEventListener('change', function () { void refreshQuoteAndBag(); });
      if (regionField) regionField.addEventListener('change', function () { void refreshQuoteAndBag(); });
      var buyerTaxField = document.getElementById('buyer-tax-id-input');
      if (buyerTaxField) buyerTaxField.addEventListener('change', function () { void refreshQuoteAndBag(); });
      if (shipMethodSelect) {
        shipMethodSelect.addEventListener('change', function () {
          activeShippingMethod = shipMethodSelect.value;
          void refreshQuoteAndBag();
        });
      }
      document.getElementById('track-toggle-btn').addEventListener('click', function () {
        trackSection.classList.toggle('hidden');
      });
      var acctSection = document.getElementById('account-section');
      var acctLoginBox = document.getElementById('acct-login-box');
      var acctProfileBox = document.getElementById('acct-profile-box');
      var acctLogoutBtn = document.getElementById('acct-logout-btn');
      var acctAuthMsg = document.getElementById('acct-auth-msg');
      async function loadCustomerAccount() {
        try {
          var acct = await api('/api/storefront/account', { credentials: 'same-origin' });
          acctLoginBox.classList.add('hidden');
          acctLogoutBtn.classList.remove('hidden');
          clearEl(acctProfileBox);
          var hdr = document.createElement('div');
          hdr.className = 'line';
          var who = document.createElement('strong');
          who.textContent = (acct.customer && acct.customer.firstName ? (acct.customer.firstName + ' ' + acct.customer.lastName).trim() + ' · ' : '') + acct.email;
          hdr.appendChild(who);
          if (acct.loyalty) {
            var lp = document.createElement('span');
            lp.className = 'pill';
            lp.textContent = acct.loyalty.programName + ': ' + acct.loyalty.pointsBalance + ' pts (' + acct.loyalty.tier + ')';
            hdr.appendChild(lp);
          }
          acctProfileBox.appendChild(hdr);
          var ordTitle = document.createElement('div');
          ordTitle.className = 'meta';
          ordTitle.textContent = 'Orders (' + (acct.orders || []).length + ')';
          acctProfileBox.appendChild(ordTitle);
          (acct.orders || []).forEach(function (o) {
            var row = document.createElement('div');
            row.className = 'line';
            var left = document.createElement('span');
            left.textContent = o.orderNumber + ' · ' + o.status + ' · ' + fmtMoney(o.totalAmount, o.currency);
            var link = document.createElement('a');
            link.href = o.receiptUrl; link.target = '_blank'; link.rel = 'noopener';
            link.textContent = 'Receipt';
            row.appendChild(left); row.appendChild(link);
            acctProfileBox.appendChild(row);
          });
          if (Array.isArray(acct.subscriptions) && acct.subscriptions.length > 0) {
            var subTitle = document.createElement('div');
            subTitle.className = 'meta';
            subTitle.textContent = 'Subscriptions (' + acct.subscriptions.length + ')';
            acctProfileBox.appendChild(subTitle);
            acct.subscriptions.forEach(function (s) {
              var sRow = document.createElement('div');
              sRow.className = 'line';
              var sLeft = document.createElement('span');
              sLeft.textContent = s.planName + ' · ' + s.status + ' · ' + fmtMoney(s.price, s.currency);
              var actBtn = document.createElement('button');
              actBtn.type = 'button'; actBtn.className = 'sm';
              var nextAct = String(s.status).toLowerCase() === 'paused' ? 'resume' : 'pause';
              actBtn.textContent = nextAct === 'resume' ? 'Resume' : 'Pause';
              actBtn.addEventListener('click', function () {
                api('/api/storefront/account/subscriptions/' + encodeURIComponent(s.id) + '/' + nextAct, { method: 'POST', credentials: 'same-origin' })
                  .then(function () { void loadCustomerAccount(); })
                  .catch(function (e) { acctAuthMsg.textContent = e.message; });
              });
              sRow.appendChild(sLeft); sRow.appendChild(actBtn);
              acctProfileBox.appendChild(sRow);
            });
          }
          acctProfileBox.classList.remove('hidden');
        } catch (_e) {
          acctLoginBox.classList.remove('hidden');
          acctProfileBox.classList.add('hidden');
          acctLogoutBtn.classList.add('hidden');
        }
      }
      document.getElementById('account-toggle-btn').addEventListener('click', function () {
        acctSection.classList.toggle('hidden');
        if (!acctSection.classList.contains('hidden')) void loadCustomerAccount();
      });
      document.getElementById('acct-send-code-btn').addEventListener('click', async function () {
        acctAuthMsg.textContent = 'Sending code…';
        try {
          await api('/api/storefront/auth/request-code', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ email: document.getElementById('acct-email-input').value.trim() })
          });
          document.getElementById('acct-code-row').classList.remove('hidden');
          acctAuthMsg.textContent = 'Check your email for your 6-digit code.';
        } catch (err) { acctAuthMsg.textContent = err.message; }
      });
      document.getElementById('acct-verify-btn').addEventListener('click', async function () {
        acctAuthMsg.textContent = 'Verifying…';
        try {
          await api('/api/storefront/auth/verify-code', {
            method: 'POST',
            credentials: 'same-origin',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              email: document.getElementById('acct-email-input').value.trim(),
              code: document.getElementById('acct-code-input').value.trim()
            })
          });
          acctAuthMsg.textContent = '';
          await loadCustomerAccount();
        } catch (err) { acctAuthMsg.textContent = err.message; }
      });
      acctLogoutBtn.addEventListener('click', function () {
        api('/api/storefront/auth/logout', { method: 'POST', credentials: 'same-origin' }).finally(loadCustomerAccount);
      });

      var fulfillSelectEl = document.getElementById('fulfillment-select');
      if (fulfillSelectEl) {
        fulfillSelectEl.addEventListener('change', function () {
          var isPickup = fulfillSelectEl.value === 'pickup';
          var addrWrap = document.getElementById('shipping-address-wrap');
          var addrIn = document.getElementById('address-input');
          if (addrWrap) addrWrap.classList.toggle('hidden', isPickup);
          if (addrIn) addrIn.required = !isPickup;
          void refreshQuoteAndBag();
        });
      }

      checkoutForm.addEventListener('submit', async function (ev) {
        ev.preventDefault();
        checkoutErr.classList.add('hidden');
        checkoutBtn.disabled = true;
        checkoutBtn.textContent = 'Placing order…';
        try {
          var email = document.getElementById('email-input').value.trim();
          var idem = checkoutIdemKey || nextIdemKey();
          checkoutIdemKey = idem;
          var res = await api('/api/storefront/checkout', {
            method: 'POST',
            headers: {
              'Content-Type': 'application/json',
              'Idempotency-Key': idem
            },
            body: JSON.stringify({
              email: email,
              firstName: document.getElementById('first-input').value.trim(),
              lastName: document.getElementById('last-input').value.trim(),
              phone: (document.getElementById('phone-input') && document.getElementById('phone-input').value.trim()) || undefined,
              shippingAddress: document.getElementById('address-input').value.trim(),
              shippingCountry: (document.getElementById('country-input') && document.getElementById('country-input').value.trim().toUpperCase()) || undefined,
              shippingRegion: (document.getElementById('region-input') && document.getElementById('region-input').value.trim().toUpperCase()) || undefined,
              shippingMethod: activeShippingMethod || undefined,
              fulfillmentMethod: (document.getElementById('fulfillment-select') && document.getElementById('fulfillment-select').value) || 'shipping',
              paymentMethod: (document.getElementById('payment-method-select') && document.getElementById('payment-method-select').value) || undefined,
              buyerTaxId: (document.getElementById('buyer-tax-id-input') && document.getElementById('buyer-tax-id-input').value.trim().toUpperCase()) || undefined,
              couponCode: activeCoupon || undefined,
              giftCardCode: activeGiftCard || undefined,
              paymentLinkSlug: activePaymentLinkSlug || undefined,
              items: bag.map(function (i) { return { sku: i.sku, quantity: i.quantity }; })
            })
          });
          if (res.payment && res.payment.checkoutUrl) {
            window.location.assign(res.payment.checkoutUrl);
            return;
          }
          var orderRef = res.order.orderNumber || res.order.id;
          clearEl(receiptBox);
          var msgSpan = document.createElement('span');
          var loySuffix = res.loyalty && res.loyalty.pointsEarned > 0 ? (' · +' + res.loyalty.pointsEarned + ' pts') : '';
          var pickupSuffix = res.pickup && res.pickup.pickupCode ? (' · Pickup Code: ' + res.pickup.pickupCode) : '';
          msgSpan.textContent = 'Order confirmed: ' + orderRef + ' (' + fmtMoney(res.quote.total, res.quote.currency) + loySuffix + pickupSuffix + '). ';
          receiptBox.appendChild(msgSpan);
          if (res.receiptUrl) {
            var rLink = document.createElement('a');
            rLink.href = res.receiptUrl;
            rLink.target = '_blank';
            rLink.rel = 'noopener';
            rLink.textContent = 'Printable Receipt';
            receiptBox.appendChild(rLink);
          }
          if (res.payment && (res.payment.instructions || res.payment.qrPayload)) {
            var pInfo = document.createElement('div');
            pInfo.className = 'meta';
            pInfo.style.marginTop = '8px';
            pInfo.textContent = res.payment.instructions || '';
            receiptBox.appendChild(pInfo);
            if (res.payment.qrPayload) {
              var qrCode = document.createElement('pre');
              qrCode.style.margin = '6px 0 0';
              qrCode.style.padding = '8px';
              qrCode.style.fontSize = '0.75rem';
              qrCode.style.overflowX = 'auto';
              qrCode.style.borderRadius = '6px';
              qrCode.style.background = 'var(--surface)';
              qrCode.textContent = res.payment.qrPayload;
              receiptBox.appendChild(qrCode);
            }
          }
          receiptBox.classList.remove('hidden');
          document.getElementById('track-order-input').value = orderRef;
          document.getElementById('track-email-input').value = email;
          bag = [];
          activeCoupon = '';
          activeGiftCard = '';
          activePaymentLinkSlug = '';
          document.getElementById('coupon-input').value = '';
          document.getElementById('giftcard-input').value = '';
          await loadProducts(document.getElementById('search-input').value.trim());
          await refreshQuoteAndBag();
        } catch (err) {
          checkoutErr.textContent = err.message;
          checkoutErr.classList.remove('hidden');
        } finally {
          checkoutBtn.textContent = 'Place Order';
          checkoutBtn.disabled = !config.checkoutAvailable;
        }
      });

      document.getElementById('track-form').addEventListener('submit', async function (ev) {
        ev.preventDefault();
        clearEl(trackResult);
        trackResult.classList.remove('hidden');
        try {
          var ref = document.getElementById('track-order-input').value.trim();
          var email = document.getElementById('track-email-input').value.trim();
          var data = await api('/api/storefront/orders/' + encodeURIComponent(ref) + '?email=' + encodeURIComponent(email));
          var ord = data.order;
          var summary = document.createElement('div');
          summary.className = 'notice ok';
          summary.style.marginBottom = '0';
          summary.textContent = 'Order ' + (ord.orderNumber || ord.id) + ' · Status: ' + ord.status + (ord.trackingNumber ? (' · Tracking: ' + ord.trackingNumber) : '') + ' · Total: ' + fmtMoney(ord.totalAmount, ord.currency);
          trackResult.appendChild(summary);

          var actionsRow = document.createElement('div');
          actionsRow.className = 'qty-row';
          var rLink = document.createElement('a');
          rLink.className = 'pill';
          rLink.style.textDecoration = 'none';
          rLink.style.color = 'inherit';
          rLink.target = '_blank';
          rLink.rel = 'noopener';
          rLink.href = '/api/storefront/orders/' + encodeURIComponent(ord.orderNumber || ord.id) + '/receipt?email=' + encodeURIComponent(email);
          rLink.textContent = L.printableReceipt;
          actionsRow.appendChild(rLink);
          trackResult.appendChild(actionsRow);

          if (ord.status === 'shipped' || ord.status === 'delivered') {
            var retForm = document.createElement('form');
            retForm.className = 'search-row';
            retForm.style.marginBottom = '0';
            var rInput = document.createElement('input');
            rInput.type = 'text';
            rInput.required = true;
            rInput.placeholder = L.returnReasonPlaceholder;
            var rBtn = document.createElement('button');
            rBtn.type = 'submit';
            rBtn.className = 'sm';
            rBtn.textContent = L.submitReturn;
            retForm.appendChild(rInput);
            retForm.appendChild(rBtn);
            retForm.addEventListener('submit', async function (rev) {
              rev.preventDefault();
              rBtn.disabled = true;
              try {
                await api('/api/storefront/orders/' + encodeURIComponent(ord.orderNumber || ord.id) + '/return', {
                  method: 'POST',
                  headers: { 'Content-Type': 'application/json' },
                  body: JSON.stringify({ email: email, reason: rInput.value.trim() })
                });
                var okNote = document.createElement('div');
                okNote.className = 'notice ok';
                okNote.textContent = L.returnSubmitted;
                trackResult.appendChild(okNote);
                retForm.remove();
              } catch (rerr) {
                var eNote = document.createElement('div');
                eNote.className = 'notice danger';
                eNote.textContent = rerr.message;
                trackResult.appendChild(eNote);
                rBtn.disabled = false;
              }
            });
            trackResult.appendChild(retForm);
          }
        } catch (err) {
          var errBox = document.createElement('div');
          errBox.className = 'notice danger';
          errBox.style.marginBottom = '0';
          errBox.textContent = err.message;
          trackResult.appendChild(errBox);
        }
      });

      async function loadSubscriptionPlans() {
        var sec = document.getElementById('plans-section');
        var grid = document.getElementById('plans-grid');
        var msg = document.getElementById('plans-msg');
        if (!sec || !grid) return;
        try {
          var data = await api('/api/storefront/plans');
          var plans = data.plans || [];
          if (plans.length === 0) {
            sec.classList.add('hidden');
            return;
          }
          clearEl(grid);
          plans.forEach(function (pl) {
            var card = document.createElement('div');
            card.className = 'card';
            var title = document.createElement('div');
            title.className = 'card-title';
            title.textContent = pl.name;
            var price = document.createElement('div');
            price.className = 'price';
            price.textContent = fmtMoney(pl.price, pl.currency) + ' / ' + pl.billingInterval;
            var desc = document.createElement('div');
            desc.className = 'meta';
            desc.textContent = pl.description || (pl.trialDays > 0 ? (pl.trialDays + '-day free trial') : 'Cancel or pause anytime in My Account');
            var btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'primary sm';
            btn.textContent = 'Subscribe';
            btn.disabled = !data.checkoutAvailable;
            btn.addEventListener('click', async function () {
              var emailInput = document.getElementById('plan-email-input');
              var nameInput = document.getElementById('plan-name-input');
              var email = emailInput ? emailInput.value.trim() : '';
              if (!email) {
                if (msg) msg.textContent = 'Enter your email above to subscribe to ' + pl.name + '.';
                if (emailInput) emailInput.focus();
                return;
              }
              btn.disabled = true;
              if (msg) msg.textContent = 'Subscribing to ' + pl.name + '…';
              try {
                var fullName = nameInput ? nameInput.value.trim() : '';
                var parts = fullName.split(/\\s+/).filter(Boolean);
                var subRes = await api('/api/storefront/subscriptions', {
                  method: 'POST',
                  headers: {
                    'Content-Type': 'application/json',
                    'Idempotency-Key': nextIdemKey()
                  },
                  body: JSON.stringify({
                    planId: pl.id,
                    email: email,
                    firstName: parts[0] || undefined,
                    lastName: parts.slice(1).join(' ') || undefined
                  })
                });
                if (msg) {
                  msg.textContent = 'Subscribed to ' + pl.name + ' (ID: ' + subRes.subscription.id + '). Manage anytime in My Account.';
                }
              } catch (serr) {
                if (msg) msg.textContent = serr.message;
              } finally {
                btn.disabled = !data.checkoutAvailable;
              }
            });
            card.appendChild(title);
            card.appendChild(price);
            card.appendChild(desc);
            card.appendChild(btn);
            grid.appendChild(card);
          });
          sec.classList.remove('hidden');
        } catch (_e) {
          sec.classList.add('hidden');
        }
      }

      var demoBar = document.getElementById('demo-region-bar');
      if (demoBar) {
        demoBar.addEventListener('click', async function (ev) {
          var btn = ev.target && ev.target.closest ? ev.target.closest('button[data-demo-region]') : null;
          if (!btn) return;
          var regionId = btn.getAttribute('data-demo-region');
          if (!regionId) return;
          btn.disabled = true;
          try {
            await api('/api/demo/switch-region', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ region: regionId })
            });
            window.location.href = '/shop';
          } catch (_err) {
            btn.disabled = false;
          }
        });
      }

      void init();
      void loadSubscriptionPlans();
    })();
  </script>
</body>
</html>`;

  const csp = [
    "default-src 'self'",
    `script-src 'nonce-${nonce}'`,
    `style-src 'nonce-${nonce}'`,
    "connect-src 'self'",
    "img-src 'self' data: https:",
    "manifest-src 'self'",
    "frame-ancestors 'none'",
    "base-uri 'self'",
    "form-action 'self'",
  ].join('; ');

  return { html, csp };
}
