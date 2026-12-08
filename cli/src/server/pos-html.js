/**
 * Offline-First Retail Point-of-Sale (`GET /pos`) for StateSet iCommerce Server.
 *
 * - Zero external dependencies, CSP-nonce hardened, touch-optimized register UI
 * - Supports USB/Bluetooth barcode scanners (SKU + Enter), touch product tiles,
 *   promo codes, gift card redemption, and pure BigInt cash tender/change math
 * - Shares live SQLite inventory & orders with `/shop` and `/mcp` (zero oversells)
 */

import crypto from 'node:crypto';
import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from './storefront.js';

function escapeHtml(val) {
  return String(val ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/**
 * Pure BigInt exact-decimal cash tender & change-due calculation (zero floats).
 *
 * @param {string} totalStr
 * @param {string} tenderedStr
 * @param {string} [currency='USD']
 */
export function calculateCashChange(totalStr, tenderedStr, currency = 'USD') {
  const decimals = currencyMinorDecimals(currency);
  const totalScaled = parseDecimalToScaled(totalStr, 'total');
  const tenderedScaled = parseDecimalToScaled(tenderedStr, 'tenderedAmount');
  if (tenderedScaled < totalScaled) {
    return {
      sufficient: false,
      currency: String(currency || 'USD').toUpperCase(),
      total: formatScaledDecimal(totalScaled, decimals),
      tendered: formatScaledDecimal(tenderedScaled, decimals),
      changeDue: formatScaledDecimal(0n, decimals),
      shortfall: formatScaledDecimal(totalScaled - tenderedScaled, decimals),
    };
  }
  return {
    sufficient: true,
    currency: String(currency || 'USD').toUpperCase(),
    total: formatScaledDecimal(totalScaled, decimals),
    tendered: formatScaledDecimal(tenderedScaled, decimals),
    changeDue: formatScaledDecimal(tenderedScaled - totalScaled, decimals),
    shortfall: formatScaledDecimal(0n, decimals),
  };
}

/**
 * Render the CSP-nonce-hardened Retail Point-of-Sale web application (`GET /pos`).
 *
 * @param {{
 *   serverName?: string,
 *   currency?: string,
 *   locale?: string,
 *   accentColor?: string,
 *   allowApply?: boolean,
 * }} [opts]
 */
export function renderPosRegister({
  serverName = 'StateSet POS',
  currency = 'USD',
  locale = 'en-US',
  accentColor = '#10b981',
  allowApply = false,
  stripeTerminalEnabled = false,
} = {}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const safeName = escapeHtml(serverName);
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || ''))
    ? String(accentColor).toLowerCase()
    : '#10b981';

  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>${safeName} — Point of Sale</title>
  <style nonce="${nonce}">
    :root {
      --bg: #090d16; --panel: #111827; --panel-2: #1f2937; --border: #2b3648;
      --ink: #f8fafc; --muted: #94a3b8; --accent: ${safeAccent};
      --ok: #22c55e; --warn: #f59e0b; --danger: #ef4444;
    }
    * { box-sizing: border-box; }
    body { margin: 0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: var(--bg); color: var(--ink); }
    .topbar { display: flex; justify-content: space-between; align-items: center; padding: 12px 18px; border-bottom: 1px solid var(--border); background: var(--panel); gap: 12px; flex-wrap: wrap; }
    .title { font-size: 1.1rem; font-weight: 700; display: flex; align-items: center; gap: 10px; }
    .badge { padding: 3px 10px; border-radius: 999px; font-size: 12px; font-weight: 600; background: var(--panel-2); color: var(--muted); }
    .badge.ok { background: #14532d; color: #86efac; }
    .badge.warn { background: #78350f; color: #fde68a; }
    .wrap { max-width: 1400px; margin: 0 auto; padding: 16px; }
    .hidden { display: none !important; }
    .auth-card { max-width: 420px; margin: 60px auto; background: var(--panel); border: 1px solid var(--border); border-radius: 14px; padding: 24px; display: flex; flex-direction: column; gap: 12px; }
    .pos-grid { display: grid; grid-template-columns: minmax(0, 1fr) 410px; gap: 16px; align-items: start; }
    @media (max-width: 960px) { .pos-grid { grid-template-columns: 1fr; } }
    .card { background: var(--panel); border: 1px solid var(--border); border-radius: 14px; padding: 16px; }
    input, select, button { font: inherit; border-radius: 10px; border: 1px solid var(--border); padding: 10px 12px; background: var(--bg); color: var(--ink); }
    input { width: 100%; }
    button { cursor: pointer; font-weight: 600; background: var(--panel-2); }
    button.primary { background: var(--accent); border-color: var(--accent); color: #fff; }
    button.lg { padding: 14px 16px; font-size: 1rem; width: 100%; }
    button.sm { padding: 6px 10px; font-size: 0.85rem; }
    button:disabled { opacity: 0.45; cursor: not-allowed; }
    .scan-row { display: flex; gap: 8px; margin-bottom: 14px; }
    .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(156px, 1fr)); gap: 10px; }
    .tile { background: var(--panel-2); border: 1px solid var(--border); border-radius: 12px; padding: 12px; text-align: left; display: flex; flex-direction: column; gap: 6px; min-height: 118px; }
    .tile:hover { border-color: var(--accent); }
    .tile-img { width: 100%; height: 86px; object-fit: cover; border-radius: 8px; }
    .tile-name { font-weight: 700; font-size: 0.92rem; line-height: 1.25; }
    .tile-sku { font-family: ui-monospace, monospace; font-size: 11px; color: var(--muted); }
    .tile-price { font-weight: 800; font-size: 1.02rem; color: var(--accent); margin-top: auto; }
    .ticket { display: flex; flex-direction: column; gap: 12px; position: sticky; top: 14px; }
    .line { display: flex; justify-content: space-between; align-items: center; gap: 8px; font-size: 0.92rem; }
    .ticket-item { padding: 8px 0; border-bottom: 1px solid var(--border); display: flex; flex-direction: column; gap: 4px; }
    .qty-row { display: flex; align-items: center; gap: 6px; }
    .totals { border-top: 1px solid var(--border); padding-top: 10px; display: flex; flex-direction: column; gap: 6px; }
    .grand { font-size: 1.25rem; font-weight: 800; padding-top: 6px; border-top: 1px solid var(--border); }
    .row { display: flex; gap: 8px; flex-wrap: wrap; }
    .notice { padding: 10px 12px; border-radius: 10px; font-size: 0.9rem; border: 1px solid var(--border); background: var(--panel-2); }
    .notice.ok { border-color: var(--ok); color: #86efac; }
    .notice.danger { border-color: var(--danger); color: #fca5a5; }
  </style>
</head>
<body>
  <header class="topbar">
    <div class="title">
      <span>${safeName} · POS Register</span>
      <span id="pos-currency" class="badge">${escapeHtml(currency)}</span>
      <span class="badge ${allowApply ? 'ok' : 'warn'}">${allowApply ? 'Live Register' : 'Preview Only'}</span>
      <span id="pos-net-badge" class="badge ok">Online</span>
      <button id="pos-sync-queue-btn" class="sm hidden" type="button">Sync Offline Queue (0)</button>
    </div>
    <div class="row">
      <a href="/" style="color:var(--muted);text-decoration:none;font-size:13px;padding:6px 10px">Dashboard</a>
      <a href="/shop" target="_blank" rel="noopener" style="color:var(--muted);text-decoration:none;font-size:13px;padding:6px 10px">Storefront</a>
      <button id="pos-logout" class="sm hidden" type="button">Lock Register</button>
    </div>
  </header>

  <div class="wrap">
    <section id="pos-auth" class="auth-card hidden">
      <h2 style="margin:0;font-size:1.15rem">Cashier / Operator Sign-In</h2>
      <div style="color:var(--muted);font-size:0.88rem">Enter an operator or admin server token to unlock the offline-capable POS register.</div>
      <input id="pos-token" type="password" placeholder="ss_srv_..." autocomplete="off" />
      <button id="pos-login-btn" class="primary" type="button">Unlock Register</button>
      <div id="pos-auth-msg" style="color:#fca5a5;font-size:0.85rem"></div>
    </section>

    <main id="pos-app" class="pos-grid hidden">
      <section class="card">
        <div class="scan-row">
          <input id="scan-input" type="search" placeholder="Scan barcode / SKU + Enter, or search products…" autocomplete="off" />
          <button id="scan-btn" type="button" class="primary">Add SKU</button>
          <button id="reload-btn" type="button">Refresh</button>
        </div>
        <div id="scan-msg" style="color:var(--muted);font-size:0.85rem;margin-bottom:10px"></div>
        <div id="tiles" class="tiles"></div>
      </section>

      <aside class="card ticket">
        <div class="line">
          <strong>Current Ticket</strong>
          <button id="clear-ticket-btn" class="sm" type="button">Clear</button>
        </div>
        <div id="ticket-items"></div>

        <div class="row">
          <input id="pos-email" type="email" placeholder="Customer email (optional — walk-in default)" />
        </div>
        <div class="row">
          <input id="pos-coupon" type="text" placeholder="Promo code" style="flex:1" />
          <input id="pos-gc" type="text" placeholder="Gift card" style="flex:1" />
          <button id="pos-recalc" class="sm" type="button">Apply</button>
        </div>

        <div id="pos-totals" class="totals hidden"></div>

        <div class="row">
          <select id="pos-method" style="flex:1">
            <option value="cash">Cash</option>
            <option value="card">Card / Tap Terminal</option>
            ${stripeTerminalEnabled ? '<option value="card_present">Stripe Terminal (Card Present)</option>' : ''}
            <option value="gift_card">Gift Card</option>
          </select>
          <input id="pos-tendered" type="text" placeholder="Cash tendered (e.g. 50.00)" style="flex:1" />
        </div>
        <div id="pos-quick-cash" class="row">
          <button type="button" class="sm" data-cash="exact">Exact</button>
          <button type="button" class="sm" data-cash="10">10</button>
          <button type="button" class="sm" data-cash="20">20</button>
          <button type="button" class="sm" data-cash="50">50</button>
          <button type="button" class="sm" data-cash="100">100</button>
        </div>

        <div id="pos-error" class="notice danger hidden"></div>
        <button id="pos-charge-btn" class="primary lg" type="button" disabled>Complete Sale</button>
        <div id="pos-receipt" class="notice ok hidden"></div>
      </aside>
    </main>
  </div>

  <script nonce="${nonce}">
    (function () {
      var authCard = document.getElementById('pos-auth');
      var authMsg = document.getElementById('pos-auth-msg');
      var appEl = document.getElementById('pos-app');
      var logoutBtn = document.getElementById('pos-logout');
      var tilesEl = document.getElementById('tiles');
      var scanInput = document.getElementById('scan-input');
      var scanMsg = document.getElementById('scan-msg');
      var ticketItemsEl = document.getElementById('ticket-items');
      var totalsEl = document.getElementById('pos-totals');
      var chargeBtn = document.getElementById('pos-charge-btn');
      var errBox = document.getElementById('pos-error');
      var receiptBox = document.getElementById('pos-receipt');
      var methodSel = document.getElementById('pos-method');
      var tenderedInput = document.getElementById('pos-tendered');
      var netBadge = document.getElementById('pos-net-badge');
      var syncQueueBtn = document.getElementById('pos-sync-queue-btn');
      var allowApply = ${allowApply ? 'true' : 'false'};
      var curCurrency = '${escapeHtml(currency)}';
      var curLocale = '${escapeHtml(locale)}';
      var CATALOG_KEY = 'stateset_pos_catalog_v1';
      var QUEUE_KEY = 'stateset_pos_offline_queue_v1';
      var products = [];
      var ticket = [];
      var latestQuote = null;
      var offlineQueue = [];
      try {
        var savedQueue = JSON.parse(window.localStorage.getItem(QUEUE_KEY) || '[]');
        if (Array.isArray(savedQueue)) offlineQueue = savedQueue;
      } catch (_e) {}

      function persistQueue() {
        try { window.localStorage.setItem(QUEUE_KEY, JSON.stringify(offlineQueue)); } catch (_e) {}
        if (offlineQueue.length > 0) {
          syncQueueBtn.textContent = 'Sync Offline Queue (' + offlineQueue.length + ')';
          syncQueueBtn.classList.remove('hidden');
        } else {
          syncQueueBtn.classList.add('hidden');
        }
      }
      function updateNetStatus() {
        var online = navigator.onLine !== false;
        netBadge.textContent = online ? 'Online' : 'Offline Mode';
        netBadge.className = 'badge ' + (online ? 'ok' : 'warn');
      }
      function nextPosIdemKey() {
        return 'pos_' + Date.now().toString(36) + '_' + Math.random().toString(36).slice(2, 10);
      }
      async function syncOfflineQueue() {
        if (offlineQueue.length === 0 || navigator.onLine === false) return;
        syncQueueBtn.disabled = true;
        var remaining = [];
        var syncedCount = 0;
        for (var i = 0; i < offlineQueue.length; i++) {
          var item = offlineQueue[i];
          try {
            await api('/api/pos/checkout', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json', 'Idempotency-Key': item.idempotencyKey },
              body: JSON.stringify(item.payload)
            });
            syncedCount += 1;
          } catch (_e) {
            remaining.push(item);
          }
        }
        offlineQueue = remaining;
        persistQueue();
        syncQueueBtn.disabled = false;
        if (syncedCount > 0) {
          scanMsg.textContent = 'Synced ' + syncedCount + ' queued offline sale(s).';
          await loadCatalog().catch(function () {});
        }
      }
      window.addEventListener('online', function () { updateNetStatus(); void syncOfflineQueue(); });
      window.addEventListener('offline', updateNetStatus);
      syncQueueBtn.addEventListener('click', function () { void syncOfflineQueue(); });
      updateNetStatus();
      persistQueue();

      function clearEl(el) { while (el.firstChild) el.removeChild(el.firstChild); }
      function fmt(amt, cur) {
        var c = cur || curCurrency;
        var n = Number(amt);
        if (!Number.isFinite(n)) return c + ' ' + amt;
        try { return new Intl.NumberFormat(curLocale, { style: 'currency', currency: c }).format(n); }
        catch (_e) { return c + ' ' + amt; }
      }
      async function api(p, opts) {
        var res = await fetch(p, Object.assign({ credentials: 'same-origin' }, opts || {}));
        var data = await res.json().catch(function () { return {}; });
        if (!res.ok) throw new Error(data.error || ('HTTP ' + res.status));
        return data;
      }

      function renderTiles(filter) {
        clearEl(tilesEl);
        var q = String(filter || '').trim().toLowerCase();
        var list = q
          ? products.filter(function (p) { return (p.name + ' ' + p.sku).toLowerCase().includes(q); })
          : products;
        list.forEach(function (prod) {
          var b = document.createElement('button');
          b.type = 'button';
          b.className = 'tile';
          b.disabled = !prod.inStock;
          if (prod.imageUrl) {
            var img = document.createElement('img');
            img.className = 'tile-img';
            img.src = prod.imageUrl;
            img.alt = prod.name;
            b.appendChild(img);
          }
          var nm = document.createElement('div');
          nm.className = 'tile-name';
          nm.textContent = prod.name;
          var sk = document.createElement('div');
          sk.className = 'tile-sku';
          sk.textContent = prod.sku + (prod.availableQty !== null ? (' · ' + prod.availableQty + ' avail') : '');
          var pr = document.createElement('div');
          pr.className = 'tile-price';
          pr.textContent = fmt(prod.price, prod.currency);
          b.appendChild(nm);
          b.appendChild(sk);
          b.appendChild(pr);
          b.addEventListener('click', function () { addSku(prod); });
          tilesEl.appendChild(b);
        });
      }

      function addSku(prod) {
        receiptBox.classList.add('hidden');
        errBox.classList.add('hidden');
        var ex = ticket.find(function (t) { return t.sku === prod.sku; });
        if (ex) {
          if (prod.availableQty !== null && ex.quantity >= prod.availableQty) return;
          ex.quantity += 1;
        } else {
          ticket.push({ sku: prod.sku, name: prod.name, price: prod.price, quantity: 1 });
        }
        void refreshTicket();
      }

      async function refreshTicket() {
        clearEl(ticketItemsEl);
        if (ticket.length === 0) {
          var em = document.createElement('div');
          em.style.color = 'var(--muted)';
          em.style.fontSize = '0.9rem';
          em.textContent = 'Scan a barcode or tap a product tile to begin a sale.';
          ticketItemsEl.appendChild(em);
          totalsEl.classList.add('hidden');
          chargeBtn.disabled = true;
          latestQuote = null;
          return;
        }
        ticket.forEach(function (it) {
          var row = document.createElement('div');
          row.className = 'ticket-item';
          var top = document.createElement('div');
          top.className = 'line';
          var nm = document.createElement('span');
          nm.textContent = it.name;
          var pr = document.createElement('span');
          pr.textContent = fmt(it.price, curCurrency);
          top.appendChild(nm); top.appendChild(pr);
          var qRow = document.createElement('div');
          qRow.className = 'qty-row';
          var m = document.createElement('button'); m.type = 'button'; m.className = 'sm'; m.textContent = '-';
          m.addEventListener('click', function () { it.quantity -= 1; if (it.quantity <= 0) ticket = ticket.filter(function (x) { return x.sku !== it.sku; }); void refreshTicket(); });
          var q = document.createElement('span'); q.style.color = 'var(--muted)'; q.textContent = 'Qty ' + it.quantity;
          var p = document.createElement('button'); p.type = 'button'; p.className = 'sm'; p.textContent = '+';
          p.addEventListener('click', function () { it.quantity += 1; void refreshTicket(); });
          qRow.appendChild(m); qRow.appendChild(q); qRow.appendChild(p);
          row.appendChild(top); row.appendChild(qRow);
          ticketItemsEl.appendChild(row);
        });

        try {
          var qRes = await api('/api/storefront/quote', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              items: ticket.map(function (t) { return { sku: t.sku, quantity: t.quantity }; }),
              couponCode: document.getElementById('pos-coupon').value.trim() || undefined,
              giftCardCode: document.getElementById('pos-gc').value.trim() || undefined,
              inPerson: true
            })
          });
          latestQuote = qRes.quote;
          clearEl(totalsEl);
          function addRow(l, v, g) {
            var r = document.createElement('div'); r.className = g ? 'line grand' : 'line';
            var a = document.createElement('span'); a.textContent = l;
            var b = document.createElement('span'); b.textContent = v;
            r.appendChild(a); r.appendChild(b); totalsEl.appendChild(r);
          }
          addRow('Subtotal', fmt(latestQuote.subtotal, latestQuote.currency), false);
          if (Number(latestQuote.discountAmount) > 0) addRow('Discount', '-' + fmt(latestQuote.discountAmount, latestQuote.currency), false);
          if (latestQuote.taxRateBps > 0) addRow('Tax', fmt(latestQuote.taxAmount, latestQuote.currency), false);
          if (Number(latestQuote.giftCardApplied) > 0) addRow('Gift Card', '-' + fmt(latestQuote.giftCardApplied, latestQuote.currency), false);
          addRow('Amount Due', fmt(latestQuote.amountDue, latestQuote.currency), true);
          totalsEl.classList.remove('hidden');
          chargeBtn.disabled = !allowApply;
        } catch (err) {
          errBox.textContent = err.message;
          errBox.classList.remove('hidden');
        }
      }

      async function loadCatalog() {
        try {
          var cfg = await api('/api/storefront/config').catch(function () { return null; });
          if (cfg && cfg.currency) {
            curCurrency = cfg.currency;
            curLocale = cfg.locale || curLocale;
            document.getElementById('pos-currency').textContent = curCurrency;
          }
          var data = await api('/api/storefront/products?limit=250');
          products = data.products || [];
          try { window.localStorage.setItem(CATALOG_KEY, JSON.stringify(products)); } catch (_e) {}
        } catch (_e) {
          try {
            var cached = JSON.parse(window.localStorage.getItem(CATALOG_KEY) || '[]');
            if (Array.isArray(cached) && cached.length > 0) {
              products = cached;
              scanMsg.textContent = 'Offline catalog loaded from device cache.';
            }
          } catch (_e2) {}
        }
        renderTiles(scanInput.value);
      }

      async function checkSession() {
        try {
          var me = await api('/api/auth/me');
          if (me && me.authenticated) {
            authCard.classList.add('hidden');
            appEl.classList.remove('hidden');
            logoutBtn.classList.remove('hidden');
            await loadCatalog();
            await refreshTicket();
            scanInput.focus();
            return;
          }
        } catch (_e) {}
        authCard.classList.remove('hidden');
        appEl.classList.add('hidden');
        logoutBtn.classList.add('hidden');
      }

      document.getElementById('pos-login-btn').addEventListener('click', async function () {
        authMsg.textContent = '';
        try {
          await api('/api/auth/login', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ token: document.getElementById('pos-token').value.trim() })
          });
          document.getElementById('pos-token').value = '';
          await checkSession();
        } catch (err) { authMsg.textContent = err.message; }
      });

      logoutBtn.addEventListener('click', function () {
        api('/api/auth/logout', { method: 'POST' }).finally(checkSession);
      });

      function handleScanAdd() {
        var raw = scanInput.value.trim();
        if (!raw) return;
        var exact = products.find(function (p) { return p.sku.toLowerCase() === raw.toLowerCase(); });
        if (exact && exact.inStock) {
          addSku(exact);
          scanMsg.textContent = 'Added ' + exact.name + ' (' + exact.sku + ')';
          scanInput.value = '';
          renderTiles('');
        } else {
          renderTiles(raw);
          scanMsg.textContent = exact ? (exact.sku + ' is out of stock') : ('Filtered catalog for "' + raw + '"');
        }
      }
      document.getElementById('scan-btn').addEventListener('click', handleScanAdd);
      scanInput.addEventListener('keydown', function (ev) { if (ev.key === 'Enter') { ev.preventDefault(); handleScanAdd(); } });
      scanInput.addEventListener('input', function () { renderTiles(scanInput.value); });
      document.getElementById('reload-btn').addEventListener('click', function () { void loadCatalog(); });
      document.getElementById('clear-ticket-btn').addEventListener('click', function () { ticket = []; void refreshTicket(); });
      document.getElementById('pos-recalc').addEventListener('click', function () { void refreshTicket(); });

      document.getElementById('pos-quick-cash').addEventListener('click', function (ev) {
        var btn = ev.target && ev.target.closest ? ev.target.closest('button[data-cash]') : null;
        if (!btn) return;
        var val = btn.getAttribute('data-cash');
        tenderedInput.value = val === 'exact' ? (latestQuote ? latestQuote.amountDue : '0') : val;
      });

      chargeBtn.addEventListener('click', async function () {
        errBox.classList.add('hidden');
        receiptBox.classList.add('hidden');
        chargeBtn.disabled = true;
        var idemKey = nextPosIdemKey();
        var payload = {
          items: ticket.map(function (t) { return { sku: t.sku, quantity: t.quantity }; }),
          paymentMethod: methodSel.value,
          tenderedAmount: methodSel.value === 'cash' && tenderedInput.value.trim() ? tenderedInput.value.trim() : undefined,
          customerEmail: document.getElementById('pos-email').value.trim() || undefined,
          couponCode: document.getElementById('pos-coupon').value.trim() || undefined,
          giftCardCode: document.getElementById('pos-gc').value.trim() || undefined
        };
        try {
          var res = await api('/api/pos/checkout', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', 'Idempotency-Key': idemKey },
            body: JSON.stringify(payload)
          });
          clearEl(receiptBox);
          var txt = document.createElement('span');
          var changeTxt = res.cash && Number(res.cash.changeDue) > 0 ? (' · Change Due: ' + fmt(res.cash.changeDue, res.quote.currency)) : '';
          txt.textContent = 'Sale Complete: ' + res.order.orderNumber + ' (' + fmt(res.quote.total, res.quote.currency) + ')' + changeTxt + ' · ';
          receiptBox.appendChild(txt);
          if (res.receiptUrl) {
            var a = document.createElement('a');
            a.href = res.receiptUrl; a.target = '_blank'; a.rel = 'noopener';
            a.style.color = '#86efac'; a.textContent = 'Print Receipt';
            receiptBox.appendChild(a);
          }
          receiptBox.classList.remove('hidden');
          ticket = [];
          tenderedInput.value = '';
          await loadCatalog();
          await refreshTicket();
          scanInput.focus();
        } catch (err) {
          if (navigator.onLine === false || (err && err.name === 'TypeError')) {
            offlineQueue.push({ idempotencyKey: idemKey, payload: payload, queuedAt: new Date().toISOString() });
            persistQueue();
            clearEl(receiptBox);
            receiptBox.textContent = 'Network offline — sale queued locally (' + idemKey + '). Will sync automatically when back online.';
            receiptBox.classList.remove('hidden');
            ticket = [];
            tenderedInput.value = '';
            await refreshTicket();
            return;
          }
          errBox.textContent = err.message;
          errBox.classList.remove('hidden');
          chargeBtn.disabled = !allowApply;
        }
      });

      void checkSession();
    })();
  </script>
</body>
</html>`;

  const csp = [
    "default-src 'self'",
    `script-src 'nonce-${nonce}'`,
    `style-src 'nonce-${nonce}'`,
    "connect-src 'self'",
    "img-src 'self' https: data:",
    "frame-ancestors 'none'",
    "base-uri 'self'",
    "form-action 'self'",
  ].join('; ');

  return { html, csp };
}
