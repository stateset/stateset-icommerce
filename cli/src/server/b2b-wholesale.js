/**
 * B2B Wholesale Portal (`/wholesale`), Pure-BigInt Volume Tier Pricing Engine,
 * Net-Terms Purchase Order Quotes & Printable Pro-Forma Quote Documents.
 *
 * - Zero floats anywhere (pure BigInt exact-decimal unit & line math)
 * - Automatic EU B2B Reverse Charge (0% VAT) detection
 * - CSP-nonce hardened HTML portal & printable PO/Quote sheets
 */

import crypto from 'node:crypto';
import { currencyMinorDecimals, formatScaledDecimal, parseDecimalToScaled } from './storefront.js';
import { isEuReverseChargeEligible } from './regional-compliance.js';

export const B2B_PAYMENT_TERMS = Object.freeze([
  'due_on_receipt',
  'net_15',
  'net_30',
  'net_60',
  'net_90',
]);

export const DEFAULT_B2B_VOLUME_TIERS = Object.freeze([
  { id: 'default_10', sku: null, minQty: 10, discountBps: 1000, label: '10+ units (10% off)' },
  { id: 'default_50', sku: null, minQty: 50, discountBps: 2000, label: '50+ units (20% off)' },
  { id: 'default_100', sku: null, minQty: 100, discountBps: 3000, label: '100+ units (30% off)' },
]);

const TERMS_DAYS = Object.freeze({
  due_on_receipt: 0,
  net_15: 15,
  net_30: 30,
  net_60: 60,
  net_90: 90,
});

function escapeHtml(val) {
  return String(val ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

export function normalizePaymentTerms(raw) {
  const clean = String(raw || 'net_30')
    .trim()
    .toLowerCase();
  if (!B2B_PAYMENT_TERMS.includes(clean)) {
    throw new Error(`paymentTerms must be one of: ${B2B_PAYMENT_TERMS.join(', ')}.`);
  }
  return clean;
}

export function computeDueDateIso(paymentTerms, fromDate = new Date()) {
  const term = normalizePaymentTerms(paymentTerms);
  const days = TERMS_DAYS[term] ?? 30;
  const dt = new Date(fromDate.getTime() + days * 86_400_000);
  return dt.toISOString().slice(0, 10);
}

/**
 * Resolve the best applicable volume discount tier (in basis points) for a SKU and quantity.
 * SKU-specific tiers take precedence over global tiers (`sku === null`).
 */
export function resolveVolumeTierForLine(sku, quantity, tiers = DEFAULT_B2B_VOLUME_TIERS) {
  const cleanSku = String(sku || '')
    .trim()
    .toLowerCase();
  const qty = Math.max(0, Number.parseInt(String(quantity || 0), 10) || 0);
  const list = Array.isArray(tiers) && tiers.length > 0 ? tiers : DEFAULT_B2B_VOLUME_TIERS;

  const pickBest = (candidates) => {
    let best = null;
    for (const t of candidates) {
      const minQ = Number.parseInt(String(t?.minQty ?? t?.min_qty ?? 0), 10) || 0;
      const bps = Math.max(
        0,
        Math.min(9000, Number.parseInt(String(t?.discountBps ?? t?.discount_bps ?? 0), 10) || 0),
      );
      if (qty >= minQ && minQ > 0) {
        if (!best || minQ > best.minQty || (minQ === best.minQty && bps > best.discountBps)) {
          best = {
            id: t.id || null,
            sku: t.sku || null,
            minQty: minQ,
            discountBps: bps,
            label: t.label || `${minQ}+ units (${(bps / 100).toFixed(0)}% off)`,
          };
        }
      }
    }
    return best;
  };

  const skuSpecific = list.filter((t) => t?.sku && String(t.sku).trim().toLowerCase() === cleanSku);
  const matchedSku = pickBest(skuSpecific);
  if (matchedSku) return matchedSku;

  const globalTiers = list.filter((t) => !t?.sku);
  return pickBest(globalTiers);
}

/**
 * Pure-BigInt B2B Wholesale Quote & Volume Tier Calculator (zero floats).
 *
 * Ensures `discountedUnitPrice * quantity === lineTotal` to the exact minor unit so
 * converting a quote into a Commerce Order produces zero rounding discrepancy.
 */
export function calculateWholesaleQuote({
  items = [],
  tiers = DEFAULT_B2B_VOLUME_TIERS,
  currency = 'USD',
  taxRateBps = 0,
  pricesIncludeTax = false,
  sellerCountry = null,
  buyerCountry = null,
  buyerTaxId = null,
  enableEuReverseCharge = true,
  paymentTerms = 'net_30',
  issuedAt = new Date(),
} = {}) {
  if (!Array.isArray(items) || items.length === 0) {
    throw new Error('Wholesale quote requires at least one line item.');
  }
  const cur = String(currency || 'USD')
    .trim()
    .toUpperCase();
  const decimals = currencyMinorDecimals(cur);
  const terms = normalizePaymentTerms(paymentTerms);
  const dueDate = computeDueDateIso(terms, issuedAt);

  const reverseChargeApplied = Boolean(
    enableEuReverseCharge &&
    isEuReverseChargeEligible({
      sellerCountry,
      buyerCountry,
      buyerTaxId,
    }),
  );
  const rawTaxBps = Math.max(0, Math.min(5000, Number.parseInt(String(taxRateBps || 0), 10) || 0));
  const effectiveTaxBps = reverseChargeApplied ? 0 : rawTaxBps;

  let grossSubtotalScaled = 0n;
  let totalDiscountScaled = 0n;
  let netSubtotalScaled = 0n;
  const resolvedItems = [];

  const minorStep = 10n ** BigInt(Math.max(0, 4 - decimals));
  for (const raw of items) {
    const sku = String(raw?.sku || '').trim();
    const qty = Number.parseInt(String(raw?.quantity ?? 0), 10);
    if (!sku || !Number.isInteger(qty) || qty <= 0 || qty > 100_000) {
      throw new Error(`Invalid wholesale line item for SKU "${sku}" (quantity must be 1..100000).`);
    }
    const baseUnitScaled = parseDecimalToScaled(String(raw?.unitPrice ?? '0'), 'unitPrice');
    const tier = resolveVolumeTierForLine(sku, qty, tiers);
    const discountBps = tier ? tier.discountBps : 0;
    const rawDiscountedUnit =
      discountBps > 0
        ? (baseUnitScaled * BigInt(10_000 - discountBps) + 5_000n) / 10_000n
        : baseUnitScaled;
    const discountedUnitScaled =
      minorStep > 1n
        ? ((rawDiscountedUnit + minorStep / 2n) / minorStep) * minorStep
        : rawDiscountedUnit;

    const lineGrossScaled = baseUnitScaled * BigInt(qty);
    const lineNetScaled = discountedUnitScaled * BigInt(qty);
    const lineDiscountScaled = lineGrossScaled - lineNetScaled;

    grossSubtotalScaled += lineGrossScaled;
    totalDiscountScaled += lineDiscountScaled;
    netSubtotalScaled += lineNetScaled;

    resolvedItems.push({
      sku,
      name: String(raw?.name || sku).trim(),
      quantity: qty,
      listUnitPrice: formatScaledDecimal(baseUnitScaled, decimals),
      unitPrice: formatScaledDecimal(discountedUnitScaled, decimals),
      discountBps,
      tierLabel: tier?.label || null,
      lineDiscount: formatScaledDecimal(lineDiscountScaled, decimals),
      lineTotal: formatScaledDecimal(lineNetScaled, decimals),
    });
  }

  let taxScaled = 0n;
  let totalScaled = netSubtotalScaled;
  if (effectiveTaxBps > 0) {
    if (pricesIncludeTax) {
      const denom = 10_000n + BigInt(effectiveTaxBps);
      taxScaled = (netSubtotalScaled * BigInt(effectiveTaxBps) + denom / 2n) / denom;
      totalScaled = netSubtotalScaled;
    } else {
      taxScaled = (netSubtotalScaled * BigInt(effectiveTaxBps) + 5_000n) / 10_000n;
      totalScaled = netSubtotalScaled + taxScaled;
    }
  }

  const summary = {
    currency: cur,
    paymentTerms: terms,
    dueDate,
    pricesIncludeTax: Boolean(pricesIncludeTax),
    taxRateBps: effectiveTaxBps,
    reverseChargeApplied,
    subtotal: formatScaledDecimal(grossSubtotalScaled, decimals),
    volumeDiscount: formatScaledDecimal(totalDiscountScaled, decimals),
    discountedSubtotal: formatScaledDecimal(netSubtotalScaled, decimals),
    taxAmount: formatScaledDecimal(taxScaled, decimals),
    total: formatScaledDecimal(totalScaled, decimals),
    items: resolvedItems,
  };

  const quoteDigest = `sha256:${crypto
    .createHash('sha256')
    .update(JSON.stringify(summary))
    .digest('hex')}`;

  return { ...summary, quoteDigest };
}

/**
 * Render a CSP-nonce-hardened printable B2B Pro-Forma Quote / Purchase Order sheet.
 */
export function renderWholesaleQuoteDocumentHtml({
  storeName = 'StateSet Wholesale',
  quote,
  accentColor = '#2563eb',
  compliance = null,
}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || ''))
    ? String(accentColor).toLowerCase()
    : '#2563eb';
  const rowsHtml = (Array.isArray(quote.items) ? quote.items : [])
    .map(
      (it) =>
        `<tr><td>${escapeHtml(it.name)}<div class="sku">${escapeHtml(it.sku)}${it.tierLabel ? ` · ${escapeHtml(it.tierLabel)}` : ''}</div></td><td class="num">${escapeHtml(it.quantity)}</td><td class="num">${escapeHtml(quote.currency)} ${escapeHtml(it.listUnitPrice || it.unitPrice)}</td><td class="num">${escapeHtml(quote.currency)} ${escapeHtml(it.unitPrice)}</td><td class="num">${escapeHtml(quote.currency)} ${escapeHtml(it.lineTotal)}</td></tr>`,
    )
    .join('');

  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Wholesale Quote ${escapeHtml(quote.quoteNumber)} — ${escapeHtml(storeName)}</title>
  <style nonce="${nonce}">
    body{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;background:#f8fafc;color:#0f172a;margin:0;padding:24px}
    .sheet{max-width:780px;margin:0 auto;background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:28px;box-shadow:0 4px 18px rgba(15,23,42,.06)}
    .head{display:flex;justify-content:space-between;align-items:flex-start;gap:16px;border-bottom:2px solid ${safeAccent};padding-bottom:14px;margin-bottom:18px}
    h1{margin:0;font-size:20px}
    .muted{color:#475569;font-size:13px}
    .badge{display:inline-block;padding:4px 10px;border-radius:999px;background:${safeAccent}20;color:#0f172a;font-size:12px;font-weight:700;text-transform:uppercase}
    .meta-grid{display:grid;grid-template-columns:1fr 1fr;gap:14px;margin-bottom:18px;font-size:13px}
    .meta-box{padding:12px;border:1px solid #e2e8f0;border-radius:10px;background:#f8fafc}
    table{width:100%;border-collapse:collapse;margin:14px 0}
    th,td{padding:9px 6px;border-bottom:1px solid #e2e8f0;text-align:left;font-size:13px}
    th{color:#64748b;font-size:11px;text-transform:uppercase}
    .num{text-align:right;font-variant-numeric:tabular-nums}
    .sku{font-family:ui-monospace,monospace;font-size:11px;color:#64748b}
    .totals{max-width:340px;margin-left:auto;margin-top:12px}
    .line{display:flex;justify-content:space-between;padding:4px 0;font-size:13px}
    .line.bold{font-weight:800;font-size:16px;border-top:2px solid #0f172a;padding-top:8px;margin-top:6px}
    .digest{margin-top:18px;padding:10px 12px;background:#f1f5f9;border-radius:8px;font-family:ui-monospace,monospace;font-size:10px;word-break:break-all;color:#334155}
    .actions{margin-top:16px}
    button{background:${safeAccent};color:#fff;border:0;border-radius:8px;padding:8px 14px;font-weight:600;cursor:pointer}
    @media print{body{background:#fff;padding:0}.sheet{border:0;box-shadow:none}.actions{display:none}}
  </style>
</head>
<body>
  <main class="sheet">
    <div class="head">
      <div>
        <h1>${escapeHtml(storeName)} — B2B PRO-FORMA QUOTE</h1>
        <div class="muted">Quote #: ${escapeHtml(quote.quoteNumber)} · Issued: ${escapeHtml(quote.createdAt)}</div>
        ${compliance?.taxIdNumber ? `<div class="muted">Seller ${escapeHtml(compliance.taxIdLabel || 'Tax ID')}: ${escapeHtml(compliance.taxIdNumber)}</div>` : ''}
      </div>
      <span class="badge">${escapeHtml(quote.status)}</span>
    </div>
    <div class="meta-grid">
      <div class="meta-box">
        <strong>Bill To</strong>
        <div>${escapeHtml(quote.companyName)}</div>
        <div class="muted">${escapeHtml(quote.contactEmail)}</div>
        ${quote.buyerTaxId ? `<div class="muted">Buyer Tax/VAT ID: ${escapeHtml(quote.buyerTaxId)}</div>` : ''}
        ${quote.buyerCountry ? `<div class="muted">Country: ${escapeHtml(quote.buyerCountry)}</div>` : ''}
      </div>
      <div class="meta-box">
        <strong>Purchase Order Terms</strong>
        <div>Terms: <strong>${escapeHtml(
          String(quote.paymentTerms || 'net_30')
            .toUpperCase()
            .replace(/_/g, ' '),
        )}</strong></div>
        <div>Due Date: ${escapeHtml(quote.dueDate || 'Upon Receipt')}</div>
        ${quote.poNumber ? `<div>Buyer PO #: <strong>${escapeHtml(quote.poNumber)}</strong></div>` : ''}
        ${quote.convertedOrderNumber ? `<div>Converted Order: <strong>${escapeHtml(quote.convertedOrderNumber)}</strong></div>` : ''}
      </div>
    </div>
    <table>
      <thead><tr><th>SKU / Product</th><th class="num">Qty</th><th class="num">List Price</th><th class="num">Tier Price</th><th class="num">Line Total</th></tr></thead>
      <tbody>${rowsHtml}</tbody>
    </table>
    <div class="totals">
      <div class="line"><span>List Subtotal</span><span>${escapeHtml(quote.currency)} ${escapeHtml(quote.subtotal)}</span></div>
      <div class="line"><span>Volume Tier Discount</span><span>-${escapeHtml(quote.currency)} ${escapeHtml(quote.volumeDiscount)}</span></div>
      <div class="line"><span>${quote.reverseChargeApplied ? 'VAT (EU B2B Reverse Charge 0%)' : 'Tax'}</span><span>${escapeHtml(quote.currency)} ${escapeHtml(quote.taxAmount)}</span></div>
      <div class="line bold"><span>Total Due</span><span>${escapeHtml(quote.currency)} ${escapeHtml(quote.total)}</span></div>
    </div>
    ${quote.notes ? `<p class="muted">Notes: ${escapeHtml(quote.notes)}</p>` : ''}
    <div class="digest">Quote SHA-256 Digest: ${escapeHtml(quote.quoteDigest)}</div>
    <div class="actions"><button id="print-quote-btn" type="button">Print / Save PDF</button></div>
  </main>
  <script nonce="${nonce}">document.getElementById('print-quote-btn').addEventListener('click',function(){window.print();});</script>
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
 * Render the zero-dependency CSP-nonce-hardened B2B Wholesale Portal (`GET /wholesale`).
 */
export function renderWholesalePortalHtml({
  storeName = 'StateSet Wholesale',
  currency = 'USD',
  accentColor = '#2563eb',
  tiers = DEFAULT_B2B_VOLUME_TIERS,
  allowApply = false,
} = {}) {
  const nonce = crypto.randomBytes(16).toString('base64');
  const safeName = escapeHtml(storeName);
  const safeAccent = /^#[0-9a-fA-F]{6}$/.test(String(accentColor || ''))
    ? String(accentColor).toLowerCase()
    : '#2563eb';
  const tierPills = (Array.isArray(tiers) && tiers.length > 0 ? tiers : DEFAULT_B2B_VOLUME_TIERS)
    .map(
      (t) =>
        `<span class="pill">${escapeHtml(t.label || `${t.minQty}+ units (${(t.discountBps / 100).toFixed(0)}% off)`)}</span>`,
    )
    .join(' ');

  const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>${safeName} — B2B Wholesale Portal</title>
  <style nonce="${nonce}">
    :root{--bg:#f8fafc;--card:#fff;--border:#e2e8f0;--ink:#0f172a;--muted:#475569;--accent:${safeAccent};--ok:#15803d;--danger:#b91c1c}
    *{box-sizing:border-box}
    body{margin:0;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;background:var(--bg);color:var(--ink)}
    header{background:var(--card);border-bottom:1px solid var(--border);padding:14px 20px;display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap}
    .wrap{max-width:1180px;margin:0 auto;padding:20px;display:grid;grid-template-columns:minmax(0,1fr) 390px;gap:18px;align-items:start}
    @media(max-width:920px){.wrap{grid-template-columns:1fr}}
    .card{background:var(--card);border:1px solid var(--border);border-radius:14px;padding:18px}
    .pill{display:inline-block;padding:4px 10px;border-radius:999px;font-size:12px;font-weight:600;background:#eff6ff;color:var(--accent);border:1px solid #bfdbfe}
    table{width:100%;border-collapse:collapse;margin-top:12px}
    th,td{padding:10px 8px;border-bottom:1px solid var(--border);text-align:left;font-size:14px}
    th{color:var(--muted);font-size:12px;text-transform:uppercase}
    input,select,button{font:inherit;border-radius:10px;border:1px solid var(--border);padding:9px 11px;background:#fff;color:var(--ink)}
    input,select{width:100%}
    button{cursor:pointer;font-weight:600}
    button.primary{background:var(--accent);border-color:var(--accent);color:#fff;width:100%;padding:12px}
    .stack{display:flex;flex-direction:column;gap:10px}
    .row{display:flex;gap:8px}
    .line{display:flex;justify-content:space-between;font-size:14px;padding:3px 0}
    .line.bold{font-weight:800;font-size:16px;border-top:1px solid var(--border);padding-top:8px;margin-top:4px}
    .notice{padding:10px 12px;border-radius:10px;font-size:13px;border:1px solid var(--border);background:#f1f5f9}
    .notice.ok{border-color:var(--ok);background:#f0fdf4;color:var(--ok)}
    .notice.danger{border-color:var(--danger);background:#fef2f2;color:var(--danger)}
    .hidden{display:none!important}
  </style>
</head>
<body>
  <header>
    <div>
      <strong>${safeName} · B2B Wholesale &amp; Net-Terms PO Portal</strong>
      <div style="font-size:12px;color:var(--muted)">Currency: ${escapeHtml(currency)} · Exact-Decimal Volume Pricing</div>
    </div>
    <div style="display:flex;gap:10px;align-items:center">
      <a href="/shop" style="color:var(--muted);text-decoration:none;font-size:13px">Retail Storefront</a>
      <a href="/pos" style="color:var(--muted);text-decoration:none;font-size:13px">POS</a>
    </div>
  </header>
  <main class="wrap">
    <section class="card">
      <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;flex-wrap:wrap">
        <h2 style="margin:0;font-size:1.1rem">Wholesale Catalog &amp; Volume Tiers</h2>
        <div>${tierPills}</div>
      </div>
      <table>
        <thead><tr><th>SKU / Product</th><th>List Price</th><th style="width:110px">Order Qty</th></tr></thead>
        <tbody id="b2b-catalog-body"><tr><td colspan="3" style="color:var(--muted)">Loading catalog…</td></tr></tbody>
      </table>
    </section>
    <aside class="card stack">
      <h2 style="margin:0;font-size:1.05rem">Request Net-Terms Quote / PO</h2>
      <input id="b2b-company" type="text" placeholder="Company / Legal Entity Name *" required />
      <input id="b2b-email" type="email" placeholder="Purchasing Email *" required />
      <div class="row">
        <input id="b2b-po" type="text" placeholder="Buyer PO # (optional)" style="flex:1" />
        <input id="b2b-country" type="text" maxlength="2" placeholder="Country (e.g. DE)" style="width:120px" />
      </div>
      <div class="row">
        <input id="b2b-tax-id" type="text" placeholder="VAT / GSTIN / Tax ID (EU Reverse Charge)" style="flex:1" />
        <select id="b2b-terms" style="width:140px">
          <option value="net_30">Net 30</option>
          <option value="net_60">Net 60</option>
          <option value="net_15">Net 15</option>
          <option value="net_90">Net 90</option>
          <option value="due_on_receipt">Due on Receipt</option>
        </select>
      </div>
      <div id="b2b-quote-summary" class="notice">Set quantities on the left to calculate exact volume-tiered wholesale pricing.</div>
      <div id="b2b-err" class="notice danger hidden"></div>
      <button id="b2b-submit-btn" type="button" class="primary" ${allowApply ? '' : 'disabled'}>${allowApply ? 'Submit Wholesale PO / Quote' : 'Preview-Only Mode (--apply disabled)'}</button>
      <div id="b2b-ok" class="notice ok hidden"></div>
    </aside>
  </main>
  <script nonce="${nonce}">
    (function(){
      var tbody = document.getElementById('b2b-catalog-body');
      var summaryEl = document.getElementById('b2b-quote-summary');
      var errEl = document.getElementById('b2b-err');
      var okEl = document.getElementById('b2b-ok');
      var submitBtn = document.getElementById('b2b-submit-btn');
      var qtyMap = Object.create(null);

      function clearEl(el){ while(el.firstChild) el.removeChild(el.firstChild); }
      function selectedItems(){
        var out = [];
        Object.keys(qtyMap).forEach(function(sku){
          var q = parseInt(qtyMap[sku], 10) || 0;
          if (q > 0) out.push({ sku: sku, quantity: q });
        });
        return out;
      }

      async function refreshQuote(){
        var items = selectedItems();
        if (!items.length){
          summaryEl.textContent = 'Set quantities on the left to calculate exact volume-tiered wholesale pricing.';
          return;
        }
        try {
          var res = await fetch('/api/wholesale/quote-preview', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              items: items,
              buyerCountry: document.getElementById('b2b-country').value.trim().toUpperCase() || undefined,
              buyerTaxId: document.getElementById('b2b-tax-id').value.trim().toUpperCase() || undefined,
              paymentTerms: document.getElementById('b2b-terms').value
            })
          });
          var data = await res.json();
          if (!res.ok) throw new Error(data.error || 'Quote failed');
          var q = data.quote;
          clearEl(summaryEl);
          function addRow(k, v, bold){
            var d = document.createElement('div');
            d.className = bold ? 'line bold' : 'line';
            var s1 = document.createElement('span'); s1.textContent = k;
            var s2 = document.createElement('span'); s2.textContent = v;
            d.appendChild(s1); d.appendChild(s2);
            summaryEl.appendChild(d);
          }
          addRow('List Subtotal', q.currency + ' ' + q.subtotal, false);
          addRow('Volume Discount', '-' + q.currency + ' ' + q.volumeDiscount, false);
          addRow(q.reverseChargeApplied ? 'VAT (EU Reverse Charge 0%)' : 'Tax', q.currency + ' ' + q.taxAmount, false);
          addRow('Wholesale Total (' + q.paymentTerms.toUpperCase().replace('_',' ') + ')', q.currency + ' ' + q.total, true);
        } catch(e){
          summaryEl.textContent = e.message;
        }
      }

      async function loadCatalog(){
        var res = await fetch('/api/storefront/products?limit=200');
        var data = await res.json();
        clearEl(tbody);
        (data.products || []).forEach(function(p){
          var tr = document.createElement('tr');
          var td1 = document.createElement('td');
          var strong = document.createElement('strong'); strong.textContent = p.name;
          var sub = document.createElement('div'); sub.style.fontSize = '11px'; sub.style.color = '#64748b'; sub.textContent = p.sku + (p.availableQty !== null ? (' · ' + p.availableQty + ' in stock') : '');
          td1.appendChild(strong); td1.appendChild(sub);
          var td2 = document.createElement('td'); td2.textContent = p.currency + ' ' + p.price;
          var td3 = document.createElement('td');
          var inp = document.createElement('input');
          inp.type = 'number'; inp.min = '0'; inp.step = '1'; inp.value = '0';
          inp.addEventListener('input', function(){ qtyMap[p.sku] = inp.value; void refreshQuote(); });
          td3.appendChild(inp);
          tr.appendChild(td1); tr.appendChild(td2); tr.appendChild(td3);
          tbody.appendChild(tr);
        });
      }

      ['b2b-country','b2b-tax-id','b2b-terms'].forEach(function(id){
        document.getElementById(id).addEventListener('change', function(){ void refreshQuote(); });
      });

      submitBtn.addEventListener('click', async function(){
        errEl.classList.add('hidden');
        okEl.classList.add('hidden');
        var items = selectedItems();
        if (!items.length){ errEl.textContent = 'Select at least one SKU quantity.'; errEl.classList.remove('hidden'); return; }
        try {
          var res = await fetch('/api/wholesale/quotes', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
              companyName: document.getElementById('b2b-company').value.trim(),
              contactEmail: document.getElementById('b2b-email').value.trim(),
              poNumber: document.getElementById('b2b-po').value.trim() || undefined,
              buyerCountry: document.getElementById('b2b-country').value.trim().toUpperCase() || undefined,
              buyerTaxId: document.getElementById('b2b-tax-id').value.trim().toUpperCase() || undefined,
              paymentTerms: document.getElementById('b2b-terms').value,
              items: items
            })
          });
          var data = await res.json();
          if (!res.ok) throw new Error(data.error || 'Submission failed');
          clearEl(okEl);
          var sp = document.createElement('span');
          sp.textContent = 'Submitted ' + data.quote.quoteNumber + ' (' + data.quote.currency + ' ' + data.quote.total + ') · ';
          okEl.appendChild(sp);
          var a = document.createElement('a');
          a.href = data.documentUrl; a.target = '_blank'; a.rel = 'noopener';
          a.textContent = 'Print Pro-Forma Quote PDF';
          okEl.appendChild(a);
          okEl.classList.remove('hidden');
        } catch(e){
          errEl.textContent = e.message;
          errEl.classList.remove('hidden');
        }
      });

      void loadCatalog();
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
    "form-action 'self'",
  ].join('; ');

  return { html, csp };
}
