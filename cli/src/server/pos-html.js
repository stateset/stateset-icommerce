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
import { resolveStorefrontLanguage } from './storefront-i18n.js';

export const POS_QR_PAYMENT_METHODS = Object.freeze([
  'pix_qr',
  'upi_qr',
  'sepa_qr',
  'promptpay_qr',
  'paynow_qr',
]);

export const POS_PAYMENT_METHODS = Object.freeze([
  'cash',
  'card',
  'card_present',
  'gift_card',
  'split',
  ...POS_QR_PAYMENT_METHODS,
  'other',
]);

/**
 * Return localized quick-cash denomination buttons for a given ISO-4217 currency.
 *
 * @param {string} [currency='USD']
 * @returns {string[]}
 */
export function getQuickCashDenominations(currency = 'USD') {
  const cur = String(currency || 'USD')
    .trim()
    .toUpperCase();
  if (cur === 'JPY') return ['1000', '2000', '5000', '10000'];
  if (cur === 'KRW') return ['5000', '10000', '50000', '100000'];
  if (cur === 'INR') return ['100', '200', '500', '2000'];
  if (cur === 'IDR') return ['20000', '50000', '100000', '200000'];
  if (cur === 'VND') return ['50000', '100000', '200000', '500000'];
  if (cur === 'THB') return ['100', '500', '1000', '2000'];
  if (cur === 'SAR' || cur === 'AED') return ['50', '100', '200', '500'];
  if (cur === 'ZAR' || cur === 'MXN' || cur === 'KES') return ['50', '100', '200', '500'];
  if (cur === 'NGN') return ['1000', '5000', '10000', '20000'];
  return ['10', '20', '50', '100'];
}

/**
 * Pure BigInt split-tender validation & change calculation (zero floats).
 *
 * @param {string} totalStr
 * @param {Array<{ method: string, amount: string }>} splitPayments
 * @param {string} [currency='USD']
 */
export function calculateSplitTender(totalStr, splitPayments, currency = 'USD') {
  const cur = String(currency || 'USD')
    .trim()
    .toUpperCase();
  const decimals = currencyMinorDecimals(cur);
  const totalScaled = parseDecimalToScaled(totalStr, 'total');
  if (!Array.isArray(splitPayments) || splitPayments.length === 0) {
    throw new Error('splitPayments must be a non-empty array of { method, amount } entries.');
  }
  let sumScaled = 0n;
  let cashScaled = 0n;
  const legs = [];
  for (const raw of splitPayments) {
    const method = String(raw?.method || '')
      .trim()
      .toLowerCase();
    if (!POS_PAYMENT_METHODS.includes(method) || method === 'split') {
      throw new Error(`Unsupported split tender payment method: "${method}".`);
    }
    const amtScaled = parseDecimalToScaled(String(raw?.amount ?? ''), 'splitPayment.amount');
    if (amtScaled <= 0n) {
      throw new Error('Each split payment leg requires a positive decimal amount.');
    }
    sumScaled += amtScaled;
    if (method === 'cash') cashScaled += amtScaled;
    legs.push({
      method,
      amount: formatScaledDecimal(amtScaled, decimals),
    });
  }
  if (sumScaled < totalScaled) {
    return {
      sufficient: false,
      currency: cur,
      total: formatScaledDecimal(totalScaled, decimals),
      tendered: formatScaledDecimal(sumScaled, decimals),
      changeDue: formatScaledDecimal(0n, decimals),
      shortfall: formatScaledDecimal(totalScaled - sumScaled, decimals),
      legs,
    };
  }
  const excess = sumScaled - totalScaled;
  if (excess > cashScaled) {
    throw new Error(
      `Non-cash split tender legs exceed amount due by ${formatScaledDecimal(excess - cashScaled, decimals)} ${cur}.`,
    );
  }
  return {
    sufficient: true,
    currency: cur,
    total: formatScaledDecimal(totalScaled, decimals),
    tendered: formatScaledDecimal(sumScaled, decimals),
    changeDue: formatScaledDecimal(excess, decimals),
    shortfall: formatScaledDecimal(0n, decimals),
    legs,
  };
}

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
  lang = null,
  accentColor = '#10b981',
  allowApply = false,
  pricesIncludeTax = false,
  stripeTerminalEnabled = false,
  bankPaymentConfig = {},
} = {}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const i18n = resolveStorefrontLanguage({ lang, locale });
  const safeName = escapeHtml(serverName);
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || ''))
    ? String(accentColor).toLowerCase()
    : '#10b981';
  const quickCashBtns = getQuickCashDenominations(currency)
    .map(
      (amt) =>
        `<button type="button" class="sm" data-cash="${escapeHtml(amt)}">${escapeHtml(amt)}</button>`,
    )
    .join('\n          ');
  const cfg = bankPaymentConfig || {};
  const qrRailLabels = [
    ['pix_qr', 'Pix QR (Brazil)', Boolean(cfg.pixKey)],
    ['upi_qr', 'UPI QR (India)', Boolean(cfg.upiVpa)],
    ['sepa_qr', 'SEPA GiroCode QR (EU/DACH)', Boolean(cfg.sepaIban)],
    ['promptpay_qr', 'PromptPay QR (Thailand)', Boolean(cfg.promptPayTarget)],
    ['paynow_qr', 'PayNow QR (Singapore)', Boolean(cfg.payNowUen)],
  ];
  const qrOptionsHtml = qrRailLabels
    .map(
      ([val, label, configured]) =>
        `<option value="${val}">${escapeHtml(label)}${configured ? ' ✓' : ''}</option>`,
    )
    .join('\n            ');

  const html = `<!doctype html>
<html lang="${escapeHtml(i18n.lang)}" dir="${escapeHtml(i18n.dir)}">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <meta name="theme-color" content="${safeAccent}" />
  <meta name="apple-mobile-web-app-capable" content="yes" />
  <link rel="manifest" href="/pos/manifest.webmanifest" />
  <link rel="icon" type="image/svg+xml" href="/pos/icon.svg" />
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
    .modal-backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.72); display: flex; align-items: center; justify-content: center; padding: 16px; z-index: 40; }
    .modal-card { width: 100%; max-width: 420px; background: var(--panel); border: 1px solid var(--border); border-radius: 16px; padding: 20px; display: flex; flex-direction: column; gap: 12px; align-items: center; text-align: center; }
    .qr-stage { background: #ffffff; padding: 12px; border-radius: 12px; display: inline-flex; align-items: center; justify-content: center; }
    .mono-box { width: 100%; font-family: ui-monospace, monospace; font-size: 11px; background: var(--bg); border: 1px solid var(--border); border-radius: 8px; padding: 8px; word-break: break-all; color: var(--muted); }
  </style>
</head>
<body>
  <header class="topbar">
    <div class="title">
      <span>${safeName} · POS Register</span>
      <span id="pos-currency" class="badge">${escapeHtml(currency)}</span>
      <span class="badge ${allowApply ? 'ok' : 'warn'}">${allowApply ? 'Live Register' : 'Preview Only'}</span>
      <span id="pos-net-badge" class="badge ok">Online</span>
      <span id="pos-shift-badge" class="badge hidden">No Open Shift</span>
      <button id="pos-shift-btn" class="sm hidden" type="button">Cash Drawer / Z-Report</button>
      <button id="pos-ops-btn" class="sm hidden" type="button">Refund / Pickup</button>
      <a id="pos-labels-link" href="/api/pos/labels?layout=thermal" target="_blank" rel="noopener" class="badge hidden" style="text-decoration:none;color:var(--ink)">Print Labels</a>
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
            ${qrOptionsHtml}
            <option value="split">Split Tender (Cash + Card/QR)</option>
            <option value="gift_card">Gift Card</option>
          </select>
          <input id="pos-tendered" type="text" placeholder="Cash tendered" style="flex:1" />
        </div>
        <div id="pos-split-box" class="row hidden">
          <input id="pos-split-cash" type="text" placeholder="Cash leg amount" style="flex:1" />
          <select id="pos-split-second-method" style="flex:1">
            <option value="card">Card</option>
            ${qrOptionsHtml}
          </select>
          <input id="pos-split-second-amount" type="text" placeholder="Second leg amount" style="flex:1" />
        </div>
        <div id="pos-quick-cash" class="row">
          <button type="button" class="sm" data-cash="exact">Exact</button>
          ${quickCashBtns}
        </div>
        <div class="row">
          <button id="pos-show-qr-btn" type="button" class="hidden" style="width:100%">Show Customer QR Terminal</button>
        </div>

        <div id="pos-error" class="notice danger hidden"></div>
        <button id="pos-charge-btn" class="primary lg" type="button" disabled>Complete Sale</button>
        <div id="pos-receipt" class="notice ok hidden"></div>
      </aside>
    </main>
  </div>

  <div id="pos-qr-modal" class="modal-backdrop hidden" role="dialog" aria-modal="true" aria-label="Customer QR Payment Terminal">
    <div class="modal-card">
      <strong id="pos-qr-title" style="font-size:1.1rem">Scan to Pay</strong>
      <div id="pos-qr-amount" style="font-size:1.45rem;font-weight:800;color:var(--accent)"></div>
      <div id="pos-qr-stage" class="qr-stage"></div>
      <div id="pos-qr-instructions" style="font-size:0.86rem;color:var(--muted)"></div>
      <div id="pos-qr-payload" class="mono-box"></div>
      <div class="row" style="width:100%">
        <button id="pos-qr-confirm-btn" type="button" class="primary" style="flex:1">Payment Received — Complete Sale</button>
        <button id="pos-qr-close-btn" type="button">Close</button>
      </div>
    </div>
  </div>

  <div id="pos-shift-modal" class="modal-backdrop hidden" role="dialog" aria-modal="true" aria-label="Cash Drawer Shift and Z-Report">
    <div class="modal-card" style="max-width:480px;text-align:left;align-items:stretch">
      <div class="line">
        <strong style="font-size:1.05rem">Cash Drawer Shift &amp; Z-Report</strong>
        <button id="pos-shift-close-modal" type="button" class="sm">Close</button>
      </div>
      <div class="row">
        <input id="pos-register-id" type="text" value="register-1" placeholder="Register ID (e.g. register-1)" style="flex:1" />
        <button id="pos-shift-refresh-btn" type="button" class="sm">Load</button>
      </div>
      <div id="pos-shift-status-box" class="notice">Checking register shift…</div>
      <div id="pos-shift-open-form" class="hidden" style="display:flex;flex-direction:column;gap:8px">
        <input id="pos-open-float" type="text" value="0.00" placeholder="Opening float (exact decimal, e.g. 200.00)" />
        <input id="pos-open-notes" type="text" placeholder="Opening note (optional)" />
        <button id="pos-open-shift-btn" type="button" class="primary">Open Cash Drawer Shift</button>
      </div>
      <div id="pos-shift-active-controls" class="hidden" style="display:flex;flex-direction:column;gap:10px">
        <div class="row">
          <select id="pos-cash-ev-type" style="flex:1">
            <option value="cash_out">Cash Drop / Paid Out (-)</option>
            <option value="cash_in">Cash Paid In (+)</option>
          </select>
          <input id="pos-cash-ev-amount" type="text" placeholder="Amount" style="flex:1" />
        </div>
        <div class="row">
          <input id="pos-cash-ev-note" type="text" placeholder="Reason (e.g. Safe drop, petty cash)" style="flex:1" />
          <button id="pos-cash-ev-btn" type="button" class="sm">Record</button>
        </div>
        <div style="border-top:1px solid var(--border);padding-top:10px;display:flex;flex-direction:column;gap:8px">
          <strong style="font-size:0.9rem">End of Shift — Count Drawer &amp; Print Z-Report</strong>
          <input id="pos-counted-cash" type="text" placeholder="Counted drawer cash (exact decimal)" />
          <div class="row">
            <button id="pos-close-shift-btn" type="button" class="primary" style="flex:1">Close Shift &amp; Print 80mm Z-Report</button>
            <a id="pos-live-z-link" href="#" target="_blank" rel="noopener" class="sm" style="display:inline-flex;align-items:center;padding:6px 10px;border:1px solid var(--border);border-radius:10px;color:var(--ink);text-decoration:none">X-Report</a>
          </div>
        </div>
      </div>
      <div id="pos-shift-msg" class="notice hidden"></div>
    </div>
  </div>

  <div id="pos-ops-modal" class="modal-backdrop hidden" role="dialog" aria-modal="true" aria-label="POS Refunds and In-Store Pickups">
    <div class="modal-card" style="max-width:500px;text-align:left;align-items:stretch">
      <div class="line">
        <strong style="font-size:1.05rem">In-Store Refunds &amp; Click-and-Collect Pickups</strong>
        <button id="pos-ops-close-modal" type="button" class="sm">Close</button>
      </div>
      <div style="border-top:1px solid var(--border);padding-top:10px;display:flex;flex-direction:column;gap:8px">
        <strong style="font-size:0.9rem">Process POS Refund &amp; Restock</strong>
        <div class="row">
          <input id="pos-refund-ref" type="text" placeholder="Order # or ID" style="flex:1" />
          <input id="pos-refund-amount" type="text" placeholder="Amount (blank = full)" style="flex:1" />
        </div>
        <div class="row">
          <select id="pos-refund-method" style="flex:1">
            <option value="cash">Cash (deducts from Shift Drawer)</option>
            <option value="card">Card</option>
            <option value="store_credit">Store Credit</option>
          </select>
          <input id="pos-refund-reason" type="text" placeholder="Reason (optional)" style="flex:1" />
        </div>
        <button id="pos-refund-submit-btn" type="button" class="primary">Issue Refund &amp; Restock</button>
        <div id="pos-refund-msg" class="notice hidden"></div>
      </div>
      <div style="border-top:1px solid var(--border);padding-top:10px;display:flex;flex-direction:column;gap:8px">
        <div class="line">
          <strong style="font-size:0.9rem">Click-and-Collect (BOPIS) Pickup Handoff</strong>
          <button id="pos-pickups-refresh-btn" type="button" class="sm">Refresh</button>
        </div>
        <div id="pos-pickups-list" style="font-size:0.84rem;color:var(--muted)">No pending pickups.</div>
        <div class="row">
          <input id="pos-pickup-ref" type="text" placeholder="Order # (or scan QR)" style="flex:1" />
          <input id="pos-pickup-code" type="text" placeholder="Pickup Code (PK-...)" style="flex:1" />
        </div>
        <button id="pos-pickup-complete-btn" type="button" class="primary">Verify &amp; Hand Off Order</button>
        <div id="pos-pickup-msg" class="notice hidden"></div>
      </div>
    </div>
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
      var curPricesIncludeTax = ${pricesIncludeTax ? 'true' : 'false'};
      var QR_METHODS = ['pix_qr', 'upi_qr', 'sepa_qr', 'promptpay_qr', 'paynow_qr'];
      var splitBox = document.getElementById('pos-split-box');
      var quickCashRow = document.getElementById('pos-quick-cash');
      var showQrBtn = document.getElementById('pos-show-qr-btn');
      var qrModal = document.getElementById('pos-qr-modal');
      var qrTitle = document.getElementById('pos-qr-title');
      var qrAmount = document.getElementById('pos-qr-amount');
      var qrStage = document.getElementById('pos-qr-stage');
      var qrInstructions = document.getElementById('pos-qr-instructions');
      var qrPayloadBox = document.getElementById('pos-qr-payload');
      var qrConfirmBtn = document.getElementById('pos-qr-confirm-btn');
      var qrCloseBtn = document.getElementById('pos-qr-close-btn');
      var shiftBadge = document.getElementById('pos-shift-badge');
      var shiftBtn = document.getElementById('pos-shift-btn');
      var opsBtn = document.getElementById('pos-ops-btn');
      var labelsLink = document.getElementById('pos-labels-link');
      var opsModal = document.getElementById('pos-ops-modal');
      var refundMsg = document.getElementById('pos-refund-msg');
      var pickupMsg = document.getElementById('pos-pickup-msg');
      var pickupsList = document.getElementById('pos-pickups-list');
      var shiftModal = document.getElementById('pos-shift-modal');
      var shiftRegisterInput = document.getElementById('pos-register-id');
      var shiftStatusBox = document.getElementById('pos-shift-status-box');
      var shiftOpenForm = document.getElementById('pos-shift-open-form');
      var shiftActiveControls = document.getElementById('pos-shift-active-controls');
      var shiftMsg = document.getElementById('pos-shift-msg');
      var liveZLink = document.getElementById('pos-live-z-link');
      var REGISTER_KEY = 'stateset_pos_register_id_v1';
      var activeShift = null;
      var activeShiftZReport = null;
      try {
        var savedReg = window.localStorage.getItem(REGISTER_KEY);
        if (savedReg) shiftRegisterInput.value = savedReg;
      } catch (_e) {}
      if ('serviceWorker' in navigator) {
        navigator.serviceWorker.register('/pos/sw.js', { scope: '/pos' }).catch(function () {});
      }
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
          if (latestQuote.taxRateBps > 0) {
            var taxLbl = (latestQuote.pricesIncludeTax || curPricesIncludeTax) ? 'Includes Tax' : 'Tax';
            addRow(taxLbl, fmt(latestQuote.taxAmount, latestQuote.currency), false);
          }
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
            shiftBadge.classList.remove('hidden');
            shiftBtn.classList.remove('hidden');
            opsBtn.classList.remove('hidden');
            labelsLink.classList.remove('hidden');
            await loadCatalog();
            await refreshTicket();
            await loadCurrentShift();
            scanInput.focus();
            return;
          }
        } catch (_e) {}
        authCard.classList.remove('hidden');
        appEl.classList.add('hidden');
        logoutBtn.classList.add('hidden');
        shiftBadge.classList.add('hidden');
        shiftBtn.classList.add('hidden');
        opsBtn.classList.add('hidden');
        labelsLink.classList.add('hidden');
      }

      function currentRegisterId() {
        var reg = (shiftRegisterInput.value || 'register-1').trim() || 'register-1';
        try { window.localStorage.setItem(REGISTER_KEY, reg); } catch (_e) {}
        return reg;
      }

      async function loadCurrentShift() {
        try {
          var data = await api('/api/pos/shifts/current?registerId=' + encodeURIComponent(currentRegisterId()));
          activeShift = data.shift || null;
          activeShiftZReport = data.zReport || null;
          if (activeShift && activeShiftZReport) {
            shiftBadge.textContent = activeShift.registerId + ' · Drawer ' + fmt(activeShiftZReport.expectedCash, activeShiftZReport.currency);
            shiftBadge.className = 'badge ok';
            shiftStatusBox.textContent = 'Open Shift ' + activeShift.id + ' · Float ' + fmt(activeShiftZReport.openingFloat, activeShiftZReport.currency) + ' · Cash Sales ' + fmt(activeShiftZReport.cashSalesTotal, activeShiftZReport.currency) + ' · Expected Cash ' + fmt(activeShiftZReport.expectedCash, activeShiftZReport.currency) + ' (' + activeShiftZReport.orderCount + ' orders)';
            shiftOpenForm.classList.add('hidden');
            shiftActiveControls.classList.remove('hidden');
            liveZLink.href = '/api/pos/shifts/' + encodeURIComponent(activeShift.id) + '/z-report?layout=thermal';
          } else {
            shiftBadge.textContent = currentRegisterId() + ' · Shift Closed';
            shiftBadge.className = 'badge warn';
            shiftStatusBox.textContent = 'No open shift on ' + currentRegisterId() + '. Open a shift to reconcile your cash drawer and print an 80mm Z-Report.';
            shiftOpenForm.classList.remove('hidden');
            shiftActiveControls.classList.add('hidden');
          }
        } catch (_e) {}
      }

      shiftBtn.addEventListener('click', function () {
        shiftMsg.classList.add('hidden');
        shiftModal.classList.remove('hidden');
        void loadCurrentShift();
      });

      async function loadReadyPickups() {
        try {
          var data = await api('/api/pos/pickups?status=ready');
          var list = data.pickups || [];
          clearEl(pickupsList);
          if (!list.length) {
            pickupsList.textContent = 'No pending Click-and-Collect pickups.';
            return;
          }
          list.forEach(function (pk) {
            var row = document.createElement('div');
            row.className = 'line';
            row.style.padding = '3px 0';
            var lbl = document.createElement('span');
            lbl.textContent = pk.orderNumber + ' · ' + (pk.customerName || pk.customerEmail);
            var fillBtn = document.createElement('button');
            fillBtn.type = 'button';
            fillBtn.className = 'sm';
            fillBtn.textContent = 'Select';
            fillBtn.addEventListener('click', function () {
              document.getElementById('pos-pickup-ref').value = pk.orderNumber;
            });
            row.appendChild(lbl);
            row.appendChild(fillBtn);
            pickupsList.appendChild(row);
          });
        } catch (_e) {}
      }

      opsBtn.addEventListener('click', function () {
        refundMsg.classList.add('hidden');
        pickupMsg.classList.add('hidden');
        opsModal.classList.remove('hidden');
        void loadReadyPickups();
      });
      document.getElementById('pos-ops-close-modal').addEventListener('click', function () {
        opsModal.classList.add('hidden');
      });
      document.getElementById('pos-pickups-refresh-btn').addEventListener('click', function () {
        void loadReadyPickups();
      });
      document.getElementById('pos-refund-submit-btn').addEventListener('click', async function () {
        refundMsg.classList.add('hidden');
        var ref = document.getElementById('pos-refund-ref').value.trim();
        if (!ref) return;
        try {
          var res = await api('/api/pos/orders/' + encodeURIComponent(ref) + '/refund', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              registerId: currentRegisterId(),
              refundMethod: document.getElementById('pos-refund-method').value,
              amount: document.getElementById('pos-refund-amount').value.trim() || undefined,
              reason: document.getElementById('pos-refund-reason').value.trim() || undefined,
              restock: true
            })
          });
          clearEl(refundMsg);
          refundMsg.className = 'notice ok';
          var sp = document.createElement('span');
          sp.textContent = 'Refunded ' + res.refund.currency + ' ' + res.refund.amount + ' (' + res.refund.refundMethod + ') · ';
          refundMsg.appendChild(sp);
          if (res.thermalReceiptUrl) {
            var rl = document.createElement('a');
            rl.href = res.thermalReceiptUrl;
            rl.target = '_blank';
            rl.rel = 'noopener';
            rl.style.color = '#86efac';
            rl.textContent = 'Print 80mm Refund Receipt';
            refundMsg.appendChild(rl);
          }
          refundMsg.classList.remove('hidden');
          await loadCatalog();
          await loadCurrentShift();
        } catch (err) {
          refundMsg.className = 'notice danger';
          refundMsg.textContent = err.message;
          refundMsg.classList.remove('hidden');
        }
      });
      document.getElementById('pos-pickup-complete-btn').addEventListener('click', async function () {
        pickupMsg.classList.add('hidden');
        var ref = document.getElementById('pos-pickup-ref').value.trim();
        var code = document.getElementById('pos-pickup-code').value.trim();
        if (ref.indexOf('STATESET-PICKUP:') === 0 && !code) {
          var parts = ref.split(':');
          if (parts.length >= 3) {
            ref = parts[1];
            code = parts[2];
          }
        }
        if (!ref || !code) return;
        try {
          var done = await api('/api/pos/pickups/' + encodeURIComponent(ref) + '/complete', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ pickupCode: code })
          });
          pickupMsg.className = 'notice ok';
          pickupMsg.textContent = 'Pickup verified & handed off: ' + done.pickup.orderNumber;
          pickupMsg.classList.remove('hidden');
          document.getElementById('pos-pickup-ref').value = '';
          document.getElementById('pos-pickup-code').value = '';
          await loadReadyPickups();
        } catch (err) {
          pickupMsg.className = 'notice danger';
          pickupMsg.textContent = err.message;
          pickupMsg.classList.remove('hidden');
        }
      });
      document.getElementById('pos-shift-close-modal').addEventListener('click', function () {
        shiftModal.classList.add('hidden');
      });
      document.getElementById('pos-shift-refresh-btn').addEventListener('click', function () {
        shiftMsg.classList.add('hidden');
        void loadCurrentShift();
      });
      document.getElementById('pos-open-shift-btn').addEventListener('click', async function () {
        shiftMsg.classList.add('hidden');
        try {
          await api('/api/pos/shifts/open', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              registerId: currentRegisterId(),
              openingFloat: document.getElementById('pos-open-float').value.trim() || '0.00',
              notes: document.getElementById('pos-open-notes').value.trim() || undefined
            })
          });
          shiftMsg.className = 'notice ok';
          shiftMsg.textContent = 'Cash drawer shift opened.';
          shiftMsg.classList.remove('hidden');
          await loadCurrentShift();
        } catch (err) {
          shiftMsg.className = 'notice danger';
          shiftMsg.textContent = err.message;
          shiftMsg.classList.remove('hidden');
        }
      });
      document.getElementById('pos-cash-ev-btn').addEventListener('click', async function () {
        if (!activeShift) return;
        shiftMsg.classList.add('hidden');
        try {
          await api('/api/pos/shifts/' + encodeURIComponent(activeShift.id) + '/cash-event', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              type: document.getElementById('pos-cash-ev-type').value,
              amount: document.getElementById('pos-cash-ev-amount').value.trim(),
              note: document.getElementById('pos-cash-ev-note').value.trim() || undefined
            })
          });
          document.getElementById('pos-cash-ev-amount').value = '';
          document.getElementById('pos-cash-ev-note').value = '';
          shiftMsg.className = 'notice ok';
          shiftMsg.textContent = 'Drawer cash movement recorded.';
          shiftMsg.classList.remove('hidden');
          await loadCurrentShift();
        } catch (err) {
          shiftMsg.className = 'notice danger';
          shiftMsg.textContent = err.message;
          shiftMsg.classList.remove('hidden');
        }
      });
      document.getElementById('pos-close-shift-btn').addEventListener('click', async function () {
        if (!activeShift) return;
        shiftMsg.classList.add('hidden');
        try {
          var closed = await api('/api/pos/shifts/' + encodeURIComponent(activeShift.id) + '/close', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              countedCash: document.getElementById('pos-counted-cash').value.trim()
            })
          });
          document.getElementById('pos-counted-cash').value = '';
          clearEl(shiftMsg);
          shiftMsg.className = 'notice ok';
          var summarySpan = document.createElement('span');
          summarySpan.textContent = 'Shift closed (' + closed.zReport.cashVarianceStatus.toUpperCase() + ' · Variance ' + closed.zReport.cashVariance + ' ' + closed.zReport.currency + ') · ';
          shiftMsg.appendChild(summarySpan);
          var zLink = document.createElement('a');
          zLink.href = closed.thermalZReportUrl || ('/api/pos/shifts/' + encodeURIComponent(closed.shift.id) + '/z-report?layout=thermal');
          zLink.target = '_blank';
          zLink.rel = 'noopener';
          zLink.style.color = '#86efac';
          zLink.textContent = 'Open 80mm Z-Report';
          shiftMsg.appendChild(zLink);
          shiftMsg.classList.remove('hidden');
          await loadCurrentShift();
        } catch (err) {
          shiftMsg.className = 'notice danger';
          shiftMsg.textContent = err.message;
          shiftMsg.classList.remove('hidden');
        }
      });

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

      function updateMethodUi() {
        var m = methodSel.value;
        var isCash = m === 'cash';
        var isSplit = m === 'split';
        var isQr = QR_METHODS.indexOf(m) !== -1;
        tenderedInput.classList.toggle('hidden', !isCash);
        quickCashRow.classList.toggle('hidden', !isCash);
        splitBox.classList.toggle('hidden', !isSplit);
        showQrBtn.classList.toggle('hidden', !isQr);
      }
      methodSel.addEventListener('change', updateMethodUi);
      updateMethodUi();

      function renderSafeSvgInto(container, svgString) {
        clearEl(container);
        if (!svgString) return;
        try {
          var parsed = new DOMParser().parseFromString(svgString, 'image/svg+xml');
          if (parsed && parsed.documentElement && parsed.documentElement.tagName.toLowerCase() === 'svg') {
            container.appendChild(document.importNode(parsed.documentElement, true));
          }
        } catch (_e) {}
      }

      showQrBtn.addEventListener('click', async function () {
        if (!ticket.length) return;
        errBox.classList.add('hidden');
        try {
          var preview = await api('/api/pos/qr-preview', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              items: ticket.map(function (t) { return { sku: t.sku, quantity: t.quantity }; }),
              paymentMethod: methodSel.value,
              couponCode: document.getElementById('pos-coupon').value.trim() || undefined,
              giftCardCode: document.getElementById('pos-gc').value.trim() || undefined
            })
          });
          qrTitle.textContent = (preview.instruction.provider || methodSel.value).toUpperCase().replace('_', ' ') + ' Terminal';
          qrAmount.textContent = fmt(preview.instruction.amountDue, preview.instruction.currency);
          renderSafeSvgInto(qrStage, preview.qrSvg);
          qrInstructions.textContent = preview.instruction.instructions || '';
          qrPayloadBox.textContent = preview.instruction.qrPayload || '';
          qrModal.classList.remove('hidden');
        } catch (err) {
          errBox.textContent = err.message;
          errBox.classList.remove('hidden');
        }
      });
      qrCloseBtn.addEventListener('click', function () { qrModal.classList.add('hidden'); });
      qrConfirmBtn.addEventListener('click', function () {
        qrModal.classList.add('hidden');
        chargeBtn.click();
      });

      chargeBtn.addEventListener('click', async function () {
        errBox.classList.add('hidden');
        receiptBox.classList.add('hidden');
        chargeBtn.disabled = true;
        var idemKey = nextPosIdemKey();
        var splitPayments = undefined;
        if (methodSel.value === 'split') {
          splitPayments = [];
          var cLeg = document.getElementById('pos-split-cash').value.trim();
          var sLeg = document.getElementById('pos-split-second-amount').value.trim();
          var sMet = document.getElementById('pos-split-second-method').value;
          if (cLeg) splitPayments.push({ method: 'cash', amount: cLeg });
          if (sLeg) splitPayments.push({ method: sMet, amount: sLeg });
        }
        var payload = {
          items: ticket.map(function (t) { return { sku: t.sku, quantity: t.quantity }; }),
          paymentMethod: methodSel.value,
          registerId: currentRegisterId(),
          tenderedAmount: methodSel.value === 'cash' && tenderedInput.value.trim() ? tenderedInput.value.trim() : undefined,
          splitPayments: splitPayments,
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
          var changeDueVal = (res.cash && res.cash.changeDue) || (res.splitTender && res.splitTender.changeDue) || '0';
          var changeTxt = Number(changeDueVal) > 0 ? (' · Change Due: ' + fmt(changeDueVal, res.quote.currency)) : '';
          txt.textContent = 'Sale Complete: ' + res.order.orderNumber + ' (' + fmt(res.quote.total, res.quote.currency) + ')' + changeTxt + ' · ';
          receiptBox.appendChild(txt);
          if (res.thermalReceiptUrl) {
            var ta = document.createElement('a');
            ta.href = res.thermalReceiptUrl; ta.target = '_blank'; ta.rel = 'noopener';
            ta.style.color = '#86efac'; ta.textContent = 'Print 80mm Thermal';
            receiptBox.appendChild(ta);
            var sep = document.createElement('span'); sep.textContent = ' · ';
            receiptBox.appendChild(sep);
          }
          if (res.receiptUrl) {
            var a = document.createElement('a');
            a.href = res.receiptUrl; a.target = '_blank'; a.rel = 'noopener';
            a.style.color = '#86efac'; a.textContent = 'Print A4 Receipt';
            receiptBox.appendChild(a);
          }
          receiptBox.classList.remove('hidden');
          ticket = [];
          tenderedInput.value = '';
          await loadCatalog();
          await refreshTicket();
          await loadCurrentShift();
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
    "worker-src 'self'",
    "manifest-src 'self'",
    "frame-ancestors 'none'",
    "base-uri 'self'",
    "form-action 'self'",
  ].join('; ');

  return { html, csp };
}
