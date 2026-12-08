/**
 * POS Cash Drawer Shifts, Exact-BigInt Z-Report Reconciliation & Offline PWA Assets
 * for StateSet iCommerce Server (`/pos` & `/shop`).
 *
 * - Pure BigInt arithmetic for drawer opening float, cash sales, paid-in/cash-drop,
 *   expected cash, counted cash, signed variance, and per-method totals (zero floats).
 * - Tamper-evident SHA-256 `zReportDigest` and CSP-nonce 80mm thermal / A4 Z-Report HTML.
 * - Zero-dependency installable PWA manifest, vector app icon, and same-origin Service Worker.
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

function formatSignedScaledDecimal(scaled, decimals) {
  if (scaled < 0n) {
    return `-${formatScaledDecimal(-scaled, decimals)}`;
  }
  return formatScaledDecimal(scaled, decimals);
}

function parseSignedDecimalToScaled(raw, fieldName) {
  const s = String(raw ?? '0').trim();
  if (!s) return 0n;
  if (s.startsWith('-')) {
    return -parseDecimalToScaled(s.slice(1), fieldName);
  }
  if (s.startsWith('+')) {
    return parseDecimalToScaled(s.slice(1), fieldName);
  }
  return parseDecimalToScaled(s, fieldName);
}

/**
 * Compute an exact-BigInt Z-Report for a POS register shift (open or closed).
 *
 * @param {{
 *   shift: {
 *     id: string,
 *     registerId: string,
 *     cashier: string,
 *     status: string,
 *     currency: string,
 *     openingFloat: string,
 *     countedCash?: string | null,
 *     openedAt: string,
 *     closedAt?: string | null,
 *   },
 *   events?: Array<{
 *     type: string,
 *     paymentMethod?: string | null,
 *     amount?: string,
 *     taxAmount?: string,
 *     cashDelta?: string,
 *   }>,
 * }} params
 */
export function computePosShiftZReport({ shift, events = [] }) {
  const currency = String(shift?.currency || 'USD')
    .trim()
    .toUpperCase();
  const decimals = currencyMinorDecimals(currency);
  const openingFloatScaled = parseDecimalToScaled(
    String(shift?.openingFloat ?? '0'),
    'openingFloat',
  );

  let grossSalesScaled = 0n;
  let taxCollectedScaled = 0n;
  let cashSalesScaled = 0n;
  let cashInScaled = 0n;
  let cashOutScaled = 0n;
  let cashRefundsScaled = 0n;
  let orderCount = 0;
  let cashEventCount = 0;
  const byMethodMap = new Map();

  for (const ev of Array.isArray(events) ? events : []) {
    const type = String(ev?.type || '').toLowerCase();
    const amtScaled = parseDecimalToScaled(String(ev?.amount ?? '0'), 'event.amount');
    const taxScaled = parseDecimalToScaled(String(ev?.taxAmount ?? '0'), 'event.taxAmount');
    const cashDeltaScaled = parseSignedDecimalToScaled(
      String(ev?.cashDelta ?? '0'),
      'event.cashDelta',
    );

    if (type === 'sale') {
      orderCount += 1;
      grossSalesScaled += amtScaled;
      taxCollectedScaled += taxScaled;
      if (cashDeltaScaled > 0n) {
        cashSalesScaled += cashDeltaScaled;
      }
      const methodKey = String(ev?.paymentMethod || 'other').toLowerCase();
      const prev = byMethodMap.get(methodKey) || { count: 0, totalScaled: 0n };
      prev.count += 1;
      prev.totalScaled += amtScaled;
      byMethodMap.set(methodKey, prev);
    } else if (type === 'cash_in') {
      cashEventCount += 1;
      cashInScaled += amtScaled;
    } else if (type === 'cash_out') {
      cashEventCount += 1;
      cashOutScaled += amtScaled;
    } else if (type === 'refund') {
      cashEventCount += 1;
      if (cashDeltaScaled < 0n) {
        cashRefundsScaled += -cashDeltaScaled;
      } else {
        cashRefundsScaled += amtScaled;
      }
    }
  }

  const expectedCashScaled =
    openingFloatScaled + cashSalesScaled + cashInScaled - cashOutScaled - cashRefundsScaled;

  let countedCashStr = null;
  let cashVarianceStr = null;
  let cashVarianceStatus = 'open';
  if (
    shift?.countedCash !== null &&
    shift?.countedCash !== undefined &&
    String(shift.countedCash).trim() !== ''
  ) {
    const countedScaled = parseDecimalToScaled(String(shift.countedCash), 'countedCash');
    const varianceScaled = countedScaled - expectedCashScaled;
    countedCashStr = formatScaledDecimal(countedScaled, decimals);
    cashVarianceStr =
      varianceScaled > 0n
        ? `+${formatScaledDecimal(varianceScaled, decimals)}`
        : formatSignedScaledDecimal(varianceScaled, decimals);
    cashVarianceStatus =
      varianceScaled === 0n ? 'balanced' : varianceScaled > 0n ? 'over' : 'short';
  }

  const byPaymentMethod = {};
  for (const [method, entry] of Array.from(byMethodMap.entries()).sort((a, b) =>
    a[0].localeCompare(b[0]),
  )) {
    byPaymentMethod[method] = {
      count: entry.count,
      total: formatScaledDecimal(entry.totalScaled, decimals),
    };
  }

  const summary = {
    shiftId: shift.id,
    registerId: shift.registerId,
    cashier: shift.cashier,
    status: shift.status,
    currency,
    openedAt: shift.openedAt,
    closedAt: shift.closedAt || null,
    orderCount,
    cashEventCount,
    grossSalesTotal: formatScaledDecimal(grossSalesScaled, decimals),
    taxCollectedTotal: formatScaledDecimal(taxCollectedScaled, decimals),
    openingFloat: formatScaledDecimal(openingFloatScaled, decimals),
    cashSalesTotal: formatScaledDecimal(cashSalesScaled, decimals),
    cashInTotal: formatScaledDecimal(cashInScaled, decimals),
    cashOutTotal: formatScaledDecimal(cashOutScaled, decimals),
    cashRefundsTotal: formatScaledDecimal(cashRefundsScaled, decimals),
    expectedCash: formatSignedScaledDecimal(expectedCashScaled, decimals),
    countedCash: countedCashStr,
    cashVariance: cashVarianceStr,
    cashVarianceStatus,
    byPaymentMethod,
  };

  const zReportDigest = `sha256:${crypto
    .createHash('sha256')
    .update(JSON.stringify(summary))
    .digest('hex')}`;

  return { ...summary, zReportDigest };
}

/**
 * Render a CSP-nonce-hardened 80mm thermal or A4 printable POS Z-Report.
 */
export function renderPosZReportHtml({
  storeName = 'StateSet POS',
  zReport,
  layout = 'thermal',
  accentColor = '#10b981',
}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || ''))
    ? String(accentColor).toLowerCase()
    : '#10b981';
  const mode = layout === 'a4' ? 'a4' : 'thermal';
  const methodRows = Object.entries(zReport.byPaymentMethod || {})
    .map(
      ([method, stats]) =>
        `<tr><td>${escapeHtml(method)}</td><td class="num">${escapeHtml(stats.count)}</td><td class="num">${escapeHtml(zReport.currency)} ${escapeHtml(stats.total)}</td></tr>`,
    )
    .join('');

  const thermalCss =
    mode === 'thermal'
      ? `
    @page{size:80mm auto;margin:2mm}
    body{font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;background:#f8fafc;padding:8px}
    .sheet{max-width:76mm;padding:10px;border-radius:4px;box-shadow:none}
    h1{font-size:15px}
    .muted{font-size:11px}
    th,td,.line{font-size:11px}
    .digest{font-size:9px;padding:6px}
  `
      : '';

  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Z-Report ${escapeHtml(zReport.registerId)} — ${escapeHtml(storeName)}</title>
  <style nonce="${nonce}">
    body{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;background:#f8fafc;color:#0f172a;margin:0;padding:24px}
    .sheet{max-width:640px;margin:0 auto;background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:24px;box-shadow:0 4px 16px rgba(15,23,42,.06)}
    .head{border-bottom:2px solid ${safeAccent};padding-bottom:10px;margin-bottom:12px}
    h1{margin:0;font-size:19px}
    .muted{color:#475569;font-size:13px}
    .sec{margin:12px 0;padding-top:8px;border-top:1px dashed #cbd5e1}
    .line{display:flex;justify-content:space-between;gap:8px;padding:3px 0;font-size:13px}
    .line.bold{font-weight:700;font-size:14px}
    table{width:100%;border-collapse:collapse;margin:8px 0}
    th,td{padding:4px 2px;border-bottom:1px dashed #e2e8f0;text-align:left;font-size:13px}
    .num{text-align:right;font-variant-numeric:tabular-nums}
    .digest{margin-top:12px;padding:8px;background:#f1f5f9;border-radius:8px;font-family:ui-monospace,monospace;font-size:10px;word-break:break-all;color:#334155}
    .actions{margin-top:14px}
    button{background:${safeAccent};color:#fff;border:0;border-radius:8px;padding:8px 14px;font-weight:600;cursor:pointer}
    ${thermalCss}
    @media print{body{background:#fff;padding:0}.sheet{border:0;box-shadow:none}.actions{display:none}}
  </style>
</head>
<body data-layout="${mode}">
  <main class="sheet">
    <div class="head">
      <h1>${escapeHtml(storeName)} — Z-REPORT</h1>
      <div class="muted">Register: ${escapeHtml(zReport.registerId)} · Cashier: ${escapeHtml(zReport.cashier)}</div>
      <div class="muted">Shift: ${escapeHtml(zReport.shiftId)} (${escapeHtml(zReport.status.toUpperCase())})</div>
      <div class="muted">Opened: ${escapeHtml(zReport.openedAt)}</div>
      ${zReport.closedAt ? `<div class="muted">Closed: ${escapeHtml(zReport.closedAt)}</div>` : ''}
    </div>

    <div class="sec">
      <div class="line bold"><span>Gross Sales (${escapeHtml(zReport.orderCount)} orders)</span><span>${escapeHtml(zReport.currency)} ${escapeHtml(zReport.grossSalesTotal)}</span></div>
      <div class="line"><span>Tax Collected</span><span>${escapeHtml(zReport.currency)} ${escapeHtml(zReport.taxCollectedTotal)}</span></div>
    </div>

    <div class="sec">
      <strong>Tender Breakdown</strong>
      <table>
        <thead><tr><th>Method</th><th class="num">Count</th><th class="num">Total</th></tr></thead>
        <tbody>${methodRows || '<tr><td colspan="3" class="muted">No sales recorded in shift</td></tr>'}</tbody>
      </table>
    </div>

    <div class="sec">
      <strong>Cash Drawer Reconciliation</strong>
      <div class="line"><span>Opening Float</span><span>${escapeHtml(zReport.currency)} ${escapeHtml(zReport.openingFloat)}</span></div>
      <div class="line"><span>Cash Sales (Net)</span><span>${escapeHtml(zReport.currency)} ${escapeHtml(zReport.cashSalesTotal)}</span></div>
      <div class="line"><span>Cash Paid In</span><span>+${escapeHtml(zReport.currency)} ${escapeHtml(zReport.cashInTotal)}</span></div>
      <div class="line"><span>Cash Drops / Out</span><span>-${escapeHtml(zReport.currency)} ${escapeHtml(zReport.cashOutTotal)}</span></div>
      <div class="line"><span>Cash Refunds</span><span>-${escapeHtml(zReport.currency)} ${escapeHtml(zReport.cashRefundsTotal)}</span></div>
      <div class="line bold"><span>Expected Cash</span><span>${escapeHtml(zReport.currency)} ${escapeHtml(zReport.expectedCash)}</span></div>
      ${zReport.countedCash !== null ? `<div class="line bold"><span>Counted Cash</span><span>${escapeHtml(zReport.currency)} ${escapeHtml(zReport.countedCash)}</span></div>` : ''}
      ${zReport.cashVariance !== null ? `<div class="line bold"><span>Variance (${escapeHtml(zReport.cashVarianceStatus.toUpperCase())})</span><span>${escapeHtml(zReport.currency)} ${escapeHtml(zReport.cashVariance)}</span></div>` : ''}
    </div>

    <div class="digest">Z-Report SHA-256 Digest: ${escapeHtml(zReport.zReportDigest)}</div>
    <div class="actions"><button id="print-z-btn" type="button">${mode === 'thermal' ? 'Print 80mm Z-Report' : 'Print / Save PDF'}</button></div>
  </main>
  <script nonce="${nonce}">document.getElementById('print-z-btn').addEventListener('click',function(){window.print();});</script>
</body>
</html>`;

  const csp = [
    "default-src 'none'",
    `script-src 'nonce-${nonce}'`,
    `style-src 'nonce-${nonce}'`,
    "frame-ancestors 'none'",
    "base-uri 'none'",
  ].join('; ');

  return { html, csp };
}

/**
 * Generate a standards-compliant W3C Web App Manifest for installable `/pos` or `/shop` PWAs.
 */
export function buildPwaManifest({
  appName = 'StateSet POS',
  shortName = 'StateSet POS',
  description = 'Offline-first global Point of Sale powered by StateSet iCommerce',
  startUrl = '/pos',
  scope = '/pos',
  iconPath = '/pos/icon.svg',
  themeColor = '#10b981',
  backgroundColor = '#090d16',
} = {}) {
  const safeTheme = /^#[0-9a-fA-F]{6}$/.test(String(themeColor || '')) ? themeColor : '#10b981';
  const safeBg = /^#[0-9a-fA-F]{6}$/.test(String(backgroundColor || ''))
    ? backgroundColor
    : '#090d16';
  return {
    name: String(appName || 'StateSet POS').slice(0, 64),
    short_name: String(shortName || 'StateSet POS').slice(0, 24),
    description: String(description || ''),
    start_url: startUrl,
    scope,
    display: 'standalone',
    orientation: 'any',
    theme_color: safeTheme,
    background_color: safeBg,
    icons: [
      {
        src: iconPath,
        sizes: 'any',
        type: 'image/svg+xml',
        purpose: 'any maskable',
      },
    ],
  };
}

/**
 * Render a crisp vector SVG PWA launcher icon (zero binary asset bloat).
 */
export function renderPwaIconSvg({ accentColor = '#10b981', label = 'POS' } = {}) {
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || '')) ? accentColor : '#10b981';
  const safeLabel = escapeHtml(
    String(label || 'POS')
      .slice(0, 4)
      .toUpperCase(),
  );
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512" role="img" aria-label="${safeLabel}"><rect width="512" height="512" rx="96" fill="#090d16"/><rect x="36" y="36" width="440" height="440" rx="72" fill="${safeAccent}" fill-opacity="0.16" stroke="${safeAccent}" stroke-width="18"/><text x="256" y="294" text-anchor="middle" font-family="-apple-system,BlinkMacSystemFont,Segoe UI,Roboto,sans-serif" font-size="148" font-weight="800" fill="#f8fafc">${safeLabel}</text></svg>`;
}

/**
 * Render a strict same-origin offline-first Service Worker for `/pos`.
 * Caches the register shell + manifest + icon, and serves network-first catalog
 * reads with cache fallback so tablets keep ringing sales without internet.
 * Never caches POST requests or authentication endpoints.
 */
export function renderPosServiceWorkerJs({ cacheVersion = 'stateset-pos-v2' } = {}) {
  const safeCache = String(cacheVersion || 'stateset-pos-v2').replace(/[^a-zA-Z0-9._-]/g, '');
  return `/* StateSet iCommerce Offline-First POS Service Worker */
const CACHE_NAME = '${safeCache}';
const SHELL_URLS = ['/pos', '/pos/manifest.webmanifest', '/pos/icon.svg'];

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then((cache) => cache.addAll(SHELL_URLS)).then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys().then((keys) =>
      Promise.all(keys.filter((k) => k !== CACHE_NAME).map((k) => caches.delete(k))),
    ).then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const req = event.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;
  if (url.pathname.startsWith('/api/auth/')) return;

  if (
    url.pathname === '/pos' ||
    url.pathname === '/pos/' ||
    url.pathname === '/pos/manifest.webmanifest' ||
    url.pathname === '/pos/icon.svg' ||
    url.pathname === '/api/storefront/products' ||
    url.pathname === '/api/storefront/config'
  ) {
    event.respondWith(
      fetch(req)
        .then((res) => {
          if (res && res.ok) {
            const copy = res.clone();
            caches.open(CACHE_NAME).then((c) => c.put(req, copy)).catch(() => {});
          }
          return res;
        })
        .catch(() => caches.match(req)),
    );
  }
});
`;
}
